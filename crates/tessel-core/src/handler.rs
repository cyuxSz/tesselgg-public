#![forbid(unsafe_code)]
use crate::anticheat_guard::inspect_game_dir_for_anticheat;
use crate::security::{is_safe_executable_name, is_safe_handler_id, is_safe_relative_subpath, resolve_confined_path, sanitize_launch_args, ToolsChecksums};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SessionMode { SinglePcSplitStream, SinglePcPerPlayerScreen, SeparatePcsVirtualLan, SpanAndSplitLocal, ExperimentalInputSync, SteamRemotePlayTogether }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpanOrientation { VerticalSplit, HorizontalSplit }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameHandler {
    pub meta: HandlerMeta, pub capabilities: HandlerCapabilities, pub launch: LaunchConfig,
    pub network: NetworkConfig, pub input: InputConfig,
    #[serde(default)] pub local_split_bridge: LocalSplitBridgeConfig,
}
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct HandlerMeta { pub id: String, pub name: String, pub version: String, pub max_players: u8 }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct HandlerCapabilities {
    #[serde(default = "d_true")] pub supports_single_pc_split: bool,
    #[serde(default)] pub supports_single_pc_multi_screen: bool,
    #[serde(default)] pub supports_separate_pcs: bool,
    #[serde(default = "d_true")] pub supports_span_split: bool,
    #[serde(default = "d_true")] pub supports_input_sync: bool,
    #[serde(default)] pub mod_hint: String,
}
fn d_true() -> bool { true }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct LaunchConfig { pub executable_name: String, #[serde(default)] pub args: Vec<String>, #[serde(default)] pub kill_mutexes: Vec<String>, #[serde(default)] pub isolate_saves: bool }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct NetworkConfig { #[serde(default)] pub use_goldberg_lan: bool, #[serde(default)] pub steam_app_id: u32, #[serde(default)] pub steam_api_rel_path: String }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct InputConfig { #[serde(default)] pub use_protoinput: bool, #[serde(default)] pub fake_focus: bool, #[serde(default)] pub xinput_hook: bool }
#[derive(Debug, Clone, Serialize, Deserialize)] pub struct LocalSplitBridgeConfig { #[serde(default = "d_span")] pub span_orientation: String, #[serde(default = "d_hz")] pub sync_hz: u32, #[serde(default = "d_port")] pub udp_port: u16 }
fn d_span() -> String { "vertical".into() } fn d_hz() -> u32 { 60 } fn d_port() -> u16 { 47555 }
impl Default for LocalSplitBridgeConfig { fn default() -> Self { Self { span_orientation: d_span(), sync_hz: d_hz(), udp_port: d_port() } } }

pub fn validate_handler(h: &GameHandler) -> Vec<String> {
    let mut e = Vec::new();
    if !is_safe_handler_id(&h.meta.id) { e.push("ID inválido".into()); }
    if h.meta.name.trim().is_empty() { e.push("Nombre vacío".into()); }
    if h.meta.max_players == 0 || h.meta.max_players > 4 { e.push("max_players 1..4".into()); }
    if !is_safe_executable_name(&h.launch.executable_name) { e.push("executable_name inválido".into()); }
    if let Err(err) = sanitize_launch_args(&h.launch.args) { e.push(err.to_string()); }
    if h.network.use_goldberg_lan && !is_safe_relative_subpath(&h.network.steam_api_rel_path) { e.push("steam_api_rel_path inseguro".into()); }
    e
}

impl GameHandler {
    pub fn load_from_dir(dir: &Path) -> Vec<Self> {
        let mut list = Vec::new();
        if let Ok(entries) = fs::read_dir(dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("toml") && ent.metadata().map(|m| m.len()).unwrap_or(u64::MAX) <= 64 * 1024 {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(h) = toml::from_str::<GameHandler>(&raw) { if validate_handler(&h).is_empty() { list.push(h); } }
                    }
                }
            }
        }
        list.sort_by(|a, b| a.meta.name.cmp(&b.meta.name));
        if list.is_empty() { list.push(Self::default_sample()); }
        list
    }
    pub fn default_sample() -> Self {
        Self {
            meta: HandlerMeta { id: "ejemplo-universal".into(), name: "Plantilla Universal".into(), version: "0.0.1".into(), max_players: 4 },
            capabilities: HandlerCapabilities { supports_single_pc_split: true, supports_single_pc_multi_screen: true, supports_separate_pcs: true, supports_span_split: true, supports_input_sync: true, mod_hint: String::new() },
            launch: LaunchConfig { executable_name: "Game.exe".into(), args: vec!["-windowed".into(), "-ResX={width}".into(), "-ResY={height}".into()], kill_mutexes: vec![], isolate_saves: true },
            network: NetworkConfig { use_goldberg_lan: true, steam_app_id: 480, steam_api_rel_path: "steam_api64.dll".into() },
            input: InputConfig { use_protoinput: true, fake_focus: true, xinput_hook: true },
            local_split_bridge: LocalSplitBridgeConfig::default(),
        }
    }
}

fn link_safe(src: &Path, dst: &Path) -> Result<()> {
    if dst.exists() { return Ok(()); }
    if fs::hard_link(src, dst).is_ok() { return Ok(()); }
    if fs::metadata(src).map(|m| m.len()).unwrap_or(u64::MAX) <= 16 * 1024 * 1024 { fs::copy(src, dst)?; return Ok(()); }
    bail!("Usa NTFS para hard links")
}

fn mirror_branch(src_dir: &Path, dst_dir: &Path, protected: &[String]) -> Result<()> {
    fs::create_dir_all(dst_dir)?;
    for entry in fs::read_dir(src_dir)? {
        let entry = entry?; let (src, dst) = (entry.path(), dst_dir.join(entry.file_name()));
        let meta = fs::symlink_metadata(&src)?;
        let is_reparse = {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                meta.file_type().is_symlink() || (meta.file_attributes() & 0x400 != 0)
            }
            #[cfg(not(windows))]
            {
                meta.file_type().is_symlink()
            }
        };
        if is_reparse {
            bail!("Enlace simbólico o junction bloqueado en espejo de instancia: {}", src.display());
        }
        let head = protected.first().map(|h| h.eq_ignore_ascii_case(&entry.file_name().to_string_lossy())).unwrap_or(false);
        if meta.is_dir() {
            if head && protected.len() > 1 { mirror_branch(&src, &dst, &protected[1..])?; }
            else if !dst.exists() { mirror_branch(&src, &dst, &[])?; }
        } else {
            if head && protected.len() == 1 { continue; }
            link_safe(&src, &dst)?;
        }
    }
    Ok(())
}

pub fn prepare_instance_dir(ws: &Path, game_exe: &Path, handler: &GameHandler, player_index: u8, peer_ips: &[String]) -> Result<PathBuf> {
    if !is_safe_handler_id(&handler.meta.id) { bail!("Handler ID inseguro"); }
    if let Some(ac) = inspect_game_dir_for_anticheat(game_exe)? {
        if handler.network.use_goldberg_lan || handler.input.use_protoinput {
            bail!("Anti-Cheat Guard bloqueó inyección: {}", ac.system_name);
        }
    }
    let game_dir = game_exe.parent().context("Carpeta inválida")?;
    let instance_dir = ws.join("instances").join(handler.meta.id.trim()).join(format!("player_{}", player_index + 1));
    let protected: Vec<String> = if handler.network.use_goldberg_lan && is_safe_relative_subpath(&handler.network.steam_api_rel_path) {
        Path::new(&handler.network.steam_api_rel_path).components().filter_map(|c| match c { Component::Normal(o) => Some(o.to_string_lossy().to_string()), _ => None }).collect()
    } else { Vec::new() };
    mirror_branch(game_dir, &instance_dir, &protected)?;
    if handler.network.use_goldberg_lan && !handler.network.steam_api_rel_path.is_empty() {
        let _ = ToolsChecksums::load(ws).verify_tool(ws, "gbe_fork/steam_api64.dll")?;
        let gbe_src = ws.join("tools").join("gbe_fork").join("steam_api64.dll");
        let target_dll = resolve_confined_path(&instance_dir, &handler.network.steam_api_rel_path)?;
        if let Some(p) = target_dll.parent() { fs::create_dir_all(p)?; }
        if gbe_src.exists() { if target_dll.exists() { let _ = fs::remove_file(&target_dll); } fs::copy(&gbe_src, &target_dll)?; }
        let target_parent = target_dll.parent().unwrap_or(&instance_dir);
        let sdir = resolve_confined_path(target_parent, "steam_settings")?;
        fs::create_dir_all(&sdir)?;
        let appid_file = resolve_confined_path(&sdir, "steam_appid.txt")?;
        fs::write(&appid_file, handler.network.steam_app_id.to_string())?;
        let sid = 76561197960287930u64 + u64::from(player_index);
        let user_ini = resolve_confined_path(&sdir, "configs.user.ini")?;
        fs::write(&user_ini, format!("[user::general]\naccount_name=Player {}\naccount_steamid={}\n", player_index + 1, sid))?;
        if !peer_ips.is_empty() {
            let broadcasts = resolve_confined_path(&sdir, "custom_broadcasts.txt")?;
            fs::write(&broadcasts, peer_ips.join("\n"))?;
        }
    }
    Ok(instance_dir.join(game_exe.file_name().context("Exe inválido")?))
}
