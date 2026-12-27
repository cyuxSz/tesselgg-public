#![forbid(unsafe_code)]

use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

use image::{imageops::FilterType, ImageFormat, ImageReader, Limits};

pub(crate) const THUMBNAIL_WIDTH: u32 = 300;
pub(crate) const THUMBNAIL_HEIGHT: u32 = 450;
const MAX_COVER_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SOURCE_DIMENSION: u32 = 4096;
const MAX_SOURCE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn prepare_thumbnail(
    cache_dir: &Path,
    game_id: &str,
    cover_path: Option<&Path>,
) -> Option<PathBuf> {
    let source = cover_path?;
    let source_metadata = validate_cover_source(source)?;
    let thumbnail_path = thumbnail_path(cache_dir, game_id);

    if is_valid_cached_thumbnail(&thumbnail_path, source_metadata.modified().ok()) {
        return Some(thumbnail_path);
    }

    fs::create_dir_all(cache_dir).ok()?;

    let mut reader = ImageReader::open(source).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_DIMENSION);
    limits.max_image_height = Some(MAX_SOURCE_DIMENSION);
    limits.max_alloc = Some(MAX_SOURCE_ALLOC_BYTES);
    reader.limits(limits);

    let decoded = reader.decode().ok()?;
    let resized = decoded
        .resize_to_fill(THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT, FilterType::Triangle)
        .into_rgb8();

    resized
        .save_with_format(&thumbnail_path, ImageFormat::Jpeg)
        .ok()?;

    Some(thumbnail_path)
}

pub(crate) fn thumbnail_path(cache_dir: &Path, game_id: &str) -> PathBuf {
    let safe_id = sanitize_game_id(game_id);
    let hash = stable_hash(game_id);
    cache_dir.join(format!("{safe_id}-{hash:016x}.jpg"))
}

pub(crate) fn sanitize_game_id(game_id: &str) -> String {
    let mut sanitized = String::with_capacity(game_id.len());

    for byte in game_id.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-' {
            sanitized.push(byte.to_ascii_lowercase() as char);
        } else {
            sanitized.push('_');
        }
    }

    if sanitized.is_empty() {
        "game".to_owned()
    } else {
        sanitized
    }
}

fn stable_hash(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn validate_cover_source(path: &Path) -> Option<fs::Metadata> {
    let metadata = fs::symlink_metadata(path).ok()?;

    if !metadata.file_type().is_file() || metadata.len() > MAX_COVER_BYTES {
        return None;
    }

    Some(metadata)
}

fn is_valid_cached_thumbnail(
    path: &Path,
    source_modified: Option<std::time::SystemTime>,
) -> bool {
    let metadata = match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => metadata,
        _ => return false,
    };

    if let Some(source_modified) = source_modified {
        let cache_modified = match metadata.modified() {
            Ok(modified) => modified,
            Err(_) => return false,
        };

        if cache_modified < source_modified {
            return false;
        }
    }

    matches!(
        image::image_dimensions(path),
        Ok((THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temporary_directory() -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock must be valid")
            .as_nanos();

        let path = std::env::temp_dir().join(format!(
            "tessel-thumbnail-test-{}-{suffix}",
            std::process::id()
        ));

        fs::create_dir_all(&path).expect("temporary directory must be created");
        path
    }

    #[test]
    fn sanitizes_game_ids_without_path_traversal() {
        let sanitized = sanitize_game_id(r"../Mi Juego\cover?:42");

        assert!(sanitized.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || character == '_'
                || character == '-'
        }));

        assert!(!sanitized.contains(".."));
        assert!(!sanitized.contains('/'));
        assert!(!sanitized.contains('\\'));
        assert_eq!(sanitize_game_id(""), "game");

        let path = thumbnail_path(Path::new("cache"), r"../Mi Juego\cover?:42");

        assert_eq!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("jpg")
        );
        assert!(!path.to_string_lossy().contains("..\\"));
        assert!(!path.to_string_lossy().contains("../"));
    }

    #[test]
    fn creates_and_reuses_a_300_by_450_thumbnail() {
        let directory = temporary_directory();
        let source = directory.join("cover.png");
        let cache = directory.join("cache");

        let image = image::RgbaImage::from_pixel(
            1024,
            2048,
            image::Rgba([20, 80, 140, 255]),
        );

        image.save(&source).expect("source image must be saved");

        let first = prepare_thumbnail(&cache, "game-123", Some(&source))
            .expect("thumbnail must be generated");

        assert_eq!(
            image::image_dimensions(&first).unwrap(),
            (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT)
        );

        let first_modified = fs::metadata(&first)
            .expect("thumbnail metadata must exist")
            .modified()
            .expect("thumbnail modification time must exist");

        let second = prepare_thumbnail(&cache, "game-123", Some(&source))
            .expect("cached thumbnail must be reused");

        let second_modified = fs::metadata(&second)
            .expect("thumbnail metadata must exist")
            .modified()
            .expect("thumbnail modification time must exist");

        assert_eq!(first, second);
        assert_eq!(first_modified, second_modified);

        fs::remove_dir_all(directory).expect("temporary directory must be removed");
    }

    #[test]
    fn regenerates_thumbnail_after_cache_dir_is_deleted() {
        let directory = temporary_directory();
        let permanent = directory
            .join("datos")
            .join("portadas")
            .join("portal-2")
            .join("cover.png");
        fs::create_dir_all(permanent.parent().unwrap()).unwrap();
        let cache = directory.join("cache");

        let image = image::RgbaImage::from_pixel(600, 900, image::Rgba([60, 140, 220, 255]));
        image.save(&permanent).unwrap();

        let first = prepare_thumbnail(&cache, "portal-2", Some(&permanent)).unwrap();
        assert!(first.is_file());

        // Borrar toda la caché de miniaturas no afecta a la portada permanente
        fs::remove_dir_all(&cache).unwrap();
        assert!(permanent.is_file());

        // Se regenera 300x450 desde la portada permanente sin red
        let regenerated = prepare_thumbnail(&cache, "portal-2", Some(&permanent)).unwrap();
        assert_eq!(first, regenerated);
        assert_eq!(
            image::image_dimensions(&regenerated).unwrap(),
            (THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT)
        );

        fs::remove_dir_all(directory).expect("temporary directory must be removed");
    }

    #[test]
    fn rejects_oversized_and_non_regular_cover_sources() {
        let directory = temporary_directory();
        let source = directory.join("cover.bin");

        fs::File::create(&source)
            .expect("test source must be created")
            .set_len(MAX_COVER_BYTES + 1)
            .expect("test source length must be set");

        assert!(validate_cover_source(&source).is_none());
        assert!(validate_cover_source(&directory).is_none());
        assert!(validate_cover_source(&directory.join("missing.png")).is_none());

        fs::remove_dir_all(directory).expect("temporary directory must be removed");
    }
}