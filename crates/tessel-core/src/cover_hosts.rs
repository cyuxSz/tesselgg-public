//! A qué servidores se puede pedir una portada: los de imágenes de cada tienda, en direcciones
//! públicas. Las direcciones vienen de archivos que otro programa pudo cambiar.
#![forbid(unsafe_code)]

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use url::Url;

use crate::cover_fetch::is_valid_https_cover_url;
use crate::scanners::GameSource;

const MAX_REDIRECTS: usize = 5;

/// Dominios de imágenes de cada tienda; valen también sus subdominios. Battle.net no publica
/// portadas en el equipo, así que no tiene ninguno.
const STORE_DOMAINS: [(GameSource, &[&str]); 3] = [
    (GameSource::Steam, &["steamstatic.com"]),
    (GameSource::EpicGames, &["epicgames.com", "unrealengine.com"]),
    (GameSource::GogGalaxy, &["gog.com", "gog-statics.com"]),
];

/// La tienda a la que pertenece un servidor.
pub(crate) fn store_of_host(host: &str) -> Option<GameSource> {
    let host = host.to_ascii_lowercase();
    let belongs = |domain: &&str| {
        host.strip_suffix(*domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    STORE_DOMAINS.iter().find(|(_, domains)| domains.iter().any(belongs)).map(|(store, _)| *store)
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || a == 0
        // Redes de operadores.
        || (a == 100 && (64..128).contains(&b))
        || (a, b, c) == (192, 0, 0)
        // Pruebas de rendimiento.
        || (a == 198 && (b == 18 || b == 19))
        // Multidifusión y reservadas.
        || a >= 224)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    let v4 = |high: u16, low: u16| {
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        is_public_v4(Ipv4Addr::new(a, b, c, d))
    };
    match s {
        // Direcciones IPv4 escritas como IPv6: `::ffff:a.b.c.d`, NAT64 y 6to4.
        [0, 0, 0, 0, 0, 0xffff, high, low] | [0x64, 0xff9b, 0, 0, 0, 0, high, low] => v4(high, low),
        [0x2002, high, low, ..] => v4(high, low),
        // Protocolos especiales (entre ellos Teredo) y documentación.
        [0x2001, second, ..] => second >= 0x200 && second != 0xdb8,
        [0x3fff, second, ..] => second >= 0x1000,
        // Lo demás asignado a internet es 2000::/3.
        _ => s[0] & 0xe000 == 0x2000,
    }
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

/// Direcciones a las que se puede conectar: solo las públicas, sea cual sea el nombre.
fn allowed_addrs(addrs: impl Iterator<Item = SocketAddr>) -> io::Result<Vec<SocketAddr>> {
    let allowed: Vec<_> = addrs.filter(|addr| is_public_ip(addr.ip())).collect();
    if allowed.is_empty() {
        return Err(io::Error::other("cover host has no public address"));
    }
    Ok(allowed)
}

/// Revisa la dirección en la misma consulta que usa la conexión: no puede cambiar después.
/// Solo sirve sin proxy, porque un proxy resuelve el nombre por su cuenta.
pub(crate) struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || {
                allowed_addrs((name.as_str(), 0).to_socket_addrs()?)
            })
            .await??;
            Ok(Box::new(found.into_iter()) as Addrs)
        })
    }
}

/// Cada salto cumple lo mismo que la dirección original y sigue en la misma tienda.
fn check_redirect(next: &Url, previous: &[Url]) -> Result<(), &'static str> {
    if previous.len() > MAX_REDIRECTS {
        return Err("too many cover redirects");
    }
    if !is_valid_https_cover_url(next.as_str()) {
        return Err("cover redirect to a host that is not a store");
    }
    let store = |url: &Url| url.host_str().and_then(store_of_host);
    if previous.first().is_some_and(|first| store(first) != store(next)) {
        return Err("cover redirect to another store");
    }
    Ok(())
}

/// Un salto es otra petición: si el usuario apagó las portadas mientras tanto, no se hace.
fn check_live_redirect(
    live: &AtomicBool,
    next: &Url,
    previous: &[Url],
) -> Result<(), &'static str> {
    if !live.load(Ordering::Relaxed) {
        return Err("store covers were turned off");
    }
    check_redirect(next, previous)
}

/// `live` es el ajuste vivo del usuario; se mira en cada salto.
pub(crate) fn redirect_policy(live: Arc<AtomicBool>) -> Policy {
    Policy::custom(move |attempt| match check_live_redirect(&live, attempt.url(), attempt.previous()) {
        Ok(()) => attempt.follow(),
        Err(reason) => attempt.error(reason),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_store_domains_are_accepted() {
        for url in [
            "https://shared.cloudflare.steamstatic.com/a.jpg",
            "https://cdn1.epicgames.com/a.jpg",
            "https://CDN1.EpicGames.com:443/a.jpg",
            "https://cdn1.unrealengine.com/a.jpg",
            "https://images.gog.com/a.jpg",
            "https://images-1.gog-statics.com/a.jpg",
            " https://gog.com/a.jpg ",
        ] {
            assert!(is_valid_https_cover_url(url), "{url}");
        }
        for url in [
            "",
            "https://",
            "http://cdn1.epicgames.com/a.jpg",
            "https://example.com/a.jpg",
            "https://notepicgames.com/a.jpg",
            "https://epicgames.com.example.com/a.jpg",
            "https://example.com/epicgames.com",
            "https://epicgames.com@example.com/a.jpg",
            "https://ana@cdn1.epicgames.com/a.jpg",
            "https://cdn1.epicgames.com:8443/a.jpg",
            "https://router.local/a.jpg",
            "https://intranet/a.jpg",
            "https://10.0.0.1/a.jpg",
            "https://2130706433/a.jpg",
            "https://8.8.8.8/a.jpg",
            "https://[::1]/a.jpg",
            "https://[::ffff:127.0.0.1]/a.jpg",
            "https://[fd00::1]/a.jpg",
        ] {
            assert!(!is_valid_https_cover_url(url), "{url}");
        }
    }

    #[test]
    fn internal_addresses_are_not_public() {
        for ip in [
            "8.8.8.8", "100.63.0.1", "100.128.0.1", "172.32.0.1", "192.0.1.1", "198.20.0.1",
            "223.255.255.255", "2606:4700::1", "2001:4860:4860::8888", "::ffff:8.8.8.8",
            "64:ff9b::808:808", "2002:808:808::1",
        ] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "0.0.0.0", "0.1.2.3", "10.0.0.1", "100.64.0.1", "127.0.0.1", "169.254.169.254",
            "172.16.0.1", "192.0.0.1", "192.0.2.1", "192.168.1.1", "198.18.0.1", "224.0.0.1",
            "240.0.0.1", "255.255.255.255", "::", "::1", "::7f00:1", "fe80::1", "fc00::1",
            "fd00::1", "ff02::1", "2001::1", "2001:db8::1", "3fff::1", "::ffff:127.0.0.1",
            "::ffff:192.168.1.1", "64:ff9b::a00:1", "2002:c0a8:101::1",
        ] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn covers_never_connect_to_the_local_network() {
        let inside: SocketAddr = "192.168.1.1:0".parse().unwrap();
        let outside: SocketAddr = "8.8.8.8:0".parse().unwrap();
        let allowed = |addrs: &[SocketAddr]| allowed_addrs(addrs.iter().copied());
        assert_eq!(allowed(&[inside, outside]).unwrap(), [outside]);
        assert!(allowed(&[inside]).is_err());
        assert!(allowed(&[]).is_err());
    }

    #[test]
    fn turning_covers_off_stops_the_next_redirect() {
        let first = Url::parse("https://cdn1.epicgames.com/a.jpg").unwrap();
        let next = Url::parse("https://cdn2.unrealengine.com/a.jpg").unwrap();
        let bad = Url::parse("https://example.com/a.jpg").unwrap();
        let live = AtomicBool::new(true);
        let hop = |next: &Url| check_live_redirect(&live, next, std::slice::from_ref(&first));
        assert!(hop(&next).is_ok());
        assert!(hop(&bad).is_err());
        live.store(false, Ordering::Relaxed);
        assert!(hop(&next).is_err());
        live.store(true, Ordering::Relaxed);
        assert!(hop(&next).is_ok());
    }

    #[test]
    fn redirects_stay_inside_the_stores() {
        let url = |raw: &str| Url::parse(raw).unwrap();
        let first = url("https://cdn1.epicgames.com/a.jpg");
        let ok = url("https://cdn2.unrealengine.com/a.jpg");
        let hops = |count| vec![first.clone(); count];
        assert!(check_redirect(&ok, &hops(1)).is_ok());
        assert!(check_redirect(&ok, &hops(MAX_REDIRECTS)).is_ok());
        assert!(check_redirect(&ok, &hops(MAX_REDIRECTS + 1)).is_err());
        for bad in [
            "https://example.com/a.jpg",
            "https://192.168.1.1/",
            "https://[::1]/a.jpg",
            "http://cdn1.epicgames.com/a.jpg",
            // Otra tienda.
            "https://images.gog.com/a.jpg",
        ] {
            assert!(check_redirect(&url(bad), &hops(1)).is_err(), "{bad}");
        }
    }
}
