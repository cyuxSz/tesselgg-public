//! Portadas que las tiendas ya guardaron en este equipo. Solo lee: un archivo dañado se ignora.
#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::alphabet::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::cover_fetch::is_store_cover_url;
use crate::scanners::GameSource;
use crate::store_paths::{open_plain, read_limited_inside};

/// De más a menos preferida: primero las verticales.
const STEAM_NAMES: [&str; 5] =
    ["library_600x900", "library_capsule", "library_header", "header", "library_hero"];
const TALL_NAMES: usize = 2;
/// Nombres con los que Steam distingue los idiomas de una portada.
const STEAM_LANGUAGES: [&str; 31] = [
    "spanish", "latam", "english", "arabic", "brazilian", "bulgarian", "czech", "danish", "dutch",
    "finnish", "french", "german", "greek", "hungarian", "indonesian", "italian", "japanese",
    "koreana", "malay", "norwegian", "polish", "portuguese", "romanian", "russian", "schinese",
    "swedish", "tchinese", "thai", "turkish", "ukrainian", "vietnamese",
];
const IMAGE_EXTENSIONS: [&str; 3] = ["jpg", "png", "jpeg"];
const MAX_FOLDER_ENTRIES: usize = 512;
const MAX_HASH_FOLDERS: usize = 128;

/// Orden de preferencia de una imagen de Steam; `None` si no sirve de portada.
fn steam_rank(file_name: &str) -> Option<(usize, u8)> {
    let (stem, ext) = file_name.rsplit_once('.')?;
    if !IMAGE_EXTENSIONS.contains(&ext) {
        return None;
    }
    STEAM_NAMES.iter().enumerate().find_map(|(kind, name)| {
        let variant = match stem.strip_prefix(name)? {
            "_2x" => 0,
            "" => 1,
            // Otros idiomas: `library_600x900_spanish`. En las demás hay fondos difuminados.
            other if kind < TALL_NAMES && other.starts_with('_') => 2,
            _ => return None,
        };
        Some((kind, variant))
    })
}

pub(crate) fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_file())
}

pub(crate) fn is_plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir())
}

/// Archivos y carpetas de una carpeta, en orden. No sigue enlaces y se detiene en el límite.
fn list_folder(dir: &Path) -> (Vec<String>, Vec<String>) {
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    if !is_plain_dir(dir) {
        return (files, folders);
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return (files, folders);
    };
    for entry in entries.take(MAX_FOLDER_ENTRIES).flatten() {
        let (Ok(kind), Ok(name)) = (entry.file_type(), entry.file_name().into_string()) else {
            continue;
        };
        if kind.is_file() {
            files.push(name);
        } else if kind.is_dir() {
            folders.push(name);
        }
    }
    files.sort();
    folders.sort();
    (files, folders)
}

/// Portadas de un juego en `appcache/librarycache`, de más a menos preferida. Steam las ha
/// guardado como `<id>_nombre.jpg`, `<id>/nombre.jpg` y `<id>/<hash>/nombre.jpg`.
///
/// Las verticales en otro idioma solo se buscan si no hay una neutra que se pueda abrir.
pub(crate) fn steam_covers(librarycache: &Path, app_id: u32) -> Vec<PathBuf> {
    find_steam_covers(librarycache, app_id, false)
}

/// Lo mismo con todas las que haya, para cuando la elegida resultó dañada.
pub(crate) fn every_steam_cover(librarycache: &Path, app_id: u32) -> Vec<PathBuf> {
    find_steam_covers(librarycache, app_id, true)
}

fn find_steam_covers(librarycache: &Path, app_id: u32, every: bool) -> Vec<PathBuf> {
    // Ni `librarycache` ni `appcache` pueden ser enlaces que lleven a otra carpeta.
    if !is_plain_dir(librarycache) || !librarycache.parent().is_some_and(is_plain_dir) {
        return Vec::new();
    }
    let mut found: Vec<((usize, u8), u8, PathBuf)> = Vec::new();
    let mut add = |dir: &Path, layout: u8, files: Vec<String>| {
        for file in files {
            if let Some(rank) = steam_rank(&file) {
                found.push((rank, layout, dir.join(file)));
            }
        }
    };
    let game = librarycache.join(app_id.to_string());
    let (files, folders) = list_folder(&game);
    add(&game, 1, files);
    for folder in folders.into_iter().take(MAX_HASH_FOLDERS) {
        let dir = game.join(folder);
        add(&dir, 2, list_folder(&dir).0);
    }
    // Esa carpeta puede tener miles de archivos: se pregunta por cada nombre, sin recorrerla.
    for (kind, name) in STEAM_NAMES.iter().enumerate() {
        for (variant, suffix) in ["_2x", ""].into_iter().enumerate() {
            for ext in IMAGE_EXTENSIONS {
                let path = librarycache.join(format!("{app_id}_{name}{suffix}.{ext}"));
                if is_plain_file(&path) {
                    found.push(((kind, variant as u8), 0, path));
                }
            }
        }
    }
    let neutral = |((kind, variant), _, path): &((usize, u8), u8, PathBuf)| {
        *kind < TALL_NAMES && *variant < 2 && has_image_header(path)
    };
    if every || !found.iter().any(neutral) {
        for (kind, name) in STEAM_NAMES.iter().take(TALL_NAMES).enumerate() {
            for language in STEAM_LANGUAGES {
                for ext in IMAGE_EXTENSIONS {
                    let path = librarycache.join(format!("{app_id}_{name}_{language}.{ext}"));
                    if is_plain_file(&path) {
                        found.push(((kind, 2), 0, path));
                    }
                }
            }
        }
    }
    found.sort();
    found.into_iter().map(|(_, _, path)| path).collect()
}

/// Si el archivo empieza como una imagen. No la decodifica: sus píxeles pueden estar dañados.
fn has_image_header(path: &Path) -> bool {
    open_plain(path)
        .and_then(|file| image::ImageReader::new(BufReader::new(file)).with_guessed_format())
        .is_ok_and(|reader| reader.into_dimensions().is_ok())
}

/// La mejor portada que se puede abrir. Si todas están dañadas devuelve la preferida, y quien la
/// use lo descubrirá al leerla.
pub(crate) fn best_cover(covers: Vec<PathBuf>) -> Option<PathBuf> {
    let readable = covers.iter().position(|path| has_image_header(path));
    covers.into_iter().nth(readable.unwrap_or(0))
}

const MAX_CATALOG_BYTES: u64 = 64 * 1024 * 1024;
/// De más a menos preferida: verticales y luego horizontales.
const EPIC_IMAGES: [&str; 6] = [
    "DieselGameBoxTall",
    "OfferImageTall",
    "DieselGameBox",
    "OfferImageWide",
    "DieselStoreFrontWide",
    "Thumbnail",
];

/// Un elemento con otra forma no estropea los demás.
#[derive(Deserialize)]
#[serde(untagged)]
enum Lenient<T> {
    Known(T),
    Other(IgnoredAny),
}

impl<T> Lenient<T> {
    fn known(self) -> Option<T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Other(_) => None,
        }
    }
}

#[derive(Deserialize)]
struct EpicCatalogItem {
    id: String,
    namespace: Option<String>,
    #[serde(rename = "keyImages")]
    images: Vec<Lenient<EpicImage>>,
}

#[derive(Deserialize)]
struct EpicImage {
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

/// Portadas oficiales según el catálogo local de Epic: por identificador, su espacio y dirección.
#[derive(Debug, Default)]
pub(crate) struct EpicCatalog(HashMap<String, Vec<(Option<String>, String)>>);

impl EpicCatalog {
    /// Lee `Data/Catalog/catcache.bin`. Sin él, o si está dañado, el catálogo queda vacío.
    pub(crate) fn load(data_dir: &Path) -> Self {
        let file = Path::new("Catalog").join("catcache.bin");
        read_limited_inside(data_dir, &file, MAX_CATALOG_BYTES)
            .and_then(Self::parse)
            .unwrap_or_default()
    }

    /// Base64 de un JSON con la lista de productos.
    fn parse(mut raw: Vec<u8>) -> Option<Self> {
        raw.retain(|byte| !byte.is_ascii_whitespace() && *byte != 0);
        let config =
            GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
        let json = GeneralPurpose::new(&STANDARD, config).decode(&raw).ok()?;
        drop(raw);
        let items: Vec<Lenient<EpicCatalogItem>> = serde_json::from_slice(&json).ok()?;
        let mut catalog = Self::default();
        for item in items.into_iter().filter_map(Lenient::known) {
            let best = item
                .images
                .into_iter()
                .filter_map(Lenient::known)
                .filter(|image| is_store_cover_url(GameSource::EpicGames, &image.url))
                .filter_map(|image| {
                    let rank = EPIC_IMAGES.iter().position(|kind| *kind == image.kind)?;
                    Some((rank, image.url))
                })
                // Con igual preferencia gana la primera.
                .min_by_key(|(rank, _)| *rank);
            if let Some((_, url)) = best {
                catalog.0.entry(item.id).or_default().push((item.namespace, url));
            }
        }
        Some(catalog)
    }

    /// Si se conoce el espacio debe coincidir: dos productos podrían compartir identificador. Uno
    /// guardado sin espacio solo sirve si no hay ninguno del que se pide.
    pub(crate) fn cover_url(&self, namespace: Option<&str>, item_id: &str) -> Option<String> {
        let found = self.0.get(item_id)?;
        let in_namespace = |wanted: Option<&str>| {
            found.iter().find(|(namespace, _)| namespace.as_deref() == wanted)
        };
        let best = match namespace {
            Some(_) => in_namespace(namespace).or_else(|| in_namespace(None)),
            None => found.first(),
        };
        best.map(|(_, url)| url.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose;

    fn put(path: PathBuf) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(4, 6, image::Rgb([9, 90, 200])).save(&path).unwrap();
        path
    }

    #[test]
    fn steam_covers_are_found_in_the_three_layouts() {
        for file in ["7_library_capsule.jpg", "7/library_capsule.jpg", "7/0a1b/library_capsule.jpg"] {
            let dir = tempfile::tempdir().unwrap();
            let path = put(dir.path().join(file));
            put(dir.path().join("70/library_600x900.jpg"));
            put(dir.path().join("70_library_600x900.jpg"));
            assert_eq!(steam_covers(dir.path(), 7), [path], "{file}");
            assert!(steam_covers(dir.path(), 8).is_empty());
        }
        assert!(steam_covers(Path::new("no-existe"), 7).is_empty());
    }

    #[test]
    fn steam_prefers_tall_covers_wherever_they_are() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path().join("7/aa/library_hero_blur.jpg"));
        put(dir.path().join("7/aa/logo.png"));
        // De la peor a la mejor: cada una que se añade pasa a ser la elegida.
        let files = [
            "7/library_hero.jpg",
            "7_header.jpg",
            "7/bb/library_header.jpg",
            "7/bb/library_capsule_spanish.jpg",
            "7/bb/library_capsule.jpg",
            "7/aa/library_capsule.jpg",
            "7/aa/library_600x900.jpg",
            "7/library_600x900.jpg",
            "7_library_600x900_2x.jpg",
        ];
        for file in files {
            let path = put(dir.path().join(file));
            for _ in 0..3 {
                assert_eq!(steam_covers(dir.path(), 7)[0], path, "{file}");
            }
        }
        assert_eq!(steam_covers(dir.path(), 7).len(), files.len());
    }

    #[test]
    fn a_damaged_cover_does_not_hide_a_good_one() {
        let dir = tempfile::tempdir().unwrap();
        let good = put(dir.path().join("7/aa/library_header.jpg"));
        fs::write(dir.path().join("7/library_600x900.jpg"), b"").unwrap();
        fs::write(dir.path().join("7/library_capsule.jpg"), b"no es una imagen").unwrap();
        // Una carpeta con nombre de imagen tampoco cuenta.
        fs::create_dir_all(dir.path().join("7/library_600x900_2x.jpg")).unwrap();
        assert_eq!(best_cover(steam_covers(dir.path(), 7)), Some(good));
        assert_eq!(best_cover(Vec::new()), None);
    }

    #[test]
    fn steam_prefers_a_translated_tall_cover_to_a_horizontal_one() {
        let dir = tempfile::tempdir().unwrap();
        let header = put(dir.path().join("7_header.jpg"));
        assert_eq!(steam_covers(dir.path(), 7), [header.clone()]);
        let spanish = put(dir.path().join("7_library_600x900_spanish.jpg"));
        put(dir.path().join("70_library_600x900_spanish.jpg"));
        assert_eq!(steam_covers(dir.path(), 7), [spanish, header]);
        let neutral = put(dir.path().join("7_library_600x900.jpg"));
        assert_eq!(steam_covers(dir.path(), 7)[0], neutral);
    }

    #[test]
    fn a_damaged_neutral_cover_does_not_hide_the_translated_one() {
        for bad in [&b""[..], b"no es una imagen"] {
            let dir = tempfile::tempdir().unwrap();
            put(dir.path().join("7_header.jpg"));
            let spanish = put(dir.path().join("7_library_600x900_spanish.jpg"));
            fs::write(dir.path().join("7_library_600x900.jpg"), bad).unwrap();
            assert_eq!(best_cover(steam_covers(dir.path(), 7)), Some(spanish.clone()));
            // Con otra neutra sana, esa sigue primero y no se buscan los idiomas.
            let capsule = put(dir.path().join("7/library_capsule.jpg"));
            assert_eq!(best_cover(steam_covers(dir.path(), 7)), Some(capsule));
            assert!(!steam_covers(dir.path(), 7).contains(&spanish));
            assert!(every_steam_cover(dir.path(), 7).contains(&spanish));
        }
    }

    /// En Windows usa una unión, que no pide permisos.
    fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([link, target])
                .output()
                .unwrap();
            assert!(made.status.success());
        }
    }

    #[test]
    fn steam_search_refuses_linked_cache_folders() {
        for file in ["7_library_600x900.jpg", "7/library_600x900.jpg", "7/aa/library_600x900.jpg"] {
            let dir = tempfile::tempdir().unwrap();
            let real = dir.path().join("appcache").join("librarycache");
            let cover = put(real.join(file));
            assert_eq!(steam_covers(&real, 7), [cover], "{file}");

            let linked_parent = dir.path().join("enlace");
            link_dir(&dir.path().join("appcache"), &linked_parent);
            let through_parent = linked_parent.join("librarycache");
            let linked_cache = dir.path().join("otra");
            link_dir(&real, &linked_cache);
            for cache in [through_parent, linked_cache] {
                assert!(cache.join(file).is_file(), "{file}");
                assert!(steam_covers(&cache, 7).is_empty(), "{file}");
            }
        }
    }

    #[test]
    fn steam_search_ignores_links_and_deeper_folders() {
        let dir = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let target = put(outside.path().join("library_600x900.jpg"));
        put(dir.path().join("7/aa/otra/library_600x900.jpg"));
        assert!(steam_covers(dir.path(), 7).is_empty());

        for link in [dir.path().join("7").join("enlace"), dir.path().join("8")] {
            link_dir(outside.path(), &link);
            assert!(link.join("library_600x900.jpg").is_file());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&target, dir.path().join("7/library_600x900.jpg")).unwrap();
            symlink(&target, dir.path().join("7_library_600x900.jpg")).unwrap();
        }
        // En Windows enlazar un archivo puede pedir permisos.
        #[cfg(windows)]
        {
            let link = dir.path().join("7_library_600x900.jpg");
            let _ = std::os::windows::fs::symlink_file(&target, link);
        }
        assert!(steam_covers(dir.path(), 7).is_empty());
        assert!(steam_covers(dir.path(), 8).is_empty());
    }

    #[test]
    fn epic_prefers_the_tall_box_and_only_public_https() {
        let json = r#"[
            {"id":"a","namespace":"n","title":"A","keyImages":[
                {"type":"Thumbnail","url":"https://cdn1.epicgames.com/t.jpg"},
                {"type":"DieselGameBox","url":"https://cdn1.epicgames.com/ancha.jpg"},
                {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/alta.jpg"},
                {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/otra.jpg"}]},
            {"id":"b","namespace":"n","keyImages":[
                {"type":"DieselGameBoxTall","url":"http://cdn1.epicgames.com/alta.jpg"},
                {"type":"DieselGameBoxTall","url":"https://127.0.0.1/alta.jpg"},
                {"type":"DieselGameBoxTall","url":"https://example.com/alta.jpg"},
                {"type":"DieselGameBoxTall","url":"https://images.gog.com/alta.jpg"},
                {"type":"DieselGameBox","url":"https://cdn1.epicgames.com/ancha.jpg"}]},
            {"id":"c","namespace":"n","keyImages":[
                {"type":"DieselGameBoxLogo","url":"https://cdn1.epicgames.com/logo.png"}]}
        ]"#;
        let raw = general_purpose::STANDARD.encode(json).into_bytes();
        let catalog = EpicCatalog::parse(raw).unwrap();
        let url = |id| catalog.cover_url(Some("n"), id);
        assert_eq!(url("a").unwrap(), "https://cdn1.epicgames.com/alta.jpg");
        assert_eq!(url("b").unwrap(), "https://cdn1.epicgames.com/ancha.jpg");
        assert_eq!(url("c"), None);
        assert_eq!(url("d"), None);
        assert_eq!(catalog.cover_url(Some("otro"), "a"), None);
        assert!(catalog.cover_url(None, "a").is_some());
    }

    #[test]
    fn the_exact_epic_namespace_wins_over_an_entry_without_one() {
        let entry = |namespace: &str, file: &str| {
            format!(r#"{{"id":"a",{namespace}"keyImages":[
                {{"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/{file}.jpg"}}]}}"#)
        };
        let catalog = |entries: &[String]| {
            let json = format!("[{}]", entries.join(","));
            EpicCatalog::parse(general_purpose::STANDARD.encode(json).into_bytes()).unwrap()
        };
        let (loose, null) = (entry("", "suelta"), entry(r#""namespace":null,"#, "nula"));
        let (own, other) = (entry(r#""namespace":"n","#, "propia"), entry(r#""namespace":"m","#, "ajena"));
        let url = |entries: &[String], namespace| catalog(entries).cover_url(namespace, "a");
        let expected = |file: &str| Some(format!("https://cdn1.epicgames.com/{file}.jpg"));
        assert_eq!(url(&[loose.clone(), null.clone(), other.clone(), own], Some("n")), expected("propia"));
        assert_eq!(url(&[other.clone(), null], Some("n")), expected("nula"));
        assert_eq!(url(&[other.clone()], Some("n")), None);
        assert_eq!(url(&[other, loose], None), expected("ajena"));
    }

    #[test]
    fn a_linked_epic_catalog_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let (data, outside) = (dir.path().join("Data"), dir.path().join("Fuera"));
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let json = r#"[{"id":"a","keyImages":[
            {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/a.jpg"}]}]"#;
        fs::write(outside.join("catcache.bin"), general_purpose::STANDARD.encode(json)).unwrap();
        link_dir(&outside, &data.join("Catalog"));
        assert!(data.join("Catalog/catcache.bin").is_file());
        assert!(EpicCatalog::load(&data).0.is_empty());
    }

    #[test]
    fn odd_epic_entries_do_not_spoil_the_rest() {
        let json = r#"[null, 3, {"id":5}, {"id":"z","keyImages":null}, {"keyImages":[]},
            {"id":"a","keyImages":[7,{"type":"DieselGameBoxTall"},null,
                {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/alta.jpg"}]}]"#;
        let raw = general_purpose::STANDARD.encode(json).into_bytes();
        let catalog = EpicCatalog::parse(raw).unwrap();
        assert!(catalog.cover_url(Some("n"), "a").is_some());
        assert!(catalog.cover_url(None, "z").is_none());
    }

    #[test]
    fn damaged_epic_catalogs_are_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(EpicCatalog::load(dir.path()).0.is_empty());
        let file = dir.path().join("Catalog").join("catcache.bin");
        fs::create_dir(file.parent().unwrap()).unwrap();
        let json = r#"[{"id":"a","keyImages":[
            {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/a.jpg"}]}]"#;
        let good = general_purpose::STANDARD.encode(json);
        for bad in ["", "???", "bm8gZXMganNvbg==", "e30=", &good[..good.len() / 2]] {
            fs::write(&file, bad).unwrap();
            assert!(EpicCatalog::load(dir.path()).0.is_empty(), "{bad}");
        }
        // Válido aunque venga sin relleno o con saltos de línea.
        fs::write(&file, format!("{}\r\n", good.trim_end_matches('='))).unwrap();
        assert_eq!(EpicCatalog::load(dir.path()).0.len(), 1);

        fs::File::create(&file).unwrap().set_len(MAX_CATALOG_BYTES + 1).unwrap();
        assert!(EpicCatalog::load(dir.path()).0.is_empty());
    }
}
