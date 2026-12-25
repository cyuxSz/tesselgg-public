#![forbid(unsafe_code)]
use anyhow::Result;

use crate::reason::Because;
use std::fmt;
use std::path::{Path, PathBuf};
pub const PORTABLE_MARKER_FILE: &str = "tesselgg.portable";
pub const USER_DATA_FOLDER: &str = "TesselGG";
pub const PORTABLE_PREFIX: &str = "{USB_ROOT}/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortableModeError {
    MissingUserDataDir,
}

impl fmt::Display for PortableModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingUserDataDir => f.write_str("No se encontró la carpeta de datos del usuario"),
        }
    }
}

impl std::error::Error for PortableModeError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths { pub is_portable: bool, pub root_dir: PathBuf, pub config_file: PathBuf, pub library_file: PathBuf, pub friends_file: PathBuf, pub profiles_dir: PathBuf, pub handlers_dir: PathBuf, pub mods_dir: PathBuf, pub cache_dir: PathBuf, pub backups_dir: PathBuf }
impl StoragePaths {
    /// `user_data` es la carpeta de datos del usuario (`%APPDATA%`); el modo portable no la necesita.
    pub fn resolve(exe_dir: &Path, cli_portable: bool, user_data: Option<&Path>) -> Result<Self> {
        let is_portable = cli_portable || exe_dir.join(PORTABLE_MARKER_FILE).is_file();
        let root_dir = if is_portable { exe_dir.join("TesselGG_Data") } else {
            user_data.filter(|d| d.is_absolute()).because(PortableModeError::MissingUserDataDir)?.join(USER_DATA_FOLDER)
        };
        Ok(Self { is_portable, config_file: root_dir.join("tesselgg_config.toml"), library_file: root_dir.join("library.toml"), friends_file: root_dir.join("friends.toml"), profiles_dir: root_dir.join("profiles"), handlers_dir: root_dir.join("handlers"), mods_dir: root_dir.join("mods"), cache_dir: root_dir.join("cache"), backups_dir: root_dir.join("backups"), root_dir })
    }
}
pub fn user_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    { std::env::var_os("APPDATA").map(PathBuf::from) }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    }
}
pub fn to_portable_exe_path(exe_dir: &Path, game_exe: &Path) -> String {
    let (es, gs) = (exe_dir.to_string_lossy(), game_exe.to_string_lossy());
    if es.len() >= 3 && gs.len() >= 3 && es[..3].eq_ignore_ascii_case(&gs[..3]) && es.as_bytes()[1] == b':' { return format!("{PORTABLE_PREFIX}{}", gs[3..].replace('\\', "/")); }
    gs.to_string()
}
pub fn resolve_portable_exe_path(exe_dir: &Path, stored: &str) -> PathBuf {
    if let Some(rel) = stored.strip_prefix(PORTABLE_PREFIX) {
        let es = exe_dir.to_string_lossy();
        if es.len() >= 3 && es.as_bytes()[1] == b':' { return PathBuf::from(&es[..3]).join(rel); }
    }
    PathBuf::from(stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usa_los_datos_del_usuario_o_la_carpeta_portable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (exe, data) = (dir.path().join("programa"), dir.path().join("datos"));
        std::fs::create_dir(&exe)?;
        let normal = StoragePaths::resolve(&exe, false, Some(&data))?;
        assert_eq!(normal.profiles_dir, data.join("TesselGG").join("profiles"));
        assert!(StoragePaths::resolve(&exe, false, None).is_err());
        assert!(StoragePaths::resolve(&exe, false, Some(Path::new("relativa"))).is_err());

        let portable = exe.join("TesselGG_Data").join("profiles");
        assert_eq!(StoragePaths::resolve(&exe, true, None)?.profiles_dir, portable);
        std::fs::write(exe.join(PORTABLE_MARKER_FILE), b"")?;
        assert_eq!(StoragePaths::resolve(&exe, false, Some(&data))?.profiles_dir, portable);
        Ok(())
    }
}
