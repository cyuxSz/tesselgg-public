//! Escribir un handler sin saber el formato: se mira qué motor usa el juego y qué opciones de pantalla
//! completa tiene en sus archivos, y con lo que se elija se escribe el `.toml`. Mirar no cambia nada.

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::format::{FORMAT, FileChange, Game, Handler, Name, Raw, Rejected, Saves, is_portable_path, needed};

/// Lo que se mira de un juego, como mucho.
const MAX_ENTRIES: usize = 4000;
const MAX_DEPTH: usize = 4;
const MAX_FILE: u64 = 256 * 1024;
const MAX_FOUND: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Unity,
    Unreal,
    Source,
    Godot,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Self::Unity => "Unity",
            Self::Unreal => "Unreal Engine",
            Self::Source => "Source",
            Self::Godot => "Godot",
        }
    }

    /// Las opciones de ese motor para abrir en una ventana del tamaño de cada jugador.
    pub fn window_options(self) -> Vec<String> {
        let options: &[&str] = match self {
            Self::Unity => {
                &["-screen-fullscreen", "0", "-popupwindow", "-screen-width", "{ancho}", "-screen-height", "{alto}"]
            }
            Self::Unreal => &["-windowed", "-ResX={ancho}", "-ResY={alto}", "-WinX={x}", "-WinY={y}"],
            Self::Source => &["-windowed", "-noborder", "-w", "{ancho}", "-h", "{alto}", "-x", "{x}", "-y", "{y}"],
            Self::Godot => &["--windowed", "--resolution", "{ancho}x{alto}", "--position", "{x},{y}"],
        };
        options.iter().map(|option| (*option).to_owned()).collect()
    }
}

/// Una opción de pantalla completa que ahora está puesta, y con qué se quita.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    /// Desde la carpeta del juego, con `/`.
    pub path: String,
    pub section: Option<String>,
    pub key: String,
    pub now: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Suggestion {
    pub engine: Option<Engine>,
    pub settings: Vec<Setting>,
}

/// La ruta de un programa desde la carpeta de su juego. `None` si está fuera.
pub fn program_in(game_dir: &Path, exe: &Path) -> Option<String> {
    let parts = exe.strip_prefix(game_dir).ok()?.components();
    let parts: Option<Vec<_>> = parts.map(|part| part.as_os_str().to_str()).collect();
    parts.map(|parts| parts.join("/")).filter(|path| !path.is_empty())
}

/// Mira un juego. Lo que no se pueda leer se salta.
pub fn suggest(game_dir: &Path, program: &str) -> Suggestion {
    let exe = game_dir.join(program);
    let beside = exe.parent().unwrap_or(game_dir);
    let is = |path: PathBuf| path.exists();
    let lower = program.to_lowercase();
    let engine = if is(beside.join("UnityPlayer.dll")) || is(exe.with_extension("").with_added("_Data")) {
        Some(Engine::Unity)
    } else if lower.contains("binaries/win") || is(game_dir.join("Engine/Binaries")) {
        Some(Engine::Unreal)
    } else if is(beside.join("bin/engine.dll")) || is(beside.join("bin/win64/engine.dll")) {
        Some(Engine::Source)
    } else if is(exe.with_extension("pck")) {
        Some(Engine::Godot)
    } else {
        None
    };
    let mut settings = Vec::new();
    look(game_dir, "", 0, &mut 0, &mut settings);
    Suggestion { engine, settings }
}

trait WithAdded {
    fn with_added(self, text: &str) -> PathBuf;
}

impl WithAdded for PathBuf {
    fn with_added(self, text: &str) -> PathBuf {
        let mut path = self.into_os_string();
        path.push(text);
        path.into()
    }
}

fn look(dir: &Path, path: &str, depth: usize, seen: &mut usize, found: &mut Vec<Setting>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.take(MAX_ENTRIES).flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        *seen += 1;
        if *seen > MAX_ENTRIES || found.len() >= MAX_FOUND {
            return;
        }
        // Un enlace puede llevar fuera del juego: no es ni archivo ni carpeta y se salta.
        let (Ok(kind), Some(name)) = (entry.file_type(), entry.file_name().to_str().map(str::to_owned)) else {
            continue;
        };
        let path = if path.is_empty() { name } else { format!("{path}/{name}") };
        if kind.is_dir() && depth < MAX_DEPTH {
            look(&entry.path(), &path, depth + 1, seen, found);
        } else if kind.is_file() && is_portable_path(&path) {
            let ext = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
            if matches!(ext.as_str(), "ini" | "cfg" | "conf" | "properties" | "settings")
                && entry.metadata().is_ok_and(|data| data.len() <= MAX_FILE)
                && let Ok(text) = fs::read_to_string(entry.path())
            {
                found.extend(fullscreen_settings(&path, &text));
                found.truncate(MAX_FOUND);
            }
        }
    }
}

/// Las opciones de un archivo que dejan el juego a pantalla completa.
fn fullscreen_settings(path: &str, text: &str) -> Vec<Setting> {
    let mut section = None;
    let mut found: Vec<Setting> = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.starts_with([';', '#']) {
            continue;
        }
        if let Some((name, _)) = line.strip_prefix('[').and_then(|line| line.split_once(']')) {
            section = Some(name.trim().to_owned());
            continue;
        }
        let Some((key, now)) = line.split_once('=') else { continue };
        let (key, now) = (key.trim(), now.trim());
        let plain: String = key.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        let to = match plain.as_str() {
            "fullscreen" | "bfullscreen" | "isfullscreen" | "startfullscreen" | "pantallacompleta" => false,
            "windowed" | "bwindowed" | "windowmode" | "windowedmode" | "iswindowed" => true,
            _ => continue,
        };
        let value = match (now.to_ascii_lowercase().as_str(), to) {
            ("1", false) => "0",
            ("0", true) => "1",
            ("true", false) => if now == "True" { "False" } else { "false" },
            ("false", true) => if now == "False" { "True" } else { "true" },
            ("yes", false) => "no",
            ("no", true) => "yes",
            _ => continue,
        };
        // Repetida en la misma sección, no se sabría cuál manda.
        if found.iter().any(|other| other.key == key && other.section == section) {
            continue;
        }
        found.push(Setting {
            path: path.to_owned(),
            section: section.clone(),
            key: key.to_owned(),
            now: now.to_owned(),
            value: value.to_owned(),
        });
    }
    found
}

/// Lo que se fue eligiendo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub game: String,
    pub program: String,
    pub players: u8,
    pub options: Vec<String>,
    pub settings: Vec<Setting>,
    pub separate_saves: bool,
}

/// Un nombre como identificador: «El Juego 2» queda `el-juego-2`.
fn id_of(name: &str) -> String {
    let lower = name.to_lowercase();
    let plain = lower.chars().map(|c| match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        c if c.is_ascii_alphanumeric() => c,
        _ => ' ',
    });
    let id = plain.collect::<String>().split_whitespace().take(8).collect::<Vec<_>>().join("-");
    let id: String = id.chars().take(48).collect();
    if id.is_empty() { "mi-handler".to_owned() } else { format!("mi-{}", id.trim_end_matches('-')) }
}

impl Draft {
    /// El texto del handler y el handler, ya comprobado como cualquier otro.
    pub fn write(&self) -> Result<(String, Handler), Rejected> {
        let changes = self.settings.iter().map(|setting| FileChange::Set {
            path: setting.path.clone(),
            section: setting.section.clone(),
            key: setting.key.clone(),
            value: setting.value.clone(),
        });
        let mut raw = Raw {
            format: FORMAT,
            id: id_of(&self.game),
            version: "1.0.0".to_owned(),
            author: "Local".to_owned(),
            license: "CC0-1.0".to_owned(),
            permissions: Vec::new(),
            saves: if self.separate_saves { Saves::Separate } else { Saves::Shared },
            arguments: self.options.clone(),
            name: Name { en: self.game.trim().to_owned(), es: self.game.trim().to_owned() },
            game: Game { program: self.program.clone(), players: [2, self.players] },
            changes: changes.collect(),
        };
        raw.permissions = needed(&raw).into_iter().collect();
        let text = toml::to_string(&raw).map_err(|error| Rejected::Unreadable(error.to_string()))?;
        Handler::parse(&text).map(|handler| (text, handler))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{apply::plan, format::Permission};

    #[test]
    fn fullscreen_uses_the_same_sections_as_the_game_changes() {
        let text = "\u{feff}[ Video ] ; ajustes\n\u{feff}Fullscreen=1\n[Otra] texto\nWindowed=0";
        let settings = fullscreen_settings("juego.ini", text);
        assert_eq!(settings.len(), 2);
        assert_eq!(settings[0].section.as_deref(), Some("Video"));
        assert_eq!(settings[0].key, "Fullscreen");
        assert_eq!(settings[1].section.as_deref(), Some("Otra"));
        assert!(fullscreen_settings("juego.ini", " ;Fullscreen=1\n\u{feff}#Windowed=0").is_empty());
    }

    #[test]
    fn a_written_handler_is_accepted_and_does_what_was_chosen() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("config")).unwrap();
        for file in ["Juego.exe", "UnityPlayer.dll"] {
            fs::write(dir.path().join(file), "x").unwrap();
        }
        fs::write(dir.path().join("config/video.ini"), "Volumen=1\n[Video]\nFullscreen = True\nWindowed=1\n").unwrap();
        fs::write(dir.path().join("config/fullscreen.log"), "Fullscreen=1\n").unwrap();
        let program = program_in(dir.path(), &dir.path().join("Juego.exe")).unwrap();
        let seen = suggest(dir.path(), &program);
        assert_eq!(seen.engine, Some(Engine::Unity));
        assert_eq!(seen.settings.len(), 1);
        assert_eq!((seen.settings[0].now.as_str(), seen.settings[0].value.as_str()), ("True", "False"));

        let mut draft = Draft {
            game: "El Niño: Edición 2".into(),
            program,
            players: 4,
            options: Engine::Unity.window_options(),
            settings: seen.settings,
            separate_saves: true,
        };
        let (text, handler) = draft.write().unwrap();
        assert_eq!(Handler::parse(&text).unwrap(), handler);
        assert_eq!(handler.id(), "mi-el-nino-edicion-2");
        assert_eq!(handler.players(), [2, 4]);
        assert_eq!(
            handler.permissions().into_iter().collect::<Vec<_>>(),
            [Permission::Options, Permission::ChangeFiles, Permission::SeparateSaves]
        );
        let plan = plan(&handler, dir.path(), 2).unwrap();
        assert!(plan.steps()[0].after.contains("False") && plan.steps()[0].after.contains("Volumen=1"));

        // Pasa por las mismas comprobaciones que uno de fuera.
        draft.options = vec!["{nada}".into()];
        assert!(draft.write().is_err());
        // Sin elegir nada no pide ningún permiso.
        (draft.options, draft.settings, draft.separate_saves) = (Vec::new(), Vec::new(), false);
        assert!(draft.write().unwrap().1.permissions().is_empty());
    }

    #[test]
    fn every_engine_is_recognized_by_its_files() {
        for (program, file, engine) in [
            ("a.exe", "a_Data/x", Some(Engine::Unity)),
            ("Juego/Binaries/Win64/a.exe", "x", Some(Engine::Unreal)),
            ("a.exe", "Engine/Binaries/x", Some(Engine::Unreal)),
            ("a.exe", "bin/engine.dll", Some(Engine::Source)),
            ("a.exe", "a.pck", Some(Engine::Godot)),
            ("a.exe", "otro.dll", None),
        ] {
            let dir = tempfile::tempdir().unwrap();
            for path in [program, file] {
                let path = dir.path().join(path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, "x").unwrap();
            }
            assert_eq!(suggest(dir.path(), program).engine, engine, "{file}");
        }
        assert_eq!(program_in(Path::new("a"), Path::new("b/c.exe")), None);
    }
}
