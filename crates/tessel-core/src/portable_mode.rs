#![forbid(unsafe_code)]
use std::path::{Path, PathBuf};
pub const PORTABLE_MARKER_FILE: &str = "tesselgg.portable";
pub const PORTABLE_PREFIX: &str = "{USB_ROOT}/";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoragePaths { pub is_portable: bool, pub root_dir: PathBuf, pub config_file: PathBuf, pub library_file: PathBuf, pub friends_file: PathBuf, pub profiles_dir: PathBuf, pub handlers_dir: PathBuf, pub mods_dir: PathBuf, pub cache_dir: PathBuf, pub backups_dir: PathBuf }
impl StoragePaths {
    pub fn resolve(exe_dir: &Path, cli_portable: bool) -> Self {
        let is_portable = cli_portable || exe_dir.join(PORTABLE_MARKER_FILE).is_file();
        let root_dir = if is_portable { exe_dir.join("TesselGG_Data") } else { exe_dir.to_path_buf() };
        Self { is_portable, config_file: root_dir.join("tesselgg_config.toml"), library_file: root_dir.join("library.toml"), friends_file: root_dir.join("friends.toml"), profiles_dir: root_dir.join("profiles"), handlers_dir: root_dir.join("handlers"), mods_dir: root_dir.join("mods"), cache_dir: root_dir.join("cache"), backups_dir: root_dir.join("backups"), root_dir }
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
