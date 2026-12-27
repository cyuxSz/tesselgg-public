//! Los mods que ya están en la carpeta de un juego, y encenderlos o apagarlos.
//!
//! Aquí no se instala, descarga ni borra nada: apagar un mod es cambiarle el nombre o la carpeta, como ya
//! hacen los gestores conocidos, y encenderlo es devolverlo. El estado se lee del disco cada vez, así que
//! lo que cambie otro programa también se ve. Los juegos con antitrampas no se tocan.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use tessel_win32_ffi::rename_new;

use crate::apply::{ApplyError, Result, failed, game_root, inside, refuse_near};

/// Con qué se cargan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Loader {
    BepInEx,
    MelonLoader,
    /// El de Stardew Valley.
    Smapi,
    /// Los de Minecraft: Forge, Fabric y parecidos.
    Jar,
    /// Paquetes de Unreal Engine.
    Pak,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mod {
    pub name: String,
    pub loader: Loader,
    pub active: bool,
    /// Dentro del juego y con `/`. Cambia al encenderlo o apagarlo.
    pub path: String,
}

const OFF: &str = ".disabled";
const PLUGINS: &str = "BepInEx/plugins";
/// Fuera de donde BepInEx busca: dentro cargaría también las carpetas con otro nombre.
const PLUGINS_OFF: &str = "BepInEx/plugins.disabled";
const PAK_DIRS: [&str; 2] = ["~mods", "LogicMods"];
/// Un paquete de Unreal puede venir en tres archivos que van juntos.
const PAK_PARTS: [&str; 3] = ["pak", "ucas", "utoc"];
/// Más de esto en una sola carpeta no son mods.
const MAX_ENTRIES: usize = 4096;

struct Entry {
    name: String,
    dir: bool,
}

/// Lo que hay en una carpeta del juego. Sin enlaces: podrían llevar fuera. Si no existe, nada.
fn entries(root: &Path, dir: &str) -> Result<Vec<Entry>> {
    let path = if dir.is_empty() {
        root.to_path_buf()
    } else {
        // Detrás de un enlace no se mira ni se toca.
        let Ok(path) = inside(root, dir) else { return Ok(Vec::new()) };
        path
    };
    let found = match fs::read_dir(&path) {
        Ok(found) => found,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => return Ok(Vec::new()),
        Err(error) => return Err(failed(&path)(error)),
    };
    let mut entries = Vec::new();
    for entry in found.take(MAX_ENTRIES) {
        let entry = entry.map_err(failed(&path))?;
        let kind = entry.file_type().map_err(failed(&path))?;
        // Un nombre que no se puede escribir como texto tampoco se podría devolver igual.
        let Ok(name) = entry.file_name().into_string() else { continue };
        if !is_link(&entry, kind) {
            entries.push(Entry { name, dir: kind.is_dir() });
        }
    }
    Ok(entries)
}

fn is_link(entry: &fs::DirEntry, kind: fs::FileType) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Incluye las uniones de carpetas.
        if entry.metadata().is_ok_and(|meta| meta.file_attributes() & 0x400 != 0) {
            return true;
        }
    }
    let _ = entry;
    kind.is_symlink()
}

fn exists(root: &Path, path: &str) -> bool {
    inside(root, path).is_ok_and(|path| path.exists())
}

/// El nombre sin la terminación, y si está encendido. `None` si no es de este tipo.
fn split<'a>(name: &'a str, extension: &str) -> Option<(&'a str, bool)> {
    let strip = |name: &'a str, end: &str| {
        let at = name.len().checked_sub(end.len())?;
        name.get(at..)?.eq_ignore_ascii_case(end).then(|| &name[..at])
    };
    let (name, active) = strip(name, OFF).map_or((name, true), |name| (name, false));
    let stem = strip(name, &format!(".{extension}")).filter(|stem| !stem.is_empty())?;
    Some((stem, active))
}

fn has_plugin(root: &Path, dir: &str, depth: u8) -> Result<bool> {
    for entry in entries(root, dir)? {
        let path = format!("{dir}/{}", entry.name);
        if split(&entry.name, "dll").is_some_and(|_| !entry.dir) || (entry.dir && depth > 0 && has_plugin(root, &path, depth - 1)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn files(root: &Path, dir: &str, extension: &str, loader: Loader, found: &mut Vec<Mod>) -> Result<()> {
    for entry in entries(root, dir)?.into_iter().filter(|entry| !entry.dir) {
        if let Some((stem, active)) = split(&entry.name, extension) {
            let active = active && dir != PLUGINS_OFF;
            found.push(Mod { name: stem.to_owned(), loader, active, path: format!("{dir}/{}", entry.name) });
        }
    }
    Ok(())
}

/// El nombre que se puso su autor. Los de Stardew admiten comentarios: entonces vale el de la carpeta.
fn manifest_name(root: &Path, dir: &str) -> Option<String> {
    let raw = crate::apply::read(root, &format!("{dir}/manifest.json")).ok()??;
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
    let manifest: serde_json::Value = serde_json::from_slice(raw).ok()?;
    let name: String = manifest.get("Name")?.as_str()?.chars().filter(|c| !c.is_control()).take(80).collect();
    (!name.trim().is_empty()).then(|| name.trim().to_owned())
}

/// Los mods de un juego, por nombre. Vacío si no usa ninguno de los cargadores conocidos.
pub fn detect(game_dir: &Path) -> Result<Vec<Mod>> {
    let root = game_root(game_dir)?;
    let mut found = Vec::new();
    if exists(&root, "BepInEx/core") {
        for (dir, on) in [(PLUGINS, true), (PLUGINS_OFF, false)] {
            files(&root, dir, "dll", Loader::BepInEx, &mut found)?;
            for entry in entries(&root, dir)?.into_iter().filter(|entry| entry.dir) {
                let path = format!("{dir}/{}", entry.name);
                if has_plugin(&root, &path, 3)? {
                    found.push(Mod { name: entry.name, loader: Loader::BepInEx, active: on, path });
                }
            }
        }
    }
    if exists(&root, "MelonLoader") {
        files(&root, "Mods", "dll", Loader::MelonLoader, &mut found)?;
    }
    if exists(&root, "smapi-internal") {
        for entry in entries(&root, "Mods")?.into_iter().filter(|entry| entry.dir) {
            let path = format!("Mods/{}", entry.name);
            if exists(&root, &format!("{path}/manifest.json")) {
                let folder = entry.name.trim_start_matches('.').to_owned();
                let name = manifest_name(&root, &path).unwrap_or(folder);
                found.push(Mod { name, loader: Loader::Smapi, active: !entry.name.starts_with('.'), path });
            }
        }
    }
    files(&root, "mods", "jar", Loader::Jar, &mut found)?;
    for project in entries(&root, "")?.into_iter().filter(|entry| entry.dir) {
        for dir in PAK_DIRS {
            let dir = format!("{}/Content/Paks/{dir}", project.name);
            files(&root, &dir, "pak", Loader::Pak, &mut found)?;
        }
    }
    found.sort_by_cached_key(|found| (found.name.to_lowercase(), found.path.clone()));
    Ok(found)
}

/// Qué se renombra, de dónde a dónde. El primero es el mod.
fn moves(root: &Path, item: &Mod, active: bool) -> Result<Vec<(String, String)>> {
    let unsafe_path = || ApplyError::UnsafePath(item.path.clone());
    let (dir, name) = item.path.rsplit_once('/').ok_or_else(unsafe_path)?;
    let toggled = |name: &str| {
        if active { name[..name.len() - OFF.len()].to_owned() } else { format!("{name}{OFF}") }
    };
    let to = match item.loader {
        Loader::BepInEx if inside(root, &item.path)?.is_dir() => {
            format!("{}/{name}", if active { PLUGINS } else { PLUGINS_OFF })
        }
        Loader::BepInEx if dir == PLUGINS_OFF => {
            let name = if split(name, "dll").is_some_and(|(_, on)| !on) { toggled(name) } else { name.to_owned() };
            format!("{PLUGINS}/{name}")
        }
        Loader::Smapi if active => format!("{dir}/{}", name.trim_start_matches('.')),
        Loader::Smapi => format!("{dir}/.{name}"),
        _ => format!("{dir}/{}", toggled(name)),
    };
    let mut moves = vec![(item.path.clone(), to)];
    if item.loader == Loader::Pak {
        for entry in entries(root, dir)?.into_iter().filter(|entry| !entry.dir && entry.name != name) {
            let part = PAK_PARTS.iter().find_map(|part| split(&entry.name, part));
            if part.is_some_and(|(stem, on)| stem == item.name && on != active) {
                moves.push((format!("{dir}/{}", entry.name), format!("{dir}/{}", toggled(&entry.name))));
            }
        }
    }
    Ok(moves)
}

/// Enciende o apaga un mod y devuelve cómo quedó. Si algo falla, todo queda como estaba.
pub fn set_active(game_dir: &Path, item: &Mod, active: bool) -> Result<Mod> {
    let root = game_root(game_dir)?;
    // Lo que se enseñó pudo cambiar: solo vale lo que hay ahora.
    if !detect(&root)?.contains(item) {
        return Err(ApplyError::ChangedMeanwhile(item.path.clone()));
    }
    if item.active == active {
        return Ok(item.clone());
    }
    refuse_near(&root.join("juego"))?;
    // Para buscar antitrampas se miran todos los proyectos, aunque no quepan en la lista de mods.
    for project in fs::read_dir(&root).map_err(failed(&root))? {
        let project = project.map_err(failed(&root))?;
        let kind = project.file_type().map_err(failed(&root))?;
        if !kind.is_dir() || is_link(&project, kind) {
            continue;
        }
        let binaries = project.path().join("Binaries");
        if binaries.is_dir() {
            refuse_near(&binaries.join("juego"))?;
        }
    }
    let moves = moves(&root, item, active)?;
    let mut paths: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (from, to) in &moves {
        let (from, target) = (inside(&root, from)?, inside(&root, to)?);
        // En Windows renombrar pisa lo que haya.
        if target.symlink_metadata().is_ok() {
            return Err(ApplyError::AlreadyExists(to.clone()));
        }
        paths.push((from, target));
    }
    if let Some(parent) = paths[0].1.parent()
        && !parent.exists()
    {
        fs::create_dir(parent).map_err(failed(parent))?;
    }
    for (done, (from, to)) in paths.iter().enumerate() {
        if let Err(error) = rename_new(from, to) {
            for (from, to) in paths[..done].iter().rev() {
                let _ = rename_new(to, from);
            }
            return Err(failed(from)(error));
        }
    }
    let path = moves.into_iter().next().map_or_else(String::new, |(_, to)| to);
    Ok(Mod { active, path, ..item.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for file in files {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file).unwrap();
        }
        dir
    }

    fn seen(dir: &Path) -> Vec<(String, bool, String)> {
        detect(dir).unwrap().into_iter().map(|item| (item.name, item.active, item.path)).collect()
    }

    fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let mut all = Vec::new();
        for entry in fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
            if entry.is_dir() { all.extend(tree(&entry)) } else { all.push((entry.clone(), fs::read(entry).unwrap())) }
        }
        all.sort();
        all
    }

    /// Apaga y enciende cada uno: el juego queda idéntico, y mientras está apagado no se carga.
    fn round_trip(dir: &Path) {
        let before = tree(dir);
        for item in detect(dir).unwrap() {
            let other = set_active(dir, &item, !item.active).unwrap();
            assert_eq!((other.active, &other.name), (!item.active, &item.name));
            assert!(detect(dir).unwrap().contains(&other), "{other:?}");
            assert_eq!(set_active(dir, &other, item.active).unwrap(), item);
            assert_eq!(tree(dir), before);
        }
    }

    #[test]
    fn each_loader_finds_its_mods_and_toggling_is_reversible() {
        let bepinex = game(&[
            "BepInEx/core/BepInEx.dll",
            "BepInEx/plugins/Mapa.dll",
            "BepInEx/plugins/Viejo.DLL.disabled",
            "BepInEx/plugins/Autor-Cofres/plugins/Cofres.dll",
            "BepInEx/plugins/Autor-Cofres/icon.png",
            "BepInEx/plugins/textos/es.json",
            "BepInEx/plugins.disabled/Autor-Naves/Naves.dll",
        ]);
        assert_eq!(seen(bepinex.path()), [
            ("Autor-Cofres".into(), true, "BepInEx/plugins/Autor-Cofres".into()),
            ("Autor-Naves".into(), false, "BepInEx/plugins.disabled/Autor-Naves".into()),
            ("Mapa".into(), true, "BepInEx/plugins/Mapa.dll".into()),
            ("Viejo".into(), false, "BepInEx/plugins/Viejo.DLL.disabled".into()),
        ]);
        round_trip(bepinex.path());

        let melon = game(&["MelonLoader/net6/MelonLoader.dll", "Mods/Luz.dll", "Mods/leeme.txt"]);
        assert_eq!(seen(melon.path()), [("Luz".into(), true, "Mods/Luz.dll".into())]);
        round_trip(melon.path());

        let smapi = game(&["smapi-internal/SMAPI.dll", "Mods/Granja/manifest.json", "Mods/.Peces/manifest.json", "Mods/otra/nota.txt"]);
        fs::write(smapi.path().join("Mods/Granja/manifest.json"), b"\xef\xbb\xbf{\"Name\": \"Granja grande\"}").unwrap();
        assert_eq!(seen(smapi.path()), [
            ("Granja grande".into(), true, "Mods/Granja".into()),
            ("Peces".into(), false, "Mods/.Peces".into()),
        ]);
        round_trip(smapi.path());

        let jar = game(&["mods/sodium.jar", "mods/mapa.jar.disabled"]);
        assert_eq!(seen(jar.path()).len(), 2);
        round_trip(jar.path());
    }

    #[test]
    fn loose_plugins_in_the_disabled_folder_are_off() {
        for name in ["Mapa.dll", "Mapa.dll.disabled"] {
            let path = format!("{PLUGINS_OFF}/{name}");
            let dir = game(&["BepInEx/core/base.dll", &path]);
            let item = detect(dir.path()).unwrap().remove(0);
            assert!(!item.active);
            let on = set_active(dir.path(), &item, true).unwrap();
            assert_eq!(on.path, "BepInEx/plugins/Mapa.dll");
            assert!(!dir.path().join(path).exists());
            assert_eq!(detect(dir.path()).unwrap(), [on]);
        }
    }

    #[test]
    fn a_pak_moves_with_its_parts_and_nothing_else() {
        let dir = game(&[
            "Palabras/Content/Paks/juego.pak",
            "Palabras/Content/Paks/~mods/Casco.pak",
            "Palabras/Content/Paks/~mods/Casco.ucas",
            "Palabras/Content/Paks/~mods/Casco.utoc",
            "Palabras/Content/Paks/~mods/Casco2.pak",
        ]);
        let found = detect(dir.path()).unwrap();
        assert_eq!(found.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), ["Casco", "Casco2"]);
        set_active(dir.path(), &found[0], false).unwrap();
        let mods = dir.path().join("Palabras/Content/Paks/~mods");
        for part in PAK_PARTS {
            assert!(mods.join(format!("Casco.{part}.disabled")).exists() && !mods.join(format!("Casco.{part}")).exists());
        }
        assert!(mods.join("Casco2.pak").exists() && dir.path().join("Palabras/Content/Paks/juego.pak").exists());
        round_trip(dir.path());
    }

    #[test]
    fn nothing_is_overwritten_and_what_changed_is_said() {
        let dir = game(&["mods/mapa.jar", "mods/mapa.jar.disabled"]);
        let before = tree(dir.path());
        for item in detect(dir.path()).unwrap() {
            assert!(matches!(set_active(dir.path(), &item, !item.active), Err(ApplyError::AlreadyExists(_))));
        }
        let gone = Mod { name: "otro".into(), loader: Loader::Jar, active: true, path: "mods/../otro.jar".into() };
        assert!(matches!(set_active(dir.path(), &gone, false), Err(ApplyError::ChangedMeanwhile(_))));
        assert_eq!(tree(dir.path()), before);
    }

    #[test]
    fn anticheat_inside_project_binaries_stops_the_change() {
        let dir = game(&["Proyecto/Content/Paks/~mods/Mapa.pak", "Proyecto/Binaries/Win64/EasyAntiCheat/programa.exe"]);
        let before = tree(dir.path());
        let item = detect(dir.path()).unwrap().remove(0);
        assert_eq!(set_active(dir.path(), &item, false), Err(ApplyError::AntiCheat("EasyAntiCheat")));
        assert_eq!(tree(dir.path()), before);
    }

    #[test]
    fn games_without_mods_or_with_anticheat_stay_untouched() {
        // Una carpeta «Mods» sin cargador no dice nada.
        let plain = game(&["juego.exe", "Mods/algo.dll", "BepInEx/plugins/Suelto.dll"]);
        assert!(detect(plain.path()).unwrap().is_empty());
        assert!(matches!(detect(&plain.path().join("no")), Err(ApplyError::NoGameFolder)));
        let guarded = game(&["mods/mapa.jar", "EasyAntiCheat/EasyAntiCheat.exe"]);
        let item = detect(guarded.path()).unwrap().remove(0);
        assert_eq!(set_active(guarded.path(), &item, false), Err(ApplyError::AntiCheat("EasyAntiCheat")));
        assert!(guarded.path().join("mods/mapa.jar").exists());
    }
}
