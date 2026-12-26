//! Read-only path validation for an explicitly selected local Steam `.acf` manifest.
//! Separated from any native file dialog so parser/path checks can be verified independently.
#![forbid(unsafe_code)]

use std::{fs::File, io, path::Path};
use tessel_core::selected_steam::{
    evaluate_selection_choice, manifest_file_id, read_selected_steam_manifest,
    SelectedManifestOutcome, SelectedSteamGame,
};

pub fn inspect_optional_steam_path(choice: Option<&Path>) -> SelectedManifestOutcome {
    evaluate_selection_choice(choice, open_selected_file)
}

pub fn inspect_steam_path(path: &Path) -> io::Result<SelectedSteamGame> {
    let name = path
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Elige un archivo appmanifest_<id>.acf de Steam.",
            )
        })?;
    if manifest_file_id(name).is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Elige un archivo appmanifest_<id>.acf de Steam.",
        ));
    }
    let file = open_selected_file(path)?;
    read_selected_steam_manifest(name, file)
}

#[cfg(windows)]
fn open_selected_file(path: &Path) -> io::Result<File> {
    use std::{
        fs::{self, OpenOptions},
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::{Component, PathBuf, Prefix},
    };

    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x00200000;
    let local_only = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "Elige un archivo físico en una unidad local, sin enlaces ni rutas de red.",
        )
    };

    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(local_only());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(local_only());
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(local_only());
    }
    let nodes: Vec<_> = parts
        .map(|part| match part {
            Component::Normal(v) if !v.to_string_lossy().contains(':') => Ok(v),
            _ => Err(local_only()),
        })
        .collect::<io::Result<_>>()?;
    if nodes.is_empty() || !tessel_win32_ffi::selected_file::local_drive(letter) {
        return Err(local_only());
    }

    let mut cursor = PathBuf::from(format!("{}:\\", char::from(letter)));
    for node in &nodes {
        cursor.push(node);
        if fs::symlink_metadata(&cursor)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(local_only());
        }
    }

    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(cursor)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(local_only());
    }
    Ok(file)
}

#[cfg(not(windows))]
fn open_selected_file(_: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Esta vista de comprobación solo está disponible en Windows.",
    ))
}
