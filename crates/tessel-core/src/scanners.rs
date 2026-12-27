#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::local_title;
use crate::cover_fetch::is_store_cover_url;
use crate::store_covers::{
    EpicCatalog, best_cover, every_steam_cover, is_plain_dir, is_plain_file, steam_covers,
};
use crate::store_paths::{
    self, UninstallEntry, exe_from_icon, local_path, program_inside, read_limited_inside, resolve_local,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameSource { Steam, GogGalaxy, EpicGames, BattleNet, LocalCustom }
impl GameSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::GogGalaxy => "GOG",
            Self::EpicGames => "Epic",
            Self::BattleNet => "Battle.net",
            Self::LocalCustom => "Local",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredGame {
    pub id: String,
    pub title: String,
    pub source: GameSource,
    pub install_dir: PathBuf,
    pub exe_path: Option<PathBuf>,
    pub steam_app_id: Option<u32>,
    pub cover_path: Option<PathBuf>,
    #[serde(default)]
    pub cover_url: Option<String>,
}

/// Juego deduplicado por título normalizado conservando todas las tiendas/ediciones instaladas
/// y la mejor portada local disponible (sin redistribuir assets con copyright).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnifiedGameEntry {
    pub canonical_id: String,
    pub title: String,
    pub editions: Vec<DiscoveredGame>,
    pub preferred_cover: Option<PathBuf>,
}

pub fn normalize_title_key(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

pub fn unify_discovered_games(games: Vec<DiscoveredGame>) -> Vec<UnifiedGameEntry> {
    let mut grouped: BTreeMap<String, Vec<DiscoveredGame>> = BTreeMap::new();
    for g in games {
        let mut key = normalize_title_key(&g.title);
        if key.is_empty() {
            // Sin letras ni números: el id de la tienda; ':' no aparece en claves normalizadas.
            key = format!("id:{}", g.id);
        }
        grouped.entry(key).or_default().push(g);
    }
    let mut out = Vec::with_capacity(grouped.len());
    for (canonical_id, editions) in grouped {
        let title = editions[0].title.clone();
        let preferred_cover = editions
            .iter()
            .find_map(|e| e.cover_path.clone());
        out.push(UnifiedGameEntry {
            canonical_id,
            title,
            editions,
            preferred_cover,
        });
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

pub fn scan_all_sources(custom: &[PathBuf]) -> Vec<DiscoveredGame> {
    let mut out = Vec::new();
    out.extend(scan_steam_games());
    out.extend(scan_gog_games());
    out.extend(scan_epic_games());
    out.extend(scan_battlenet_games());
    for f in custom {
        out.extend(scan_custom_folder(f));
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    out
}

/// Parsea `libraryfolders.vdf` de Steam para descubrir bibliotecas en otros discos (D:\, E:\, etc.).
pub fn parse_steam_library_folders_vdf(raw: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        let mut idx = 1;
        while idx + 2 < parts.len() {
            if parts[idx].eq_ignore_ascii_case("path") {
                let unescaped = parts[idx + 2].replace("\\\\", "\\");
                let pb = PathBuf::from(unescaped);
                if !pb.as_os_str().is_empty() && !paths.contains(&pb) {
                    paths.push(pb);
                }
                idx += 4;
            } else {
                idx += 2;
            }
        }
    }
    paths
}

/// La mejor portada que Steam ya guardó para un juego.
fn find_steam_cover(librarycache_dir: &Path, app_id: u32) -> Option<PathBuf> {
    best_cover(steam_covers(librarycache_dir, app_id))
}

fn find_local_cover_in_dir(dir: &Path) -> Option<PathBuf> {
    local_covers_in_dir(dir).next()
}

fn local_covers_in_dir(dir: &Path) -> impl Iterator<Item = PathBuf> {
    const NAMES: &[&str] = &["cover.png", "cover.jpg", "folder.jpg", "poster.png", "poster.jpg", "boxart.jpg"];
    NAMES.iter().map(|n| dir.join(n)).filter(|p| is_plain_file(p))
}

/// Las demás portadas que hay en el equipo para un juego, de más a menos preferida. Se piden solo
/// cuando la elegida al escanear resultó dañada.
pub fn other_local_covers(game: &DiscoveredGame) -> Vec<PathBuf> {
    let mut covers = Vec::new();
    if let (Some(app_id), Some(chosen)) = (game.steam_app_id, &game.cover_path) {
        let cache = chosen.ancestors().find(|dir| dir.ends_with("appcache/librarycache"));
        // Se resuelve la carpeta de Steam y no la caché, para que se siga viendo si `appcache` o
        // `librarycache` son enlaces.
        let steam = cache.and_then(|cache| resolve_local(cache.parent()?.parent()?));
        if let Some(steam) = steam {
            covers.extend(every_steam_cover(&steam.join("appcache").join("librarycache"), app_id));
        }
    }
    // Sin carpeta conocida se miraría la del propio programa, y un enlace puede llevar a la red.
    if let Some(dir) = resolve_local(&game.install_dir) {
        covers.extend(local_covers_in_dir(&dir));
    }
    // La elegida pudo anotarse con una ruta que pasa por un enlace.
    let chosen = [game.cover_path.clone(), game.cover_path.as_deref().and_then(resolve_local)];
    covers.retain(|cover| !chosen.iter().flatten().any(|chosen| chosen == cover));
    covers
}

pub fn scan_steam_games() -> Vec<DiscoveredGame> {
    scan_steam_roots(store_paths::steam_roots())
}

fn scan_steam_roots(roots: Vec<PathBuf>) -> Vec<DiscoveredGame> {
    let mut games = Vec::new();
    let mut seen_ids = Vec::new();
    for root in roots {
        let lc = root.join("appcache").join("librarycache");
        let mut libraries = vec![root.clone()];
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(raw) = fs::read_to_string(&vdf) {
            for extra in parse_steam_library_folders_vdf(&raw) {
                if !libraries.contains(&extra) {
                    libraries.push(extra);
                }
            }
        }
        for lib in libraries {
            let sa = lib.join("steamapps");
            let Ok(entries) = fs::read_dir(&sa) else { continue; };
            for e in entries.flatten() {
                let p = e.path();
                if let Some(n) = p.file_name().and_then(|s| s.to_str()) {
                    if n.starts_with("appmanifest_") && n.ends_with(".acf") {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            if let Some((id, title, dir)) = parse_acf(&raw) {
                                if id == 228980 || seen_ids.contains(&id) {
                                    continue;
                                }
                                seen_ids.push(id);
                                let gdir = sa.join("common").join(dir);
                                let cover = find_steam_cover(&lc, id).or_else(|| find_local_cover_in_dir(&gdir));
                                games.push(DiscoveredGame {
                                    id: format!("steam-{id}"),
                                    title,
                                    source: GameSource::Steam,
                                    exe_path: guess_exe(&gdir),
                                    install_dir: gdir,
                                    steam_app_id: Some(id),
                                    cover_path: cover,
                                    cover_url: None,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    games
}

fn parse_acf(t: &str) -> Option<(u32, String, String)> {
    let (mut id, mut name, mut dir) = (None, None, None);
    for l in t.lines() {
        let p: Vec<&str> = l.split('"').collect();
        if p.len() >= 4 {
            match p[1].to_lowercase().as_str() {
                "appid" => id = p[3].parse().ok(),
                "name" => name = Some(p[3].into()),
                "installdir" => dir = Some(p[3].into()),
                _ => {}
            }
        }
    }
    Some((id?, name?, dir?))
}

#[derive(Deserialize)]
struct GogInfo {
    #[serde(rename = "gameId")]
    id: Option<String>,
    name: Option<String>,
    #[serde(rename = "playTasks")]
    tasks: Option<Vec<GogTask>>,
    #[serde(rename = "coverUrl")]
    cover_url: Option<String>,
}
#[derive(Deserialize)]
struct GogTask {
    #[serde(rename = "isPrimary")]
    primary: Option<bool>,
    path: Option<String>,
}

pub fn scan_gog_games() -> Vec<DiscoveredGame> {
    let mut out = Vec::new();
    for root in [PathBuf::from(r"C:\Program Files (x86)\GOG Galaxy\Games"), PathBuf::from(r"C:\GOG Games"), PathBuf::from(r"D:\GOG Games")] {
        let Ok(entries) = fs::read_dir(&root) else { continue; };
        for e in entries.flatten() {
            let gd = e.path();
            if !gd.is_dir() { continue; }
            if let Ok(sub) = fs::read_dir(&gd) {
                for f in sub.flatten() {
                    let p = f.path();
                    if p.file_name().and_then(|s| s.to_str()).map(|n| n.starts_with("goggame-") && n.ends_with(".info")) == Some(true) {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            if let Ok(info) = serde_json::from_str::<GogInfo>(&raw) {
                                if let Some(title) = info.name {
                                    let rel = info.tasks.as_ref().and_then(|t| t.iter().find(|x| x.primary == Some(true)).or_else(|| t.first()).and_then(|x| x.path.clone()));
                                    let cover = find_local_cover_in_dir(&gd);
                                    out.push(DiscoveredGame {
                                        id: format!("gog-{}", info.id.unwrap_or_else(|| title.to_lowercase())),
                                        title,
                                        source: GameSource::GogGalaxy,
                                        exe_path: rel.map(|r| gd.join(r)),
                                        install_dir: gd.clone(),
                                        steam_app_id: None,
                                        cover_path: cover,
                                        cover_url: info.cover_url,
                                    });
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[derive(Deserialize)]
struct EpicItem {
    #[serde(rename = "DisplayName")]
    name: Option<String>,
    #[serde(rename = "InstallLocation")]
    loc: Option<String>,
    #[serde(rename = "LaunchExecutable")]
    exe: Option<String>,
    #[serde(rename = "AppName")]
    app: Option<String>,
    #[serde(rename = "CatalogNamespace")]
    namespace: Option<String>,
    #[serde(rename = "CatalogItemId")]
    item: Option<String>,
    #[serde(rename = "CoverUrl")]
    cover_url: Option<String>,
}

const MAX_EPIC_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;

/// Identificador que tenía un juego de Epic antes de usar su `AppName`.
pub fn legacy_epic_id(title: &str) -> String {
    format!("epic-{}", title.to_lowercase())
}

pub fn scan_epic_games() -> Vec<DiscoveredGame> {
    store_paths::epic_data_dirs().iter().flat_map(|dir| scan_epic_data(dir)).collect()
}

fn scan_epic_data(data_dir: &Path) -> Vec<DiscoveredGame> {
    let mut items = Vec::new();
    let manifests = data_dir.join("Manifests");
    // Un enlace llevaría a los manifiestos de otra parte.
    if !is_plain_dir(&manifests) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(&manifests) else { return Vec::new(); };
    for e in entries.flatten() {
        let file = Path::new("Manifests").join(e.file_name());
        if file.extension().and_then(|s| s.to_str()) == Some("item")
            && let Some(raw) = read_limited_inside(data_dir, &file, MAX_EPIC_MANIFEST_BYTES)
            && let Ok(item) = serde_json::from_slice::<EpicItem>(&raw)
        {
            items.push(item);
        }
    }
    if items.is_empty() {
        return Vec::new();
    }
    let catalog = EpicCatalog::load(data_dir);
    let mut out = Vec::new();
    for m in items {
        let (Some(title), Some(loc)) = (m.name, m.loc) else { continue; };
        let d = PathBuf::from(loc);
        let id = match m.app.as_deref().map(str::trim) {
            Some(app) if !app.is_empty() => format!("epic-{app}"),
            _ => legacy_epic_id(&title),
        };
        let cover_url = m
            .cover_url
            .filter(|url| is_store_cover_url(GameSource::EpicGames, url))
            .or_else(|| catalog.cover_url(m.namespace.as_deref(), m.item.as_deref()?));
        // Una carpeta de red, o un enlace que lleva a ella, no se mira: el juego sale igual y lo abre
        // Epic. El programa que nombra el manifiesto tiene que estar dentro de la carpeta del juego.
        let real = resolve_local(&d);
        let exe_path = real.as_deref().and_then(|dir| match m.exe {
            Some(exe) => program_inside(dir, &dir.join(exe)),
            None => guess_local_exe(dir),
        });
        out.push(DiscoveredGame {
            id,
            title,
            source: GameSource::EpicGames,
            exe_path,
            cover_path: real.as_deref().and_then(find_local_cover_in_dir),
            install_dir: d,
            steam_app_id: None,
            cover_url,
        });
    }
    out
}

pub fn scan_battlenet_games() -> Vec<DiscoveredGame> {
    battlenet_games(store_paths::uninstall_entries())
}

/// Producto que gestiona Battle.net: su desinstalador lo nombra con `--uid=`.
fn battlenet_uid(command: &str) -> Option<&str> {
    let uid = command.split_once("--uid=")?.1.trim_start_matches('"');
    let end = uid.find(|c: char| c == '"' || c.is_whitespace()).unwrap_or(uid.len());
    let uid = &uid[..end];
    let safe = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.');
    (!uid.is_empty() && uid.bytes().all(safe)).then_some(uid)
}

/// Solo juegos de Blizzard con su carpeta en el equipo. El programa tiene que estar dentro de ella:
/// si el registro señala otro y en la carpeta no hay ninguno, el juego sale sin programa y se le
/// pide al usuario.
fn battlenet_games(entries: Vec<UninstallEntry>) -> Vec<DiscoveredGame> {
    let mut out: Vec<DiscoveredGame> = Vec::new();
    for entry in entries {
        if !entry.publisher.to_lowercase().starts_with("blizzard") {
            continue;
        }
        let Some(uid) = battlenet_uid(&entry.command) else { continue; };
        // El propio lanzador y su agente.
        if ["battle.net", "agent"].iter().any(|own| uid.eq_ignore_ascii_case(own)) {
            continue;
        }
        let Some(dir) = local_path(&entry.location) else { continue; };
        // Se lee por la ruta ya comprobada, no por la original.
        let Some(real) = resolve_local(&dir).filter(|real| real.is_dir()) else { continue; };
        if entry.name.trim().is_empty() {
            continue;
        }
        let registered = exe_from_icon(&entry.icon);
        let exe = registered
            .clone()
            .into_iter()
            .chain(guess_local_exe(&real))
            .find_map(|exe| program_inside(&real, &exe));
        if exe.is_none() && registered.is_none() {
            continue;
        }
        let id = format!("battlenet-{uid}");
        if out.iter().any(|game| game.id == id) {
            continue;
        }
        out.push(DiscoveredGame {
            id,
            title: entry.name.trim().to_owned(),
            source: GameSource::BattleNet,
            cover_path: find_local_cover_in_dir(&real),
            install_dir: dir,
            exe_path: exe,
            steam_app_id: None,
            cover_url: None,
        });
    }
    out
}

pub fn scan_custom_folder(folder: &Path) -> Vec<DiscoveredGame> {
    scan_entries(fs::read_dir(folder).into_iter().flatten(), false).unwrap_or_default()
}

/// Como [`scan_custom_folder`], pero falla si la carpeta no se puede leer: no es lo mismo que no tener
/// juegos.
pub fn try_scan_custom_folder(folder: &Path) -> std::io::Result<Vec<DiscoveredGame>> {
    scan_entries(fs::read_dir(folder)?, true)
}

fn scan_entries(
    entries: impl IntoIterator<Item = std::io::Result<fs::DirEntry>>,
    strict: bool,
) -> std::io::Result<Vec<DiscoveredGame>> {
    let mut out = Vec::new();
    for entry in entries {
        let sub = match entry {
            Ok(entry) => entry.path(),
            Err(error) if strict => return Err(error),
            Err(_) => continue,
        };
        if sub.is_dir() {
            if let Some((inner, exe)) = find_local_game(&sub) {
                let folder = sub.file_name().and_then(|n| n.to_str()).unwrap_or("Local");
                let inside = [inner.file_name(), exe.file_stem()].into_iter().flatten().filter_map(|n| n.to_str());
                let cover = find_local_cover_in_dir(&sub).or_else(|| find_local_cover_in_dir(&inner));
                out.push(DiscoveredGame {
                    // El nombre entero: dos copias del mismo juego son dos ediciones.
                    id: format!("local-{}", folder.replace('_', " ").to_lowercase()),
                    title: local_title::best(folder, inside),
                    source: GameSource::LocalCustom,
                    install_dir: sub,
                    exe_path: Some(exe),
                    steam_app_id: None,
                    cover_path: cover,
                    cover_url: None,
                });
            }
        }
    }
    Ok(out)
}

/// La carpeta donde está el juego y su programa. Al descomprimir, el juego suele quedar en otra
/// carpeta más adentro: se baja mientras haya una sola posible.
fn find_local_game(folder: &Path) -> Option<(PathBuf, PathBuf)> {
    const MAX_DEPTH: usize = 2;
    let mut dir = folder.to_path_buf();
    for _ in 0..=MAX_DEPTH {
        if let Some(exe) = guess_exe(&dir) {
            return Some((dir, exe));
        }
        let mut inner = fs::read_dir(&dir).ok()?.flatten().filter(|entry| {
            // Un enlace no cuenta como carpeta.
            let name = entry.file_name().to_string_lossy().to_lowercase();
            entry.file_type().is_ok_and(|kind| kind.is_dir())
                && !name.starts_with(['_', '.'])
                && !["redist", "directx", "support"].iter().any(|extra| name.contains(extra))
        });
        let only = inner.next()?;
        if inner.next().is_some() {
            return None;
        }
        dir = only.path();
    }
    None
}

/// `setup.exe`, `Setup_Juego.exe`, `install.exe`: instalan un juego, no lo abren.
fn is_installer(file_name: &str) -> bool {
    let name = file_name.strip_suffix(".exe").unwrap_or(file_name);
    ["setup", "install", "installer"].contains(&name)
        || ["setup_", "setup-", "setup "].iter().any(|start| name.starts_with(start))
}

/// Auxiliares conocidos de informes de fallos; "crash" a secas puede ser parte del título.
fn is_crash_helper(file_name: &str) -> bool {
    const HELPERS: &[&str] = &[
        "crashreport", "crashhandler", "crashpad", "crashsender", "crashdump", "crashupload", "crashservice",
        "createdump",
    ];
    let compact: String = file_name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    HELPERS.iter().any(|h| compact.contains(h))
}

/// Un enlace se cambia por el programa al que lleva, si está en la misma carpeta: al lanzar no se
/// siguen enlaces.
fn guess_exe(dir: &Path) -> Option<PathBuf> {
    largest_exe(dir, |exe| {
        let link = fs::symlink_metadata(&exe).ok()?.is_symlink();
        if link { program_inside(dir, &exe) } else { Some(exe) }
    })
}

/// Como `guess_exe`, sin mirar los programas que son enlaces hacia la red.
fn guess_local_exe(dir: &Path) -> Option<PathBuf> {
    largest_exe(dir, |exe| program_inside(dir, &exe))
}

/// `locate` da la ruta por la que se puede mirar un programa, o `None` para saltarlo.
fn largest_exe(dir: &Path, locate: impl Fn(PathBuf) -> Option<PathBuf>) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("exe")) != Some(true) {
            continue;
        }
        let l = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        if ["unins", "redist", "dxsetup", "anticheat"].iter().any(|b| l.contains(b))
            || is_crash_helper(&l)
            || is_installer(&l)
        {
            continue;
        }
        let Some(p) = locate(p) else { continue; };
        let Ok(meta) = fs::metadata(&p) else { continue; };
        if !meta.is_file() {
            continue;
        }
        let sz = meta.len();
        if best.as_ref().map(|(s, _)| sz > *s).unwrap_or(true) {
            best = Some((sz, p));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parses_multi_drive_steam_library_folders_vdf() {
        let sample = r#"
        "libraryfolders"
        {
            "0" { "path" "C:\\Program Files (x86)\\Steam" }
            "1" { "path" "D:\\SteamLibrary" }
        }
        "#;
        let libs = parse_steam_library_folders_vdf(sample);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));
    }

    #[test]
    fn deduplicates_multi_store_titles_and_prefers_available_local_cover() {
        let g1 = DiscoveredGame {
            id: "epic-overcooked2".into(),
            title: "Overcooked! 2".into(),
            source: GameSource::EpicGames,
            install_dir: PathBuf::from(r"C:\Games\OC2"),
            exe_path: None,
            steam_app_id: None,
            cover_path: None,
            cover_url: None,
        };
        let g2 = DiscoveredGame {
            id: "steam-728880".into(),
            title: "Overcooked 2".into(),
            source: GameSource::Steam,
            install_dir: PathBuf::from(r"D:\Steam\OC2"),
            exe_path: None,
            steam_app_id: Some(728880),
            cover_path: Some(PathBuf::from(r"C:\Steam\728880_library_600x900.jpg")),
            cover_url: None,
        };
        let unified = unify_discovered_games(vec![g1, g2]);
        assert_eq!(unified.len(), 1);
        assert_eq!(unified[0].editions.len(), 2);
        assert!(unified[0].preferred_cover.is_some());
    }

    fn local_game(id: &str, title: &str) -> DiscoveredGame {
        DiscoveredGame {
            id: id.into(),
            title: title.into(),
            source: GameSource::LocalCustom,
            install_dir: PathBuf::new(),
            exe_path: None,
            steam_app_id: None,
            cover_path: None,
            cover_url: None,
        }
    }

    /// En Windows usa una unión, que no pide permisos.
    fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([link, target])
                .output()
                .unwrap()
                .status
                .success()
        );
    }

    /// Otro nombre de `real` que cuenta como red por cómo está escrito, pero abre esa carpeta: si se
    /// siguiera un enlace hacia él, aparecería lo que hay dentro.
    #[cfg(windows)]
    fn network_name(real: &Path) -> PathBuf {
        let name = PathBuf::from(format!(r"\\?\GLOBALROOT\GLOBAL??\{}", real.display()));
        assert!(store_paths::is_network_path(&name) && name.exists());
        name
    }

    #[test]
    fn keeps_games_with_non_ascii_or_symbol_only_titles_apart() {
        let titles = ["上海", "上海2", "北京2", "!!!", "???"];
        let games = titles.iter().enumerate().map(|(i, t)| local_game(&format!("local-{i}"), t)).collect();
        let unified = unify_discovered_games(games);
        assert_eq!(unified.len(), titles.len());
        assert!(unified.iter().all(|u| u.editions.len() == 1 && !u.canonical_id.is_empty()));

        let merged = unify_discovered_games(vec![local_game("a", "上海 2"), local_game("b", "上海:2")]);
        assert_eq!(merged.len(), 1);
    }

    #[test]
    fn a_bad_entry_only_stops_a_strict_scan() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["Uno", "Dos"] {
            let game = dir.path().join(name);
            fs::create_dir(&game).unwrap();
            fs::write(game.join("juego.exe"), "x").unwrap();
        }
        let entries = || {
            let mut games = fs::read_dir(dir.path()).unwrap();
            [games.next().unwrap(), Err(std::io::Error::other("falló")), games.next().unwrap()]
        };
        assert_eq!(scan_entries(entries(), false).unwrap().len(), 2);
        assert!(scan_entries(entries(), true).is_err());
    }

    #[test]
    fn custom_folder_ignores_crash_helpers_and_directories_but_keeps_crash_titles() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let root = std::env::temp_dir().join(format!("tessel-guess-exe-{}-{n}", std::process::id()));
        let game = root.join("Crash_Bandicoot");
        let helpers = root.join("Helpers");
        let directory = root.join("Directory");
        for dir in [&game, &helpers, &directory.join("cache.exe")] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(game.join("CrashBandicoot.exe"), b"exe").unwrap();
        for name in ["CrashReportClient.exe", "UnityCrashHandler64.exe", "crashpad_handler.exe", "crash_reporter.exe"] {
            fs::write(helpers.join(name), b"a larger helper").unwrap();
            fs::write(game.join(name), b"a larger helper").unwrap();
        }
        let found = scan_custom_folder(&root);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].exe_path, Some(game.join("CrashBandicoot.exe")));
    }

    #[test]
    fn a_game_one_folder_deeper_is_found_with_its_clean_name() {
        let root = tempfile::tempdir().unwrap();
        let put = |path: &str| {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, b"exe").unwrap();
        };
        put("Data.Hall.Tycoon-Portal.com (1)/DataHall Tycoon/Hall.exe");
        put("Data.Hall.Tycoon-Portal.com (1)/_CommonRedist/dotnet_setup.exe");
        put("OceanBase2.OnlineFix.Site.com/OceanBase2.exe");
        put("OceanBase2.v0.2.Site.com/OceanBase2.exe");
        put("Star.Garden.2.v1.0-GROUP/Star.Garden.2.v1.0-GROUP/createdump.exe");
        put("Star.Garden.2.v1.0-GROUP/Star.Garden.2.v1.0-GROUP/StarGarden2.exe");
        put("Instalador/setup.exe");
        put("Instalador/Setup_Juego.exe");
        put("Varios/Uno/uno.exe");
        put("Varios/Dos/dos.exe");
        let mut found = scan_custom_folder(root.path());
        found.sort_by(|a, b| a.id.cmp(&b.id));
        let titles: Vec<_> = found.iter().map(|game| game.title.as_str()).collect();
        assert_eq!(titles, ["DataHall Tycoon", "OceanBase 2", "OceanBase 2", "Star Garden 2"]);
        for game in &found {
            assert!(game.exe_path.as_ref().unwrap().starts_with(&game.install_dir));
        }
        assert!(found[3].exe_path.as_ref().unwrap().ends_with("StarGarden2.exe"));
        // Las dos copias del mismo juego son una sola carta.
        let unified = unify_discovered_games(found);
        assert_eq!(unified.iter().map(|entry| entry.editions.len()).collect::<Vec<_>>(), [1, 2, 1]);
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        assert!(try_scan_custom_folder(dir.path()).unwrap().is_empty());
        assert!(try_scan_custom_folder(&dir.path().join("no-existe")).is_err());
        assert!(scan_custom_folder(&dir.path().join("no-existe")).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_program_is_found_where_it_really_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (game, away) = (root.join("Juego"), root.join("Fuera"));
        fs::create_dir_all(game.join("bin")).unwrap();
        fs::create_dir_all(&away).unwrap();
        let real = game.join("bin").join("juego.exe");
        fs::write(&real, b"exe").unwrap();
        fs::write(away.join("otro.bin"), b"exe").unwrap();
        std::os::unix::fs::symlink(&real, game.join("juego.exe")).unwrap();
        assert_eq!(guess_exe(&game), Some(real));
        std::os::unix::fs::symlink(away.join("otro.bin"), away.join("a.exe")).unwrap();
        fs::remove_file(game.join("juego.exe")).unwrap();
        std::os::unix::fs::symlink(away.join("otro.bin"), game.join("juego.exe")).unwrap();
        assert_eq!(guess_exe(&game), None);
    }

    #[test]
    fn finds_steam_cover_in_nested_folder_layout() {
        let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let root = std::env::temp_dir().join(format!("tessel-steam-cov-{n}"));
        let nested = root.join("728880");
        fs::create_dir_all(&nested).unwrap();
        let target = nested.join("library_600x900.jpg");
        fs::write(&target, b"jpg").unwrap();
        assert_eq!(find_steam_cover(&root, 728880), Some(target));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn steam_games_use_the_cover_inside_the_hash_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Steam");
        let other = dir.path().join("Juegos");
        for (library, id, title) in
            [(&root, 3640620, "Uno"), (&other, 50, "Dos"), (&other, 228980, "Redistribuibles")]
        {
            let apps = library.join("steamapps");
            fs::create_dir_all(&apps).unwrap();
            let acf = format!("\"appid\" \"{id}\"\n\"name\" \"{title}\"\n\"installdir\" \"{title}\"\n");
            fs::write(apps.join(format!("appmanifest_{id}.acf")), acf).unwrap();
        }
        fs::write(other.join("steamapps").join("appmanifest_9.acf"), b"\xff\xfe roto").unwrap();
        let listed = other.to_string_lossy().replace('\\', "\\\\");
        let folders = root.join("steamapps").join("libraryfolders.vdf");
        fs::write(folders, format!("\"path\" \"{listed}\"")).unwrap();
        let cover = root.join("appcache/librarycache/3640620/7adbec/library_capsule.jpg");
        fs::create_dir_all(cover.parent().unwrap()).unwrap();
        image::RgbImage::from_pixel(4, 6, image::Rgb([9, 90, 200])).save(&cover).unwrap();

        let games = scan_steam_roots(vec![root, dir.path().join("no-existe")]);
        let ids: Vec<_> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["steam-3640620", "steam-50"]);
        assert_eq!(games[0].cover_path.as_ref(), Some(&cover));
        assert_eq!(games[1].cover_path, None);
    }

    #[test]
    fn epic_games_use_the_app_name_and_the_local_catalog() {
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let manifests = dir.path().join("Manifests");
        fs::create_dir(&manifests).unwrap();
        for (name, raw) in [
            (
                "a.item",
                r#"{"DisplayName":"Juego","InstallLocation":"C:/J","AppName":"Quail",
                    "CatalogNamespace":"n","CatalogItemId":"i"}"#,
            ),
            // Sin nombre interno conserva el identificador de siempre.
            ("b.item", r#"{"DisplayName":"Otro Juego","InstallLocation":"C:/O","AppName":" "}"#),
            ("c.item", r#"{"DisplayName":"Sin carpeta"}"#),
            // Una portada de fuera de la tienda no tapa la del catálogo.
            (
                "f.item",
                r#"{"DisplayName":"Portada ajena","InstallLocation":"C:/P","AppName":"Wren",
                    "CatalogNamespace":"n","CatalogItemId":"i","CoverUrl":"https://example.com/x.jpg"}"#,
            ),
            ("d.item", "roto"),
            ("e.txt", r#"{"DisplayName":"No es un manifiesto","InstallLocation":"C:/N"}"#),
        ] {
            fs::write(manifests.join(name), raw).unwrap();
        }
        let scan = || {
            let mut games = scan_epic_data(dir.path());
            games.sort_by(|a, b| a.title.cmp(&b.title));
            games
        };
        let catalog = dir.path().join("Catalog").join("catcache.bin");
        fs::create_dir(catalog.parent().unwrap()).unwrap();
        fs::write(&catalog, "dañado").unwrap();
        let games = scan();
        let ids: Vec<_> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["epic-Quail", "epic-otro juego", "epic-Wren"]);
        assert!(games.iter().all(|g| g.cover_url.is_none()));

        let json = r#"[{"id":"i","namespace":"n","keyImages":[
            {"type":"DieselGameBoxTall","url":"https://cdn1.epicgames.com/alta.jpg"}]}]"#;
        let encoded = base64::engine::general_purpose::STANDARD.encode(json);
        fs::write(&catalog, encoded).unwrap();
        for game in [0, 2] {
            assert_eq!(scan()[game].cover_url.as_deref(), Some("https://cdn1.epicgames.com/alta.jpg"));
        }
    }

    #[cfg(windows)]
    #[test]
    fn epic_games_in_a_network_folder_are_listed_without_looking_at_it() {
        let dir = tempfile::tempdir().unwrap();
        // La carpeta existe: si se mirara, saldrían su portada y su programa.
        let game = dir.path().join("Juego");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("cover.jpg"), b"x").unwrap();
        fs::write(game.join("juego.exe"), b"x").unwrap();
        let plain = game.to_str().unwrap();
        let manifests = dir.path().join("Manifests");
        fs::create_dir(&manifests).unwrap();
        let scan = |location: &str, exe: Option<&str>| {
            let raw = serde_json::json!({
                "DisplayName": "Juego", "InstallLocation": location, "AppName": "Quail",
                "LaunchExecutable": exe,
            });
            fs::write(manifests.join("a.item"), raw.to_string()).unwrap();
            scan_epic_data(dir.path()).remove(0)
        };
        let local = scan(plain, None);
        assert!(local.cover_path.is_some() && local.exe_path.is_some());
        for remote in [format!(r"\\.\{plain}"), format!(r"\??\{plain}")] {
            for exe in [None, Some("juego.exe")] {
                let found = scan(&remote, exe);
                assert_eq!((found.id.as_str(), found.exe_path, found.cover_path), ("epic-Quail", None, None));
                assert_eq!(found.install_dir, Path::new(&remote));
            }
        }
    }

    #[test]
    fn battlenet_lists_only_blizzard_games_that_are_really_installed() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let game = root.join("Juego");
        let empty = root.join("Vacia");
        fs::create_dir_all(game.join("_retail_")).unwrap();
        fs::create_dir_all(&empty).unwrap();
        let exe = game.join("_retail_").join("Juego.exe");
        fs::write(&exe, b"exe").unwrap();
        let entry = |name: &str, uid: &str, location: &Path| UninstallEntry {
            name: name.into(),
            publisher: "Blizzard Entertainment".into(),
            command: format!(r#""C:\Uninstaller.exe" --lang=esMX {uid} --displayname="{name}""#),
            icon: exe.to_string_lossy().into_owned(),
            location: location.to_string_lossy().into_owned(),
        };
        let good = entry("Juego", "--uid=juego", &game);
        let found = battlenet_games(vec![
            entry("Battle.net", "--uid=battle.net", &game),
            good.clone(),
            // La misma entrada en la otra vista del registro.
            good.clone(),
            entry("Beta", "--uid=juego_beta", &game),
            entry("Sin producto", "", &game),
            entry("Producto raro", "--uid=../x", &game),
            entry("Desinstalado", "--uid=viejo", &dir.path().join("no")),
            entry("Sin ubicación", "--uid=nada", Path::new("")),
            entry("", "--uid=anonimo", &game),
            UninstallEntry { icon: String::new(), ..entry("Sin programa", "--uid=vacio", &empty) },
            UninstallEntry { publisher: "Otra empresa".into(), ..entry("Ajeno", "--uid=x", &game) },
        ]);
        let ids: Vec<_> = found.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["battlenet-juego", "battlenet-juego_beta"]);
        assert_eq!(found[0].exe_path.as_ref(), Some(&exe));
        assert_eq!((found[0].source, &found[0].install_dir), (GameSource::BattleNet, &game));

        // Las rutas de red no se tocan. Estas llevan a la misma carpeta sin salir del equipo, así
        // que solo su forma puede descartarlas.
        #[cfg(windows)]
        {
            let plain = game.to_string_lossy();
            for raw in [
                format!(r"\\?\{plain}"),
                format!(r"\\.\{plain}"),
                format!("\"\\\\?\\{plain}\""),
                format!("//./{}", plain.replace('\\', "/")),
            ] {
                assert!(Path::new(raw.trim_matches('"')).is_dir(), "{raw}");
                assert!(battlenet_games(vec![entry("Red", "--uid=red", Path::new(&raw))]).is_empty(), "{raw}");
            }
            // Raras pero locales: con comillas y con barras normales.
            for raw in [format!(" \"{plain}\" "), plain.replace('\\', "/")] {
                let found = battlenet_games(vec![entry("Local", "--uid=local", Path::new(&raw))]);
                assert_eq!(found.len(), 1, "{raw}");
                assert_eq!(found[0].install_dir, game);
            }
        }
    }

    #[test]
    fn battlenet_never_uses_a_program_outside_the_installation() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (game, empty) = (root.join("Juego"), root.join("Vacia"));
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&empty).unwrap();
        let (own, stranger) = (game.join("Juego.exe"), dir.path().join("ajeno.exe"));
        fs::write(&own, b"exe").unwrap();
        fs::write(&stranger, b"exe").unwrap();
        let scan = |icon: &Path, location: &Path| {
            battlenet_games(vec![UninstallEntry {
                name: "Juego".into(),
                publisher: "Blizzard Entertainment".into(),
                command: "--uid=juego".into(),
                icon: icon.to_string_lossy().into_owned(),
                location: location.to_string_lossy().into_owned(),
            }])
        };
        // Con uno propio en la carpeta se usa ese.
        assert_eq!(scan(&stranger, &game)[0].exe_path.as_ref(), Some(&own));
        assert_eq!(scan(&game.join("../ajeno.exe"), &game)[0].exe_path.as_ref(), Some(&own));
        // Si no hay ninguno, el juego sale sin programa.
        let found = scan(&stranger, &empty);
        assert_eq!((found.len(), &found[0].exe_path), (1, &None));
        assert_eq!(found[0].install_dir, empty);
    }

    #[test]
    fn other_covers_are_the_ones_not_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let cache = root.join("appcache").join("librarycache");
        let install = root.join("Juego");
        for file in [
            cache.join("7_library_600x900.jpg"),
            cache.join("7_library_600x900_spanish.jpg"),
            cache.join("7_header.jpg"),
            install.join("cover.png"),
            install.join("poster.jpg"),
        ] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"x").unwrap();
        }
        let mut game = local_game("steam-7", "Juego");
        assert!(other_local_covers(&game).is_empty());
        game.install_dir = install.clone();
        game.steam_app_id = Some(7);
        game.cover_path = Some(cache.join("7_library_600x900.jpg"));
        assert_eq!(
            other_local_covers(&game),
            [
                cache.join("7_library_600x900_spanish.jpg"),
                cache.join("7_header.jpg"),
                install.join("cover.png"),
                install.join("poster.jpg"),
            ]
        );
        game.cover_path = Some(install.join("cover.png"));
        assert_eq!(other_local_covers(&game), [install.join("poster.jpg")]);
    }

    /// Un enlace de este equipo puede llevar a una carpeta de red: no se busca ahí.
    #[cfg(windows)]
    #[test]
    fn other_covers_do_not_follow_links_to_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("Real");
        let cache = Path::new("appcache").join("librarycache");
        for file in [real.join("cover.png"), real.join(&cache).join("7_header.jpg")] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"x").unwrap();
        }
        // Cuenta como red por cómo está escrita, pero abre la carpeta real: si se siguiera el
        // enlace, las portadas aparecerían.
        let remote = PathBuf::from(format!(r"\\?\GLOBALROOT\GLOBAL??\{}", real.display()));
        assert!(store_paths::is_network_path(&remote));
        let (link, second) = (dir.path().join("enlace"), dir.path().join("segundo"));
        // Crear estos enlaces puede pedir permisos.
        if std::os::windows::fs::symlink_dir(&remote, &link).is_err()
            || std::os::windows::fs::symlink_dir(&link, &second).is_err()
        {
            return;
        }
        assert!(link.join("cover.png").is_file());
        for install in [&link, &second] {
            let mut game = local_game("steam-7", "Juego");
            game.install_dir = install.clone();
            assert!(other_local_covers(&game).is_empty(), "{install:?}");
            game.install_dir = PathBuf::new();
            game.steam_app_id = Some(7);
            game.cover_path = Some(install.join(&cache).join("7_library_600x900.jpg"));
            assert!(other_local_covers(&game).is_empty(), "{install:?}");
        }
    }

    #[test]
    fn other_covers_follow_links_that_stay_in_this_computer() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (real, link) = (root.join("Real"), root.join("enlace"));
        fs::create_dir(&real).unwrap();
        fs::write(real.join("cover.png"), b"x").unwrap();
        link_dir(&real, &link);
        let mut game = local_game("local-juego", "Juego");
        game.install_dir = link.clone();
        // Con su ruta verdadera: al leerla no se vuelve a pasar por el enlace.
        assert_eq!(other_local_covers(&game), [real.join("cover.png")]);
        // El destino ya no existe.
        fs::remove_dir_all(&real).unwrap();
        assert!(other_local_covers(&game).is_empty());
    }

    /// La caché de Steam puede verse por un enlace, pero ni ella ni `appcache` pueden serlo.
    #[test]
    fn other_covers_keep_rejecting_a_linked_steam_cache() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let steam = root.join("Steam");
        let cache = steam.join("appcache").join("librarycache");
        fs::create_dir_all(&cache).unwrap();
        for name in ["7_library_600x900.jpg", "7_header.jpg"] {
            fs::write(cache.join(name), b"x").unwrap();
        }
        let others = |steam: &Path| {
            let mut game = local_game("steam-7", "Juego");
            game.steam_app_id = Some(7);
            game.cover_path = Some(steam.join("appcache").join("librarycache").join("7_library_600x900.jpg"));
            assert!(game.cover_path.as_ref().unwrap().is_file());
            other_local_covers(&game)
        };
        assert_eq!(others(&steam), [cache.join("7_header.jpg")]);
        // La elegida no se repite aunque se anotara por el enlace.
        let linked = root.join("enlace");
        link_dir(&steam, &linked);
        assert_eq!(others(&linked), [cache.join("7_header.jpg")]);

        let (inner, outer) = (root.join("Steam 2"), root.join("Steam 3"));
        fs::create_dir_all(inner.join("appcache")).unwrap();
        fs::create_dir_all(&outer).unwrap();
        link_dir(&cache, &inner.join("appcache").join("librarycache"));
        link_dir(&steam.join("appcache"), &outer.join("appcache"));
        for steam in [inner, outer] {
            assert!(others(&steam).is_empty(), "{steam:?}");
        }
    }

    /// Escribe el manifiesto de un juego de Epic y lo escanea.
    fn scan_one_epic_game(data: &Path, location: &Path, exe: Option<&str>) -> DiscoveredGame {
        let raw = serde_json::json!({
            "DisplayName": "Juego", "InstallLocation": location, "AppName": "Quail",
            "LaunchExecutable": exe,
        });
        fs::create_dir_all(data.join("Manifests")).unwrap();
        fs::write(data.join("Manifests").join("a.item"), raw.to_string()).unwrap();
        let mut found = scan_epic_data(data);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id.as_str(), found[0].install_dir.as_path()), ("epic-Quail", location));
        found.remove(0)
    }

    #[test]
    fn epic_games_are_read_through_their_real_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (real, link, data) = (root.join("Juego"), root.join("enlace"), root.join("Data"));
        fs::create_dir_all(real.join("bin")).unwrap();
        for file in ["cover.png", "juego.exe", "bin/otro.exe"] {
            fs::write(real.join(file), b"x").unwrap();
        }
        link_dir(&real, &link);
        for location in [&real, &link] {
            for (exe, expected) in [
                (None, Some(real.join("juego.exe"))),
                (Some("bin/otro.exe"), Some(real.join("bin").join("otro.exe"))),
                // Si falta el que dice el manifiesto no se adivina otro: lo abre Epic.
                (Some("no.exe"), None),
            ] {
                let found = scan_one_epic_game(&data, location, exe);
                assert_eq!(found.exe_path, expected, "{location:?} {exe:?}");
                assert_eq!(found.cover_path, Some(real.join("cover.png")), "{location:?}");
            }
        }
        // El destino ya no existe: el juego sale igual.
        fs::remove_dir_all(&real).unwrap();
        for exe in [None, Some("juego.exe")] {
            let found = scan_one_epic_game(&data, &link, exe);
            assert_eq!((found.exe_path, found.cover_path), (None, None), "{exe:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn epic_games_do_not_follow_links_to_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (real, data) = (root.join("Real"), root.join("Data"));
        fs::create_dir(&real).unwrap();
        for file in ["cover.png", "juego.exe"] {
            fs::write(real.join(file), b"x").unwrap();
        }
        let (link, second) = (root.join("enlace"), root.join("segundo"));
        link_dir(&network_name(&real), &link);
        link_dir(&link, &second);
        for location in [&link, &second] {
            // Si se siguiera el enlace, saldrían su portada y su programa.
            assert!(location.join("cover.png").is_file() && location.join("juego.exe").is_file());
            for exe in [None, Some("juego.exe")] {
                let found = scan_one_epic_game(&data, location, exe);
                assert_eq!((found.exe_path, found.cover_path), (None, None), "{location:?} {exe:?}");
            }
        }

        // La carpeta es de este equipo, pero su programa lleva a la red.
        let local = root.join("Juego");
        fs::create_dir(&local).unwrap();
        link_dir(&network_name(&real), &local.join("bin"));
        assert!(local.join("bin").join("juego.exe").is_file());
        let direct = network_name(&real).join("juego.exe");
        for exe in ["bin/juego.exe", "../enlace/juego.exe", direct.to_str().unwrap()] {
            assert_eq!(scan_one_epic_game(&data, &local, Some(exe)).exe_path, None, "{exe}");
        }
        // Enlazar un archivo puede pedir permisos.
        if std::os::windows::fs::symlink_file(&direct, local.join("grande.exe")).is_ok() {
            assert!(local.join("grande.exe").is_file());
            assert_eq!(scan_one_epic_game(&data, &local, None).exe_path, None);
        }
        // El propio sigue saliendo.
        fs::write(local.join("propio.exe"), b"").unwrap();
        assert_eq!(scan_one_epic_game(&data, &local, None).exe_path, Some(local.join("propio.exe")));
    }

    #[test]
    fn epic_programs_stay_inside_the_game_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (game, other, data) = (root.join("Juego"), root.join("Otro"), root.join("Data"));
        for folder in [&game, &other, &game.join("bin")] {
            fs::create_dir(folder).unwrap();
        }
        let (own, stranger) = (game.join("bin").join("juego.exe"), other.join("ajeno.exe"));
        fs::write(&own, b"x").unwrap();
        fs::write(&stranger, b"x").unwrap();
        for exe in [stranger.to_str().unwrap(), "../Otro/ajeno.exe", "bin", ".", "no.exe"] {
            assert_eq!(scan_one_epic_game(&data, &game, Some(exe)).exe_path, None, "{exe}");
        }
        assert_eq!(scan_one_epic_game(&data, &game, Some("bin/juego.exe")).exe_path, Some(own));
    }

    #[test]
    fn battlenet_games_are_read_through_their_real_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve_local(dir.path()).unwrap();
        let (real, link) = (root.join("Juego"), root.join("enlace"));
        fs::create_dir(&real).unwrap();
        for file in ["cover.png", "juego.exe"] {
            fs::write(real.join(file), b"x").unwrap();
        }
        link_dir(&real, &link);
        let scan = |icon: &Path, location: &Path| {
            battlenet_games(vec![UninstallEntry {
                name: "Juego".into(),
                publisher: "Blizzard Entertainment".into(),
                command: "--uid=juego".into(),
                icon: icon.to_string_lossy().into_owned(),
                location: location.to_string_lossy().into_owned(),
            }])
        };
        for icon in [link.join("juego.exe"), PathBuf::new()] {
            let found = scan(&icon, &link);
            assert_eq!(found.len(), 1, "{icon:?}");
            assert_eq!(found[0].install_dir, link);
            assert_eq!(found[0].exe_path, Some(real.join("juego.exe")), "{icon:?}");
            assert_eq!(found[0].cover_path, Some(real.join("cover.png")), "{icon:?}");
        }
        #[cfg(windows)]
        {
            let remote = root.join("red");
            link_dir(&network_name(&real), &remote);
            assert!(remote.join("juego.exe").is_file());
            assert!(scan(&real.join("juego.exe"), &remote).is_empty());
        }
    }
}
