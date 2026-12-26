#![forbid(unsafe_code)]
use crate::anticheat_guard::inspect_game_dir_for_anticheat;
use crate::security::{
    is_reparse_or_symlink, is_safe_executable_name, is_safe_handler_id,
    is_safe_relative_subpath, non_link_metadata, resolve_confined_path,
    sanitize_launch_args, ToolsChecksums,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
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

fn copy_new_file(src: &Path, dst: &Path) -> Result<()> {
    let mut source = fs::File::open(src)?;
    let permissions = source.metadata()?.permissions();
    publish_new_file(dst, |file| {
        io::copy(&mut source, file)?;
        file.set_permissions(permissions)
    })
}

fn publish_new_file(dst: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> Result<()> {
    let parent = dst.parent().context("Destino sin carpeta padre")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    write(temp.as_file_mut())?;
    temp.persist_noclobber(dst)?;
    Ok(())
}

fn link_safe(src: &Path, dst: &Path) -> Result<()> {
    if let Some(meta) = non_link_metadata(dst)? {
        if !meta.is_file() {
            bail!("El destino del espejo no es un archivo: {}", dst.display());
        }
        return Ok(());
    }
    if fs::hard_link(src, dst).is_ok() {
        return Ok(());
    }
    if fs::metadata(src)?.len() <= 16 * 1024 * 1024 {
        return copy_new_file(src, dst);
    }
    bail!("Usa NTFS para hard links")
}

fn mirror_branch(src_dir: &Path, dst_dir: &Path, protected: &[String]) -> Result<()> {
    if let Some(meta) = non_link_metadata(dst_dir)? {
        if !meta.is_dir() {
            bail!("El destino del espejo no es un directorio: {}", dst_dir.display());
        }
    }
    fs::create_dir_all(dst_dir)?;

    for entry in fs::read_dir(src_dir)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), dst_dir.join(entry.file_name()));
        let meta = fs::symlink_metadata(&src)?;

        if is_reparse_or_symlink(&meta) {
            bail!("Enlace simbólico o junction bloqueado en espejo de instancia: {}", src.display());
        }

        let head = protected.first().map(|h| h.eq_ignore_ascii_case(&entry.file_name().to_string_lossy())).unwrap_or(false);

        if meta.is_dir() {
            // Revisar también las ramas existentes para completar intentos anteriores.
            let remaining = if head && protected.len() > 1 {
                &protected[1..]
            } else {
                &[]
            };
            mirror_branch(&src, &dst, remaining)?;
        } else {
            if head && protected.len() == 1 {
                continue;
            }
            if !meta.is_file() {
                bail!("Tipo de archivo no admitido en espejo de instancia: {}", src.display());
            }
            link_safe(&src, &dst)?;
        }
    }

    Ok(())
}

fn unlink_instance_file(path: &Path) -> Result<()> {
    if let Some(meta) = non_link_metadata(path)? {
        if !meta.is_file() {
            bail!("No se puede reemplazar un archivo de instancia: {}", path.display());
        }
        fs::remove_file(path)
            .with_context(|| format!("No se pudo desvincular {}", path.display()))?;
    }
    Ok(())
}

fn write_instance_file(path: &Path, contents: &[u8]) -> Result<()> {
    // El espejo puede compartir el archivo original mediante un hard link.
    unlink_instance_file(path)?;

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(contents)?;
    Ok(())
}

fn write_goldberg_settings(
    instance_dir: &Path,
    target_parent: &Path,
    app_id: u32,
    player_index: u8,
    peer_ips: &[String],
) -> Result<()> {
    let settings_rel = target_parent
        .strip_prefix(instance_dir)
        .context("Carpeta Steam fuera de la instancia")?
        .join("steam_settings");

    let sdir = resolve_confined_path(
        instance_dir,
        settings_rel.to_str().context("Ruta steam_settings inválida")?,
    )?;

    let resolve_setting = |name: &str| -> Result<PathBuf> {
        let relative = settings_rel.join(name);
        resolve_confined_path(
            instance_dir,
            relative.to_str().context("Ruta de configuración Steam inválida")?,
        )
    };

    let appid_file = resolve_setting("steam_appid.txt")?;
    let user_ini = resolve_setting("configs.user.ini")?;
    let broadcasts = resolve_setting("custom_broadcasts.txt")?;

    fs::create_dir_all(&sdir)?;

    write_instance_file(&appid_file, app_id.to_string().as_bytes())?;

    let sid = 76561197960287930u64 + u64::from(player_index);
    let user_config = format!(
        "[user::general]\naccount_name=Player {}\naccount_steamid={}\n",
        player_index + 1,
        sid
    );
    write_instance_file(&user_ini, user_config.as_bytes())?;

    if !peer_ips.is_empty() {
        write_instance_file(&broadcasts, peer_ips.join("\n").as_bytes())?;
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
    let instance_rel = format!("instances/{}/player_{}", handler.meta.id.trim(), player_index + 1);
    let instance_dir = resolve_confined_path(ws, &instance_rel)?;

    let protected: Vec<String> = if handler.network.use_goldberg_lan && is_safe_relative_subpath(&handler.network.steam_api_rel_path) {
        Path::new(&handler.network.steam_api_rel_path).components().filter_map(|c| match c { Component::Normal(o) => Some(o.to_string_lossy().to_string()), _ => None }).collect()
    } else { Vec::new() };

    mirror_branch(game_dir, &instance_dir, &protected)?;

    if handler.network.use_goldberg_lan && !handler.network.steam_api_rel_path.is_empty() {
        let gbe_src = ws.join("tools").join("gbe_fork").join("steam_api64.dll");
        if !gbe_src.is_file() {
            bail!("Falta la DLL de Goldberg: {}", gbe_src.display());
        }
        ToolsChecksums::load(ws).verify_tool(ws, "gbe_fork/steam_api64.dll")?;
        let target_dll = resolve_confined_path(&instance_dir, &handler.network.steam_api_rel_path)?;

        if let Some(p) = target_dll.parent() {
            fs::create_dir_all(p)?;
        }

        unlink_instance_file(&target_dll)?;
        copy_new_file(&gbe_src, &target_dll)?;

        let target_parent = target_dll.parent().unwrap_or(&instance_dir);
        write_goldberg_settings(
            &instance_dir,
            target_parent,
            handler.network.steam_app_id,
            player_index,
            peer_ips,
        )?;
    }

    Ok(instance_dir.join(game_exe.file_name().context("Exe inválido")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "tessel-handler-{}-{nanos}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn failed_copy_never_exposes_partial_destination() {
        let temp = TestDir::new();
        let dst = temp.0.join("copy.dat");
        let result = publish_new_file(&dst, |file| {
            file.write_all(b"partial")?;
            assert!(!dst.exists());
            Err(io::Error::other("interrupted"))
        });
        assert!(result.is_err());
        assert!(!dst.exists());

        let src = temp.0.join("source.dat");
        fs::write(&src, b"complete").unwrap();
        copy_new_file(&src, &dst).unwrap();
        fs::write(&src, b"replacement").unwrap();
        assert!(copy_new_file(&src, &dst).is_err());
        assert_eq!(fs::read(dst).unwrap(), b"complete");
    }

    #[test]
    fn configured_goldberg_requires_dll() {
        let temp = TestDir::new();
        let game = temp.0.join("game");
        fs::create_dir(&game).unwrap();
        let exe = game.join("Game.exe");
        fs::write(&exe, b"game").unwrap();
        let handler = GameHandler::default_sample();
        let err = prepare_instance_dir(&temp.0, &exe, &handler, 0, &[]).unwrap_err();
        assert!(err.to_string().contains("Falta la DLL de Goldberg"));
    }

    #[test]
    fn mirror_retry_completes_existing_branches() {
        let temp = TestDir::new();
        let game = temp.0.join("game");
        let instance = temp.0.join("instance");

        fs::create_dir_all(game.join("nested")).unwrap();
        fs::create_dir_all(instance.join("nested")).unwrap();
        fs::write(game.join("nested/repaired.dat"), b"repaired").unwrap();
        fs::write(instance.join("nested/existing.dat"), b"preserved").unwrap();

        mirror_branch(&game, &instance, &[]).unwrap();

        assert_eq!(
            fs::read(instance.join("nested/repaired.dat")).unwrap(),
            b"repaired"
        );
        assert_eq!(
            fs::read(instance.join("nested/existing.dat")).unwrap(),
            b"preserved"
        );
    }

    #[cfg(unix)]
    #[test]
    fn mirror_retry_recovers_after_rejected_nested_symlink() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let game = temp.0.join("game");
        let instance = temp.0.join("instance");
        let outside = temp.0.join("outside.dat");
        let source_file = game.join("nested/file.dat");

        fs::create_dir_all(game.join("nested")).unwrap();
        fs::write(&outside, b"outside").unwrap();
        symlink(&outside, &source_file).unwrap();

        assert!(mirror_branch(&game, &instance, &[]).is_err());
        assert!(instance.join("nested").is_dir());

        fs::remove_file(&source_file).unwrap();
        fs::write(&source_file, b"repaired").unwrap();

        mirror_branch(&game, &instance, &[]).unwrap();

        assert_eq!(
            fs::read(instance.join("nested/file.dat")).unwrap(),
            b"repaired"
        );
        assert_eq!(fs::read(&outside).unwrap(), b"outside");
    }

    #[test]
    fn goldberg_settings_replacements_preserve_hard_linked_originals() {
        let temp = TestDir::new();
        let game = temp.0.join("game");
        let instance = temp.0.join("instance");
        let source_settings = game.join("steam_settings");
        let instance_settings = instance.join("steam_settings");

        fs::create_dir_all(&source_settings).unwrap();
        fs::create_dir_all(&instance_settings).unwrap();

        let names = [
            "steam_appid.txt",
            "configs.user.ini",
            "custom_broadcasts.txt",
        ];

        for name in names {
            fs::write(source_settings.join(name), b"original").unwrap();
            fs::hard_link(
                source_settings.join(name),
                instance_settings.join(name),
            ).unwrap();
        }

        write_goldberg_settings(
            &instance,
            &instance,
            480,
            0,
            &["127.0.0.1".to_string()],
        ).unwrap();

        for name in names {
            assert_eq!(fs::read(source_settings.join(name)).unwrap(), b"original");
        }

        assert_eq!(
            fs::read_to_string(instance_settings.join("steam_appid.txt")).unwrap(),
            "480"
        );
        assert_eq!(
            fs::read_to_string(instance_settings.join("configs.user.ini")).unwrap(),
            "[user::general]\naccount_name=Player 1\naccount_steamid=76561197960287930\n"
        );
        assert_eq!(
            fs::read_to_string(instance_settings.join("custom_broadcasts.txt")).unwrap(),
            "127.0.0.1"
        );
    }

    #[cfg(unix)]
    #[test]
    fn goldberg_rejects_symlinked_settings_directory() {
        use std::os::unix::fs::symlink;

        let temp = TestDir::new();
        let instance = temp.0.join("instance");
        let outside = temp.0.join("outside");

        fs::create_dir(&instance).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("steam_appid.txt"), b"original").unwrap();
        symlink(&outside, instance.join("steam_settings")).unwrap();

        assert!(write_goldberg_settings(
            &instance,
            &instance,
            480,
            0,
            &["127.0.0.1".to_string()],
        ).is_err());

        assert_eq!(
            fs::read(outside.join("steam_appid.txt")).unwrap(),
            b"original"
        );
        assert!(!outside.join("configs.user.ini").exists());
        assert!(!outside.join("custom_broadcasts.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn goldberg_rejects_each_symlinked_settings_file() {
        use std::os::unix::fs::symlink;

        for name in [
            "steam_appid.txt",
            "configs.user.ini",
            "custom_broadcasts.txt",
        ] {
            let temp = TestDir::new();
            let instance = temp.0.join("instance");
            let settings = instance.join("steam_settings");
            let outside = temp.0.join("outside.txt");

            fs::create_dir_all(&settings).unwrap();
            fs::write(&outside, b"original").unwrap();
            symlink(&outside, settings.join(name)).unwrap();

            assert!(write_goldberg_settings(
                &instance,
                &instance,
                480,
                0,
                &["127.0.0.1".to_string()],
            ).is_err());

            assert_eq!(fs::read(&outside).unwrap(), b"original");
        }
    }

    #[test]
    fn settings_replacement_propagates_unlink_failure() {
        let temp = TestDir::new();
        let path = temp.0.join("steam_appid.txt");
        fs::create_dir(&path).unwrap();

        assert!(write_instance_file(&path, b"480").is_err());
        assert!(path.is_dir());
    }
}
