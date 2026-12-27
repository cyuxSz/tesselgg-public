//! Dónde está instalada cada tienda, según lo que ella misma registra. Todo es de solo lectura.
#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{self, Read};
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

/// Cada paso parte de la carpeta ya abierta y no de su ruta: un cambio a mitad no lleva a otro sitio.
#[cfg(windows)]
mod handles {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::fs::OpenOptionsExt;

    pub(super) fn open_dir(dir: &Path) -> io::Result<File> {
        // Sin esto Windows no abre carpetas.
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(dir)
    }

    pub(super) fn identity(dir: &File) -> io::Result<(u64, u64)> {
        tessel_win32_ffi::open_dir::identity(dir).map(|(disk, number)| (disk.into(), number))
    }

    pub(super) fn open_in(dir: &File, name: &OsStr) -> io::Result<File> {
        tessel_win32_ffi::open_dir::open(dir, name)
    }
}

#[cfg(unix)]
mod handles {
    use super::*;
    use rustix::fs::{Mode, OFlags, openat};
    use std::ffi::OsStr;

    pub(super) fn open_dir(dir: &Path) -> io::Result<File> {
        File::open(dir)
    }

    pub(super) fn identity(dir: &File) -> io::Result<(u64, u64)> {
        use std::os::unix::fs::MetadataExt;
        dir.metadata().map(|meta| (meta.dev(), meta.ino()))
    }

    pub(super) fn open_in(dir: &File, name: &OsStr) -> io::Result<File> {
        // `NONBLOCK`: abrir una tubería no se queda esperando.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        Ok(openat(dir, name, flags, Mode::empty())?.into())
    }
}

/// Distingue esta carpeta de otra que ocupe después su lugar, y la reconoce si se mueve en el mismo disco.
/// `None` si no se puede saber.
pub fn folder_id(dir: &Path) -> Option<String> {
    let (disk, number) = handles::identity(&handles::open_dir(dir).ok()?).ok()?;
    // Hay discos que no numeran sus carpetas.
    (number != 0).then(|| format!("{disk:x}-{number:x}"))
}

/// Abre un archivo normal de dentro de `root`. Ni él ni las carpetas intermedias pueden ser
/// enlaces; `root` sí, porque es la carpeta que se eligió.
pub fn open_inside(root: &Path, relative: &Path) -> io::Result<File> {
    let mut current = handles::open_dir(root)?;
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        current = handles::open_in(&current, name)?;
        let kind = current.metadata()?.file_type();
        let expected = if parts.peek().is_some() { kind.is_dir() } else { kind.is_file() };
        if kind.is_symlink() || !expected {
            return Err(io::Error::other(format!("{} is not a plain file", relative.display())));
        }
    }
    if !current.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(current)
}

/// Abre un archivo normal sin seguirlo si es un enlace.
pub(crate) fn open_plain(path: &Path) -> io::Result<File> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
    open_inside(dir, Path::new(name))
}

fn read_opened(file: File, max: u64) -> Option<Vec<u8>> {
    let size = file.metadata().ok()?.len();
    if size > max {
        return None;
    }
    let mut bytes = Vec::with_capacity(size as usize);
    // Puede crecer entre la medida y la lectura.
    file.take(max + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

/// Lee un archivo normal, sin seguirlo si es un enlace, solo si no pasa de `max` bytes.
pub(crate) fn read_limited(path: &Path, max: u64) -> Option<Vec<u8>> {
    read_opened(open_plain(path).ok()?, max)
}

/// Como `read_limited`, y tampoco sigue enlaces en las carpetas que hay entre `root` y el archivo.
pub(crate) fn read_limited_inside(root: &Path, relative: &Path, max: u64) -> Option<Vec<u8>> {
    read_opened(open_inside(root, relative).ok()?, max)
}

/// Ruta absoluta de este equipo; una de red podría tardar o enviar credenciales.
pub(crate) fn local_path(raw: &str) -> Option<PathBuf> {
    path_on_a_drive(raw).filter(|path| !is_network_path(path))
}

/// Ruta absoluta con su disco. Puede ser una unidad de red ya conectada, pero no `\\servidor`.
fn path_on_a_drive(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"').trim();
    let path = if cfg!(windows) { PathBuf::from(raw.replace('/', "\\")) } else { PathBuf::from(raw) };
    let on_a_drive = path.is_absolute()
        && !path.to_string_lossy().starts_with(r"\\")
        && !is_network_path_with(&path, |_| false);
    on_a_drive.then_some(path)
}

/// Si la ruta no es de un disco de este equipo, por cómo está escrita o porque su letra es una
/// unidad de red. Mirar una de red ya podría enviar credenciales, así que se pregunta antes de
/// tocarla. Las relativas no salen del equipo.
pub fn is_network_path(path: &Path) -> bool {
    is_network_path_with(path, tessel_win32_ffi::selected_file::remote_drive)
}

fn is_network_path_with(path: &Path, remote_drive: impl Fn(u8) -> bool) -> bool {
    cfg!(windows)
        && match path.components().next() {
            Some(Component::Prefix(prefix)) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => remote_drive(letter),
                // Un disco montado en una carpeta, sin letra.
                Prefix::Verbatim(name) => !name.to_string_lossy().starts_with("Volume{"),
                _ => true,
            },
            // Sin disco: `\??\UNC\…` también llega a la red.
            Some(Component::RootDir) => true,
            _ => false,
        }
}

/// Límite de enlaces seguidos: uno puede llevar a otro, o a sí mismo.
const MAX_LINKS: usize = 40;

/// Adónde lleva el primer enlace de la ruta, con lo que quede detrás; `None` si no hay ninguno.
fn follow_first_link(path: &Path) -> io::Result<Option<PathBuf>> {
    let mut seen = PathBuf::new();
    let mut parts = path.components();
    while let Some(part) = parts.next() {
        seen.push(part);
        if !matches!(part, Component::Normal(_)) || !fs::symlink_metadata(&seen)?.is_symlink() {
            continue;
        }
        let mut next = seen.parent().unwrap_or(&seen).join(fs::read_link(&seen)?);
        next.extend(parts);
        return Ok(Some(next));
    }
    Ok(None)
}

/// Adónde lleva una ruta después de seguir sus enlaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// Algo de este equipo que existe, con su ruta verdadera. Quien lo lea después debe usar esta
    /// ruta: por la original se volvería a pasar por enlaces que ya pudieron cambiar.
    Local(PathBuf),
    /// Sale a la red, directamente o por un enlace. No se ha mirado.
    Network,
    /// No existe, no es absoluta o no se pudo comprobar.
    Unknown,
}

/// Sigue los enlaces de una ruta sin salir nunca a la red: cada uno se comprueba antes de seguirlo.
pub fn destination(path: &Path) -> Destination {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        if is_network_path(&path) {
            return Destination::Network;
        }
        if !path.is_absolute() {
            return Destination::Unknown;
        }
        match follow_first_link(&path) {
            Ok(Some(next)) => {
                path = next;
                continue;
            }
            Ok(None) => {}
            Err(_) => return Destination::Unknown,
        }
        let Ok(real) = fs::canonicalize(&path) else { return Destination::Unknown };
        let real = match real.to_str().and_then(|real| real.strip_prefix(r"\\?\")) {
            Some(plain) if Path::new(plain).is_absolute() => PathBuf::from(plain),
            _ => real,
        };
        return if is_network_path(&real) { Destination::Network } else { Destination::Local(real) };
    }
    Destination::Unknown
}

/// Ruta verdadera de algo de este equipo. `None` si no existe o si, directamente o por un enlace,
/// sale a la red.
pub(crate) fn resolve_local(path: &Path) -> Option<PathBuf> {
    match destination(path) {
        Destination::Local(real) => Some(real),
        Destination::Network | Destination::Unknown => None,
    }
}

/// Ruta verdadera de un programa, solo si está dentro de la carpeta `dir` de este equipo.
pub(crate) fn program_inside(dir: &Path, exe: &Path) -> Option<PathBuf> {
    let (dir, exe) = (resolve_local(dir)?, resolve_local(exe)?);
    (exe.starts_with(&dir) && exe.is_file()).then_some(exe)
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
    (is_exe && resolve_local(&path)?.is_file()).then_some(path)
}

/// Carpetas de este equipo que existen, sin repetir y con su nombre real.
fn existing_dirs(candidates: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in candidates.into_iter().filter_map(|dir| resolve_local(&dir)) {
        if dir.is_dir() && !found.contains(&dir) {
            found.push(dir);
        }
    }
    found
}

/// Como `existing_dirs`, pero conserva las que están en la red: hay quien tiene ahí su biblioteca de
/// Steam. Esas se quedan con la ruta que se conoce, sin seguir sus enlaces una a una.
fn existing_steam_dirs(
    candidates: impl IntoIterator<Item = PathBuf>,
    destination: impl Fn(&Path) -> Destination,
) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in candidates {
        let dir = match destination(&dir) {
            Destination::Local(real) => real,
            Destination::Network => dir,
            Destination::Unknown => continue,
        };
        if dir.is_dir() && !found.contains(&dir) {
            found.push(dir);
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
    .filter_map(|(hive, key, value)| path_on_a_drive(&read_string(hive, key, value)?))
    .chain(program_files().into_iter().map(|dir| dir.join("Steam")))
    .collect();
    #[cfg(not(windows))]
    let candidates = env_dir("HOME").map_or_else(Vec::new, |home| {
        unix_steam_dirs(&home, env_dir("XDG_DATA_HOME"), cfg!(target_os = "macos"))
    });
    existing_steam_dirs(candidates, destination)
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

/// Un juego que el lanzador de Epic da por instalado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicInstall {
    /// Su `AppName`; vacío si el registro no lo dice.
    pub app: String,
    pub dir: PathBuf,
}

/// Los juegos que el lanzador de Epic da por instalados. Salen de su propio registro y no del
/// manifiesto de cada juego: sirven para comprobar lo que diga ese manifiesto. `None` si no hay
/// registro o no se entiende, que no es lo mismo que no tener ninguno.
pub fn epic_installs() -> Option<Vec<EpicInstall>> {
    let base = if cfg!(windows) {
        Some(env_dir("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")))
    } else if cfg!(target_os = "macos") {
        env_dir("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        None
    };
    epic_installs_in(
        &base?
            .join("Epic")
            .join("UnrealEngineLauncher")
            .join("LauncherInstalled.dat"),
    )
}

/// La carpeta del registro tampoco puede ser un enlace.
fn epic_installs_in(record: &Path) -> Option<Vec<EpicInstall>> {
    let root = record.parent()?.parent()?;
    let raw = read_limited_inside(root, record.strip_prefix(root).ok()?, MAX_EPIC_RECORD_BYTES)?;
    let raw = serde_json::from_slice::<serde_json::Value>(&raw).ok()?;
    let install = |game: &serde_json::Value| {
        Some(EpicInstall {
            app: game["AppName"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_owned(),
            dir: local_path(game["InstallLocation"].as_str()?)?,
        })
    };
    Some(
        raw["InstallationList"]
            .as_array()?
            .iter()
            .filter_map(install)
            .collect(),
    )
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

/// Carpeta donde está instalado el lanzador de Epic al que pertenece `exe`.
fn epic_launcher_dir(exe: &Path) -> Option<PathBuf> {
    let parent = exe.parent()?;
    let mut tail = parent.components().rev().map(|part| part.as_os_str().to_ascii_lowercase());
    let nested = tail.next().is_some_and(|name| name == "win64" || name == "win32")
        && tail.next().is_some_and(|name| name == "binaries")
        && tail.next().is_some_and(|name| name == "portal");
    let dir = if nested { parent.ancestors().nth(3)? } else { parent };
    Some(dir.to_path_buf())
}

/// Programa de la tienda instalado en este equipo. `None` si no está o el sistema no es Windows.
pub fn client_executable(source: GameSource) -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let in_program_files = |tail: &str| -> Vec<PathBuf> {
        program_files().into_iter().map(|dir| dir.join(tail)).collect()
    };
    // Cada programa, con la carpeta de la instalación a la que pertenece.
    let candidates: Vec<(PathBuf, PathBuf)> = match source {
        GameSource::Steam => {
            steam_roots().into_iter().map(|dir| (dir.join("steam.exe"), dir)).collect()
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
            .filter_map(|exe| Some((exe.clone(), epic_launcher_dir(&exe)?)))
            .collect()
        }
        GameSource::GogGalaxy => [
            r"SOFTWARE\WOW6432Node\GOG.com\GalaxyClient\paths",
            r"SOFTWARE\GOG.com\GalaxyClient\paths",
        ]
        .into_iter()
        .filter_map(|key| local_path(&read_string(Hive::LocalMachine, key, "client")?))
        .chain(in_program_files("GOG Galaxy"))
        .map(|dir| (dir.join("GalaxyClient.exe"), dir))
        .collect(),
        GameSource::BattleNet => UNINSTALL_KEYS
            .into_iter()
            .filter_map(|(hive, root)| {
                let key = format!(r"{root}\Battle.net");
                local_path(&read_string(hive, &key, "InstallLocation")?)
            })
            .chain(in_program_files("Battle.net"))
            .map(|dir| (dir.join("Battle.net.exe"), dir))
            .collect(),
        GameSource::LocalCustom => Vec::new(),
    };
    candidates.into_iter().find_map(|(exe, dir)| program_inside(&dir, &exe))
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
    fn epic_installs_come_from_the_launcher_record() {
        let dir = tempfile::tempdir().unwrap();
        let record = dir.path().join("LauncherInstalled.dat");
        assert_eq!(epic_installs_in(&record), None);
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
            {"InstallLocation": two.to_str()},
        ]});
        fs::write(&record, mixed.to_string()).unwrap();
        let install = |app: &str, dir| EpicInstall {
            app: app.to_owned(),
            dir,
        };
        assert_eq!(
            epic_installs_in(&record),
            Some(vec![install("Quail", one), install("", two)])
        );
        for useless in ["", "roto", "[]", "{}", r#"{"InstallationList":{}}"#] {
            fs::write(&record, useless).unwrap();
            assert_eq!(epic_installs_in(&record), None, "{useless}");
        }
        // Una lista vacía sí dice algo: Epic no tiene ningún juego instalado.
        fs::write(&record, r#"{"InstallationList":[]}"#).unwrap();
        assert_eq!(epic_installs_in(&record), Some(Vec::new()));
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
    fn steam_libraries_on_a_network_drive_are_kept() {
        let mapped = if cfg!(windows) { "Z:/Steam" } else { "/red/Steam" };
        assert!(path_on_a_drive(mapped).is_some());
        for bad in ["", "Steam", r"\\servidor\Steam", "//?/UNC/servidor/Steam"] {
            assert!(cfg!(not(windows)) && bad.starts_with("//") || path_on_a_drive(bad).is_none(), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let (shared, gone) = (dir.path().join("red"), dir.path().join("apagada"));
        fs::create_dir(&shared).unwrap();
        let found = existing_steam_dirs(
            [shared.clone(), gone, dir.path().to_path_buf(), shared.clone()],
            |path| if path == dir.path() { Destination::Unknown } else { Destination::Network },
        );
        assert_eq!(found, [shared.clone()]);
        // Las de este equipo siguen saliendo con su ruta verdadera, una sola vez.
        let found = existing_steam_dirs([shared.join("."), shared.clone()], destination);
        assert_eq!(found, existing_dirs([shared]));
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
    fn mapped_network_drives_are_network_paths() {
        let remote = |letter: u8| letter.eq_ignore_ascii_case(&b'Z');
        for (path, network) in [
            (r"Z:\Steam", true),
            ("z:/Steam", true),
            (r"\\?\Z:\Steam", true),
            (r"C:\Steam", false),
            (r"\\?\C:\Steam", false),
            (r"\\?\Volume{0a1b}\Steam", false),
            (r"Steam\Z:", false),
            ("", false),
        ] {
            let found = is_network_path_with(Path::new(path), remote);
            assert_eq!(found, network && cfg!(windows), "{path}");
        }
        let home = std::env::temp_dir();
        assert!(!is_network_path(&home), "{home:?}");
    }

    #[test]
    fn files_are_never_read_through_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (data, outside) = (dir.path().join("Data"), dir.path().join("Fuera"));
        fs::create_dir_all(data.join("Catalog/sub")).unwrap();
        fs::create_dir_all(outside.join("sub")).unwrap();
        for file in [data.join("Catalog/a"), data.join("Catalog/sub/a"), outside.join("a"), outside.join("sub/a")] {
            fs::write(file, b"1234").unwrap();
        }
        link_dir(&outside, &data.join("Enlace"));
        link_dir(&outside, &data.join("Catalog").join("enlace"));
        let read = |relative: &str, max| read_limited_inside(&data, Path::new(relative), max);
        for good in ["Catalog/a", "Catalog/sub/a"] {
            assert_eq!(read(good, 4).as_deref(), Some(&b"1234"[..]), "{good}");
            assert!(read(good, 3).is_none(), "{good}");
        }
        for bad in ["Enlace/a", "Enlace/sub/a", "Catalog/enlace/a", "Catalog/enlace/sub/a", "Enlace"] {
            assert!(data.join(bad).exists(), "{bad}");
            assert!(read(bad, 4).is_none(), "{bad}");
        }
        for bad in ["", "Catalog", "Catalog/no", "Catalog/../Catalog/a", "../Fuera/a", "Catalog/a/b"] {
            assert!(read(bad, 4).is_none(), "{bad}");
        }
        // La carpeta elegida sí puede ser un enlace: es la que dijo la tienda.
        let linked = dir.path().join("Datos");
        link_dir(&data, &linked);
        assert!(read_limited_inside(&linked, Path::new("Catalog/a"), 4).is_some());

        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.join("a"), data.join("suelto")).unwrap();
        // En Windows enlazar un archivo puede pedir permisos.
        #[cfg(windows)]
        let _ = std::os::windows::fs::symlink_file(outside.join("a"), data.join("suelto"));
        assert!(open_plain(&data.join("suelto")).is_err());
        assert!(read_limited(&data.join("suelto"), 4).is_none());
    }

    #[test]
    fn links_are_resolved_and_the_ones_that_fail_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let steam = root.join("Steam");
        fs::create_dir_all(steam.join("bin")).unwrap();
        let (one, two, lost) = (root.join("uno"), root.join("dos"), root.join("perdido"));
        link_dir(&steam, &one);
        link_dir(&one, &two);
        let gone = root.join("borrada");
        fs::create_dir(&gone).unwrap();
        link_dir(&gone, &lost);
        fs::remove_dir(&gone).unwrap();
        assert_eq!(resolve_local(&two.join("bin")), Some(steam.join("bin")));
        assert_eq!(resolve_local(&two.join("bin").join("..")), Some(steam.clone()));
        assert_eq!(existing_dirs([two, lost.clone(), steam.clone(), one]), [steam]);
        assert_eq!(resolve_local(&lost), None);
        assert_eq!(resolve_local(Path::new("relativa")), None);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("b"), root.join("a")).unwrap();
            std::os::unix::fs::symlink(root.join("a"), root.join("b")).unwrap();
            assert_eq!(resolve_local(&root.join("a")), None);
        }
        // Crear un enlace a la red puede pedir permisos. No se llega a mirar el servidor.
        #[cfg(windows)]
        {
            let share = root.join("red");
            if std::os::windows::fs::symlink_dir(r"\\servidor.invalid\juegos", &share).is_ok() {
                assert_eq!(resolve_local(&share), None);
                assert_eq!(resolve_local(&share.join("steam.exe")), None);
            }
        }
    }

    #[test]
    fn a_store_program_must_be_inside_its_installation() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (client, other) = (root.join("Launcher"), root.join("Launcher 2"));
        let bin = client.join("Portal").join("Binaries").join("Win64");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&other).unwrap();
        let (exe, stranger) = (bin.join("Tienda.exe"), other.join("Tienda.exe"));
        fs::write(&exe, b"x").unwrap();
        fs::write(&stranger, b"x").unwrap();
        assert_eq!(epic_launcher_dir(&exe), Some(client.clone()));
        assert_eq!(epic_launcher_dir(&stranger), Some(other.clone()));
        assert_eq!(program_inside(&client, &exe), Some(exe.clone()));
        assert_eq!(program_inside(&client, &stranger), None);
        assert_eq!(program_inside(&client, &client.join("../Launcher 2/Tienda.exe")), None);
        assert_eq!(program_inside(&client, &bin), None);
        assert_eq!(program_inside(&client, &bin.join("no.exe")), None);
        link_dir(&other, &client.join("enlace"));
        assert!(client.join("enlace/Tienda.exe").is_file());
        assert_eq!(program_inside(&client, &client.join("enlace").join("Tienda.exe")), None);
    }
}
