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
    open_selected_with(path, tessel_win32_ffi::open_dir::open)
}

#[cfg(windows)]
fn open_selected_with(
    path: &Path,
    mut open_in: impl FnMut(&File, &std::ffi::OsStr) -> io::Result<File>,
) -> io::Result<File> {
    use std::{
        fs::OpenOptions,
        os::windows::fs::{MetadataExt, OpenOptionsExt},
        path::{Component, Prefix},
    };

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x02000000;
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

    let mut current = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(format!("{}:\\", char::from(letter)))?;
    for (i, node) in nodes.iter().enumerate() {
        current = open_in(&current, node)?;
        let meta = current.metadata()?;
        let expected = if i + 1 == nodes.len() { meta.is_file() } else { meta.is_dir() };
        if !expected || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(local_only());
        }
    }
    Ok(current)
}

#[cfg(not(windows))]
fn open_selected_file(_: &Path) -> io::Result<File> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Esta vista de comprobación solo está disponible en Windows.",
    ))
}

#[cfg(all(test, windows))]
#[test]
fn cambiar_la_carpeta_antes_de_abrir_el_manifest_no_desvia_la_lectura() -> io::Result<()> {
    use std::{fs, io::Read, process::Command};
    let base = std::env::temp_dir().join(format!("tessel-acf-{}", std::process::id()));
    fs::create_dir(&base)?;
    let parent = base.join("steamapps");
    let other = base.join("otra");
    let name = "appmanifest_42.acf";
    fs::create_dir(&parent)?;
    fs::create_dir(&other)?;
    fs::write(parent.join(name), b"original")?;
    fs::write(other.join(name), b"otro")?;
    let mut file = open_selected_with(&parent.join(name), |dir, part| {
        if part == name {
            fs::rename(&parent, base.join("anterior"))?;
            let made = Command::new("cmd").args(["/C", "mklink", "/J"]).args([&parent, &other]).output()?;
            assert!(made.status.success());
        }
        tessel_win32_ffi::open_dir::open(dir, part)
    })?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    assert_eq!(data, b"original");
    assert!(open_selected_file(&parent.join(name)).is_err());
    drop(file);
    fs::remove_dir_all(base)
}
