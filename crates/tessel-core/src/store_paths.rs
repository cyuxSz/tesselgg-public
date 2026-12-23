//! Dónde está instalada cada tienda, según lo que ella misma registra. Todo es de solo lectura.
#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf, Prefix};

use tessel_win32_ffi::registry::{Hive, read_string, subkeys};

use crate::scanners::GameSource;

const UNINSTALL_KEYS: [(Hive, &str); 3] = [
    (Hive::LocalMachine, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::LocalMachine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (Hive::CurrentUser, r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
];

const MAX_EPIC_RECORD_BYTES: u64 = 16 * 1024 * 1024;

/// Programa que Windows ofrece desinstalar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallEntry {
    pub name: String,
    pub publisher: String,
    pub command: String,
    pub icon: String,
    pub location: String,
}

/// Lee un archivo normal, sin seguir enlaces, solo si no pasa de `max` bytes.
pub(crate) fn read_limited(path: &Path, max: u64) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > max {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    // Puede crecer entre la medida y la lectura.
    File::open(path).ok()?.take(max + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

/// Ruta absoluta de este equipo; una de red podría tardar o enviar credenciales.
pub(crate) fn local_path(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"').trim();
    let path = if cfg!(windows) { PathBuf::from(raw.replace('/', "\\")) } else { PathBuf::from(raw) };
    (path.is_absolute() && !path.to_string_lossy().starts_with(r"\\")).then_some(path)
}

/// Si, por cómo está escrita, la ruta no es de un disco de este equipo. Mirar una de red ya podría
/// enviar credenciales, así que se pregunta antes de tocarla. Las relativas no salen del equipo.
pub fn is_network_path(path: &Path) -> bool {
    cfg!(windows)
        && match path.components().next() {
            Some(Component::Prefix(prefix)) => {
                !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
            }
            // Sin disco: `\??\UNC\…` también llega a la red.
            Some(Component::RootDir) => true,
            _ => false,
        }
}

/// Programa de un valor como `"C:\Juego\juego.exe",0`.
pub(crate) fn exe_from_icon(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    let path = match raw.rsplit_once(',') {
        Some((path, index)) if index.trim().parse::<i32>().is_ok() => path,
        _ => raw,
    };
    let path = local_path(path)?;
    let is_exe = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
    (is_exe && path.is_file()).then_some(path)
}

/// Carpetas que existen, sin repetir y con su nombre real.
fn existing_dirs(candidates: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in candidates.into_iter().filter(|dir| dir.is_dir()) {
        let real = match fs::canonicalize(&dir) {
            Ok(real) => match real.to_string_lossy().strip_prefix(r"\\?\") {
                Some(plain) if !plain.starts_with("UNC\\") => PathBuf::from(plain),
                Some(_) => dir,
                None => real.clone(),
            },
            Err(_) => dir,
        };
        if !found.contains(&real) {
            found.push(real);
        }
    }
    found
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|dir| dir.is_absolute())
}

fn program_files() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let mut dirs: Vec<PathBuf> =
        ["ProgramFiles(x86)", "ProgramFiles"].into_iter().filter_map(env_dir).collect();
    dirs.extend([r"C:\Program Files (x86)", r"C:\Program Files"].map(PathBuf::from));
    dirs
}

/// Carpetas de Steam en Linux (paquete normal, Flatpak y Snap) y macOS.
#[cfg(any(not(windows), test))]
fn unix_steam_dirs(home: &Path, xdg_data: Option<PathBuf>, macos: bool) -> Vec<PathBuf> {
    if macos {
        return vec![home.join("Library/Application Support/Steam")];
    }
    let mut dirs: Vec<PathBuf> = xdg_data.map(|data| data.join("Steam")).into_iter().collect();
    dirs.extend(
        [
            ".local/share/Steam",
            ".steam/steam",
            ".steam/root",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/data/Steam",
            "snap/steam/common/.local/share/Steam",
        ]
        .map(|dir| home.join(dir)),
    );
    dirs
}

/// Carpetas de Steam que existen; primero la que usa la cuenta actual.
pub fn steam_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    let candidates: Vec<PathBuf> = [
        (Hive::CurrentUser, r"Software\Valve\Steam", "SteamPath"),
        (Hive::LocalMachine, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (Hive::LocalMachine, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ]
    .into_iter()
    .filter_map(|(hive, key, value)| local_path(&read_string(hive, key, value)?))
    .chain(program_files().into_iter().map(|dir| dir.join("Steam")))
    .collect();
    #[cfg(not(windows))]
    let candidates = env_dir("HOME").map_or_else(Vec::new, |home| {
        unix_steam_dirs(&home, env_dir("XDG_DATA_HOME"), cfg!(target_os = "macos"))
    });
    existing_dirs(candidates)
}

/// Carpetas `Data` del lanzador de Epic que existen.
pub fn epic_data_dirs() -> Vec<PathBuf> {
    let registered = [
        r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher",
        r"SOFTWARE\Epic Games\EpicGamesLauncher",
    ]
    .into_iter()
    .filter_map(|key| local_path(&read_string(Hive::LocalMachine, key, "AppDataPath")?));
    let manifests = read_string(Hive::CurrentUser, r"Software\Epic Games\EOS", "ModSdkMetadataDir")
        .and_then(|dir| Some(local_path(&dir)?.parent()?.to_path_buf()));
    let mut candidates: Vec<PathBuf> = registered.chain(manifests).collect();
    if cfg!(windows) {
        let program_data = env_dir("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        candidates.push(program_data.join(r"Epic\EpicGamesLauncher\Data"));
    } else if cfg!(target_os = "macos")
        && let Some(home) = env_dir("HOME")
    {
        candidates.push(home.join("Library/Application Support/Epic/EpicGamesLauncher/Data"));
    }
    existing_dirs(candidates)
}

/// Carpetas de los juegos que el lanzador de Epic da por instalados. Salen de su propio registro y
/// no del manifiesto de cada juego: sirven para comprobar lo que diga ese manifiesto.
pub fn epic_installed_dirs() -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        Some(env_dir("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")))
    } else if cfg!(target_os = "macos") {
        env_dir("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        None
    };
    base.map_or_else(Vec::new, |base| {
        epic_dirs_in(&base.join("Epic").join("UnrealEngineLauncher").join("LauncherInstalled.dat"))
    })
}

fn epic_dirs_in(record: &Path) -> Vec<PathBuf> {
    let Some(raw) = read_limited(record, MAX_EPIC_RECORD_BYTES) else { return Vec::new() };
    let Ok(raw) = serde_json::from_slice::<serde_json::Value>(&raw) else { return Vec::new() };
    let games = raw["InstallationList"].as_array().map_or(&[][..], Vec::as_slice);
    games.iter().filter_map(|game| local_path(game["InstallLocation"].as_str()?)).collect()
}

/// Programas que Windows ofrece desinstalar; vacío en otros sistemas.
pub fn uninstall_entries() -> Vec<UninstallEntry> {
    let mut entries = Vec::new();
    for (hive, root) in UNINSTALL_KEYS {
        for name in subkeys(hive, root) {
            let key = format!(r"{root}\{name}");
            let text = |value| read_string(hive, &key, value).unwrap_or_default();
            let entry = UninstallEntry {
                name: text("DisplayName"),
                publisher: text("Publisher"),
                command: text("UninstallString"),
                icon: text("DisplayIcon"),
                location: text("InstallLocation"),
            };
            if !entry.name.is_empty() {
                entries.push(entry);
            }
        }
    }
    entries
}

/// Programa de la tienda instalado en este equipo. `None` si no está o el sistema no es Windows.
pub fn client_executable(source: GameSource) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let in_program_files = |tail: &str| -> Vec<PathBuf> {
        program_files().into_iter().map(|dir| dir.join(tail)).collect()
    };
    let candidates: Vec<PathBuf> = match source {
        GameSource::Steam => {
            steam_roots().into_iter().map(|dir| dir.join("steam.exe")).collect()
        }
        GameSource::EpicGames => {
            let updater = r"SOFTWARE\WOW6432Node\EpicGames\Epic Games Updater";
            let local = env_dir("LOCALAPPDATA");
            [
                read_string(Hive::LocalMachine, updater, "EpicGamesLauncherExecutable"),
                read_string(Hive::ClassesRoot, r"com.epicgames.launcher\DefaultIcon", ""),
                read_string(Hive::CurrentUser, r"Software\Epic Games\EOS", "ModSdkCommand"),
            ]
            .into_iter()
            .flatten()
            .filter_map(|raw| exe_from_icon(&raw))
            .chain(in_program_files(r"Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe"))
            .chain(in_program_files(r"Epic Games\Launcher\Portal\Binaries\Win32\EpicGamesLauncher.exe"))
            .chain(local.map(|dir| dir.join(r"Epic Games\Launcher\EpicGamesLauncher.exe")))
            .collect()
        }
        GameSource::GogGalaxy => [
            r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths",
            r"SOFTWARE\GOG.com\GalaxyClient\paths",
        ]
        .into_iter()
        .filter_map(|key| local_path(&read_string(Hive::LocalMachine, key, "client")?))
        .map(|dir| dir.join("GalaxyClient.exe"))
        .chain(in_program_files(r"GOG Galaxy\GalaxyClient.exe"))
        .collect(),
        GameSource::BattleNet => UNINSTALL_KEYS
            .into_iter()
            .filter_map(|(hive, root)| {
                let key = format!(r"{root}\Battle.net");
                local_path(&read_string(hive, &key, "InstallLocation")?)
            })
            .map(|dir| dir.join("Battle.net.exe"))
            .chain(in_program_files(r"Battle.net\Battle.net.exe"))
            .collect(),
        GameSource::LocalCustom => Vec::new(),
    };
    candidates.into_iter().find(|exe| exe.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limited_reads_reject_big_files_and_folders() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        fs::write(&file, b"1234").unwrap();
        assert_eq!(read_limited(&file, 4).unwrap(), b"1234");
        assert!(read_limited(&file, 3).is_none());
        assert!(read_limited(dir.path(), 4).is_none());
        assert!(read_limited(&dir.path().join("no"), 4).is_none());
    }

    #[test]
    fn paths_outside_the_local_disks_are_recognized_without_touching_them() {
        for local in [r"C:\Juegos\a.exe", "c:/Juegos", r"\\?\C:\Juegos", "juego.exe", r"..\juego.exe", ""] {
            assert!(!is_network_path(Path::new(local)), "{local}");
        }
        for remote in [
            r"\\servidor\juegos\a.exe",
            "//servidor/juegos/a.exe",
            r"\/servidor\juegos",
            r"\\?\UNC\servidor\juegos",
            "//?/UNC/servidor/juegos",
            r"\\.\UNC\servidor\juegos",
            r"\??\UNC\servidor\juegos",
            r"\\?\GLOBALROOT\Device\Mup\servidor\juegos",
        ] {
            assert_eq!(is_network_path(Path::new(remote)), cfg!(windows), "{remote}");
        }
    }

    #[test]
    fn epic_folders_come_from_the_launcher_record() {
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join("LauncherInstalled.dat");
        assert!(epic_dirs_in(&record).is_empty());
        let (one, two) = (dir.path().join("Uno"), dir.path().join("Dos ñ"));
        let game = |location: serde_json::Value| {
            serde_json::json!({"InstallLocation": location, "AppName": "Quail"})
        };
        let mixed = serde_json::json!({"InstallationList": [
            game(one.to_str().into()),
            {"AppName": "Sin carpeta"},
            game(7.into()),
            game("".into()),
            game("relativa".into()),
            game(r"\\servidor\juegos".into()),
            "suelto",
            game(two.to_str().into()),
        ]});
        fs::write(&record, mixed.to_string()).unwrap();
        assert_eq!(epic_dirs_in(&record), [one, two]);
        for useless in ["", "roto", "[]", "{}", r#"{"InstallationList":{}}"#, r#"{"InstallationList":[]}"#] {
            fs::write(&record, useless).unwrap();
            assert!(epic_dirs_in(&record).is_empty(), "{useless}");
        }
    }

    #[test]
    fn steam_is_searched_in_every_known_folder() {
        let home = Path::new("/home/ana");
        let linux = unix_steam_dirs(home, Some("/datos".into()), false);
        assert_eq!(linux[0], Path::new("/datos/Steam"));
        for dir in [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ] {
            assert!(linux.contains(&home.join(dir)), "{dir}");
        }
        let mac = unix_steam_dirs(home, None, true);
        assert_eq!(mac, [home.join("Library/Application Support/Steam")]);
    }

    #[test]
    fn folders_are_listed_once_and_only_if_they_exist() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        fs::create_dir(&steam).unwrap();
        fs::write(dir.path().join("archivo"), b"").unwrap();
        let found = existing_dirs([
            steam.clone(),
            dir.path().join("no"),
            dir.path().join("archivo"),
            steam.join("."),
        ]);
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("Steam") && !found[0].to_string_lossy().starts_with(r"\\?\"));
    }

    #[test]
    fn icon_values_give_the_program_only_if_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Mi juego, 2.exe");
        let icon = dir.path().join("icono.ico");
        fs::write(&exe, b"").unwrap();
        fs::write(&icon, b"").unwrap();
        let text = exe.to_string_lossy();
        for raw in [
            text.to_string(),
            format!("{text},0"),
            format!("\"{text}\",-101"),
            format!(" \"{text}\" "),
        ] {
            assert_eq!(exe_from_icon(&raw).as_deref(), Some(exe.as_path()), "{raw}");
        }
        let icon = icon.to_string_lossy();
        for raw in ["", ",", ",0", "juego.exe", r"\\servidor\juego.exe", "//servidor/juego.exe", &icon] {
            assert_eq!(exe_from_icon(raw), None, "{raw}");
        }
    }
}
