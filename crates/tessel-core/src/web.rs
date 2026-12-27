//! Bajar un archivo pequeño de una dirección fija de la aplicación.

use std::time::Duration;

use crate::cover_hosts::PublicResolver;

const TIMEOUT: Duration = Duration::from_secs(15);

/// Solo por HTTPS, sin seguir a otra dirección y sin decir nada del equipo ni de quien lo usa. Espera a la
/// red: no se llama desde el hilo de la ventana.
pub fn small_file(url: &str, max: usize) -> Result<Vec<u8>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .dns_resolver(PublicResolver)
        .timeout(TIMEOUT)
        .user_agent("TesselGG")
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        let mut response = client.get(url).send().await.map_err(|error| error.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        let mut all = Vec::new();
        while let Some(part) = response.chunk().await.map_err(|error| error.without_url().to_string())? {
            if all.len() + part.len() > max {
                return Err("demasiado grande".to_owned());
            }
            all.extend_from_slice(&part);
        }
        Ok(all)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_asked_without_https_or_inside_the_home_network() {
        assert!(small_file("http://example.com/a", 10).is_err());
        assert!(small_file("https://localhost/a", 10).is_err());
        assert!(small_file("no es una dirección", 10).is_err());
    }
}
