#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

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

fn find_steam_cover(librarycache_dir: &Path, app_id: u32) -> Option<PathBuf> {
    let candidates = [
        format!("{app_id}_library_600x900_2x.jpg"),
        format!("{app_id}_library_600x900.jpg"),
        format!("{app_id}_header.jpg"),
        format!("{app_id}_library_hero.jpg"),
    ];
    candidates
        .iter()
        .map(|c| librarycache_dir.join(c))
        .find(|cp| cp.is_file())
        .or_else(|| {
            // Estructura nueva de Steam: appcache/librarycache/<appid>/library_600x900.jpg
            let sub = librarycache_dir.join(app_id.to_string());
            ["library_600x900_2x.jpg", "library_600x900.jpg", "header.jpg"]
                .iter()
                .map(|c| sub.join(c))
                .find(|cp| cp.is_file())
        })
}

fn find_local_cover_in_dir(dir: &Path) -> Option<PathBuf> {
    const NAMES: &[&str] = &["cover.png", "cover.jpg", "folder.jpg", "poster.png", "poster.jpg", "boxart.jpg"];
    NAMES.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

pub fn scan_steam_games() -> Vec<DiscoveredGame> {
    let mut games = Vec::new();
    let mut seen_ids = Vec::new();
    for root in [PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"C:\Program Files\Steam")] {
        if !root.is_dir() {
            continue;
        }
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
    #[serde(rename = "CoverUrl")]
    cover_url: Option<String>,
}

pub fn scan_epic_games() -> Vec<DiscoveredGame> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests") else { return out; };
    for e in entries.flatten() {
        if e.path().extension().and_then(|s| s.to_str()) == Some("item") {
            if let Ok(raw) = fs::read_to_string(e.path()) {
                if let Ok(m) = serde_json::from_str::<EpicItem>(&raw) {
                    if let (Some(title), Some(loc)) = (m.name, m.loc) {
                        let d = PathBuf::from(loc);
                        let cover = find_local_cover_in_dir(&d);
                        out.push(DiscoveredGame {
                            id: format!("epic-{}", title.to_lowercase()),
                            title,
                            source: GameSource::EpicGames,
                            exe_path: m.exe.map(|r| d.join(r)).or_else(|| guess_exe(&d)),
                            install_dir: d,
                            steam_app_id: None,
                            cover_path: cover,
                            cover_url: m.cover_url,
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn scan_custom_folder(folder: &Path) -> Vec<DiscoveredGame> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(folder) else { return out; };
    for e in entries.flatten() {
        let sub = e.path();
        if sub.is_dir() {
            if let Some(exe) = guess_exe(&sub) {
                let title = sub.file_name().and_then(|n| n.to_str()).unwrap_or("Local").replace('_', " ");
                let cover = find_local_cover_in_dir(&sub);
                out.push(DiscoveredGame {
                    id: format!("local-{}", title.to_lowercase()),
                    title,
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
    out
}

/// Auxiliares conocidos de informes de fallos; "crash" a secas puede ser parte del título.
fn is_crash_helper(file_name: &str) -> bool {
    const HELPERS: &[&str] = &[
        "crashreport", "crashhandler", "crashpad", "crashsender", "crashdump", "crashupload", "crashservice",
    ];
    let compact: String = file_name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    HELPERS.iter().any(|h| compact.contains(h))
}

fn guess_exe(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("exe")) != Some(true) {
            continue;
        }
        let l = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        if ["unins", "redist", "dxsetup", "anticheat"].iter().any(|b| l.contains(b)) || is_crash_helper(&l) {
            continue;
        }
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
}
