//! Íconos leídos de los programas instalados en este equipo: el logo de cada tienda y el de los
//! juegos sin portada. Se guardan solo en la caché local; la app no trae ninguno.
#![forbid(unsafe_code)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use gpui_kit::RenderImage;
use image::{imageops, Frame, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
use sha2::{Digest, Sha256};
use tessel_core::{
    cover_fetch::{sanitize_cover_id, store_slug},
    scanners::GameSource,
};

/// Lados a los que se dibuja un logo, en píxeles de la interfaz.
pub const LOGO_SIZES: [u32; 3] = [16, 24, 66];
/// Como el resto de dibujos, se prepara al doble para verse nítido en pantallas densas.
const LOGO_SCALE: u32 = 2;
const MAX_ICON_SIDE: u32 = 256;
const ICONS_DIR: &str = "store-icons";

pub const STORES_WITH_CLIENT: [GameSource; 4] =
    [GameSource::Steam, GameSource::EpicGames, GameSource::BattleNet, GameSource::GogGalaxy];

/// Un logo a cada tamaño de `LOGO_SIZES`.
pub type LogoImages = Vec<(u32, Arc<RenderImage>)>;

/// Ícono principal de un programa instalado.
pub(crate) fn extract(exe: &Path) -> Option<RgbaImage> {
    let icon = tessel_win32_ffi::exe_icon::largest_icon(exe)?;
    RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
}

/// Un ícono del todo transparente dejaría una caja vacía.
fn is_visible(icon: &RgbaImage) -> bool {
    icon.pixels().any(|pixel| pixel[3] != 0)
}

/// Prefijo de los archivos de un ícono. `@` no puede salir en la clave, así que «juego» no se
/// confunde con «juego_beta».
fn file_prefix(key: &str) -> String {
    format!("{}@", sanitize_cover_id(key))
}

/// Nombre con la fecha, el tamaño y la ruta del programa: si alguno cambia, el ícono se renueva.
fn file_name(key: &str, exe: &Path) -> Option<String> {
    let meta = fs::metadata(exe).ok().filter(fs::Metadata::is_file)?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    let path = Sha256::digest(exe.to_string_lossy().as_bytes());
    let path: String = path[..8].iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("{}{}-{}-{path}.png", file_prefix(key), modified.as_nanos(), meta.len()))
}

fn read_icon(path: &Path) -> Option<RgbaImage> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let mut reader = ImageReader::open(path).ok()?;
    reader.set_format(ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_ICON_SIDE);
    limits.max_image_height = Some(MAX_ICON_SIDE);
    reader.limits(limits);
    Some(reader.decode().ok()?.into_rgba8()).filter(is_visible)
}

/// Guarda el ícono y quita los anteriores de la misma clave. Si falla, solo se pierde la caché.
fn save_icon(dir: &Path, key: &str, name: &str, icon: &RgbaImage) {
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let saved = fs::create_dir_all(dir).is_ok()
        && icon.save_with_format(&tmp, ImageFormat::Png).is_ok()
        && fs::rename(&tmp, dir.join(name)).is_ok();
    if !saved {
        let _ = fs::remove_file(&tmp);
        return;
    }
    let prefix = file_prefix(key);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if let Some(other) = entry.file_name().to_str()
            && other != name
            && other.starts_with(&prefix)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// El ícono de un programa, de la caché si el programa no ha cambiado. Sin carpeta de caché se lee
/// cada vez.
pub(crate) fn cached_icon(
    cache_dir: Option<&Path>,
    key: &str,
    exe: &Path,
    extract: impl FnOnce(&Path) -> Option<RgbaImage>,
) -> Option<RgbaImage> {
    let name = file_name(key, exe)?;
    let dir = cache_dir.map(|dir| dir.join(ICONS_DIR));
    if let Some(icon) = dir.as_ref().and_then(|dir| read_icon(&dir.join(&name))) {
        return Some(icon);
    }
    let icon = extract(exe).filter(is_visible)?;
    if let Some(dir) = dir {
        save_icon(&dir, key, &name, &icon);
    }
    Some(icon)
}

/// Reduce el ícono a un cuadrado de `side` píxeles. Los colores se pesan por su opacidad para que
/// el borde no se oscurezca. Uno más pequeño se queda como está.
pub(crate) fn fit(icon: &RgbaImage, side: u32) -> RgbaImage {
    let longest = icon.width().max(icon.height());
    if longest <= side {
        return icon.clone();
    }
    let mut weighted = image::Rgba32FImage::from_fn(icon.width(), icon.height(), |x, y| {
        let Rgba([r, g, b, a]) = *icon.get_pixel(x, y);
        let alpha = f32::from(a) / 255.;
        let color = |c: u8| f32::from(c) / 255. * alpha;
        Rgba([color(r), color(g), color(b), alpha])
    });
    let scaled = |length: u32| (length * side).div_ceil(longest).max(1);
    let (width, height) = (scaled(icon.width()), scaled(icon.height()));
    weighted = imageops::resize(&weighted, width, height, imageops::FilterType::CatmullRom);
    RgbaImage::from_fn(width, height, |x, y| {
        let Rgba([r, g, b, a]) = *weighted.get_pixel(x, y);
        let alpha = a.clamp(0., 1.);
        let byte = |c: f32| (c.clamp(0., 1.) * 255.).round() as u8;
        if byte(alpha) == 0 {
            return Rgba([0; 4]);
        }
        Rgba([byte(r / alpha), byte(g / alpha), byte(b / alpha), byte(alpha)])
    })
}

/// Pasa a BGRA, como lo espera GPUI.
pub(crate) fn render_image(mut icon: RgbaImage) -> Arc<RenderImage> {
    for pixel in icon.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(icon)]))
}

/// Lee el logo de cada tienda instalada y lo entrega a todos los tamaños. No entrega nada de las
/// que falten: siguen con su símbolo.
pub(crate) fn load_logos(
    cache_dir: Option<&Path>,
    locate: impl Fn(GameSource) -> Option<PathBuf>,
    extract: impl Fn(&Path) -> Option<RgbaImage>,
    mut ready: impl FnMut(GameSource, LogoImages),
) {
    for source in STORES_WITH_CLIENT {
        let icon = locate(source)
            .and_then(|exe| cached_icon(cache_dir, store_slug(source), &exe, &extract));
        if let Some(icon) = icon {
            let images = LOGO_SIZES.map(|size| (size, render_image(fit(&icon, size * LOGO_SCALE))));
            ready(source, images.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const BLUE: Rgba<u8> = Rgba([10, 60, 220, 255]);

    fn drawing(color: Rgba<u8>) -> RgbaImage {
        RgbaImage::from_fn(256, 256, |x, _| if x < 128 { color } else { Rgba([0; 4]) })
    }

    fn cached_files(cache: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(cache.join(ICONS_DIR))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn icons_come_from_the_cache_until_the_program_changes() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tienda.exe");
        fs::write(&exe, b"uno").unwrap();
        let reads = Cell::new(0);
        let load = |key: &str, color| {
            cached_icon(Some(dir.path()), key, &exe, |_| {
                reads.set(reads.get() + 1);
                Some(drawing(color))
            })
            .unwrap()
        };
        assert_eq!(load("juego", BLUE), drawing(BLUE));
        assert_eq!(load("juego", Rgba([1; 4])), drawing(BLUE));
        assert_eq!(reads.get(), 1);
        load("juego_beta", BLUE);

        // Otro tamaño: se lee de nuevo y el anterior se quita, sin tocar el de otra clave.
        fs::write(&exe, b"nueva").unwrap();
        let red = Rgba([200, 0, 0, 255]);
        assert_eq!(load("juego", red), drawing(red));
        let names = cached_files(dir.path());
        assert_eq!(names.len(), 2);
        assert!(names[0].starts_with("juego@") && names[1].starts_with("juego_beta@"));

        // Una caché dañada se rehace.
        fs::write(dir.path().join(ICONS_DIR).join(&names[0]), b"roto").unwrap();
        assert_eq!(load("juego", red), drawing(red));
        assert_eq!(reads.get(), 4);
        assert_eq!(load("juego", BLUE), drawing(red));

        // Misma longitud y otra fecha.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        fs::File::options().write(true).open(&exe).unwrap().set_modified(later).unwrap();
        assert_eq!(load("juego", BLUE), drawing(BLUE));
    }

    #[test]
    fn missing_or_invisible_icons_are_not_used_or_saved() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tienda.exe");
        let icon = || Some(drawing(BLUE));
        assert!(cached_icon(Some(dir.path()), "a", &exe, |_| icon()).is_none());
        assert!(cached_icon(Some(dir.path()), "a", dir.path(), |_| icon()).is_none());
        fs::write(&exe, b"uno").unwrap();
        assert!(cached_icon(Some(dir.path()), "a", &exe, |_| None).is_none());
        let clear = |_: &Path| Some(RgbaImage::new(32, 32));
        assert!(cached_icon(Some(dir.path()), "a", &exe, clear).is_none());
        assert!(!dir.path().join(ICONS_DIR).exists());
        // Sin carpeta de caché también se ve.
        assert!(cached_icon(None, "a", &exe, |_| icon()).is_some());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn small_logos_keep_their_color_and_transparency() {
        for size in LOGO_SIZES {
            let side = size * LOGO_SCALE;
            let small = fit(&drawing(BLUE), side);
            assert_eq!(small.dimensions(), (side, side));
            assert_eq!(*small.get_pixel(1, side / 2), BLUE);
            assert_eq!(small.get_pixel(side - 1, side / 2)[3], 0);
            // El borde es azul y translúcido, no gris.
            for pixel in small.pixels().filter(|pixel| pixel[3] > 40) {
                assert!(pixel[2].abs_diff(220) <= 6, "{pixel:?}");
            }
        }
        // Agrandar uno pequeño no le daría más detalle.
        assert_eq!(fit(&RgbaImage::from_pixel(48, 48, BLUE), 132).dimensions(), (48, 48));
        assert_eq!(fit(&RgbaImage::from_pixel(256, 128, BLUE), 32).dimensions(), (32, 16));
    }

    #[test]
    fn only_installed_stores_deliver_a_logo_at_every_size() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tienda.exe");
        fs::write(&exe, b"uno").unwrap();
        let mut found = Vec::new();
        load_logos(
            Some(dir.path()),
            |source| match source {
                GameSource::Steam => Some(exe.clone()),
                GameSource::EpicGames => Some(dir.path().join("no.exe")),
                _ => None,
            },
            |_| Some(drawing(BLUE)),
            |source, images| found.push((source, images)),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, GameSource::Steam);
        let sizes: Vec<_> = found[0].1.iter().map(|(size, _)| *size).collect();
        assert_eq!(sizes, LOGO_SIZES);
        assert_eq!(found[0].1[0].1.as_bytes(0).unwrap()[..4], [220, 60, 10, 255]);
    }
}
