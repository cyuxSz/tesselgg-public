//! Ajustes de apariencia guardados en la carpeta de datos.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use flume::{Receiver, Sender};

use crate::idioma::{self, Idioma, ajustes::ParteDanada};
use crate::state::{SeatProfile, ThemeAtmosphereStore, read_profiles};

pub const SETTINGS_FILE: &str = "ajustes.json";
/// Copia del mapeo de los asientos sin perfil. Una versión de antes del mapeo no conoce ese campo y
/// lo borra al guardar los ajustes; este archivo no lo toca.
const MAPPINGS_FILE: &str = "mapeos.json";
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Quien espera un guardado y su resultado.
type Ack = Sender<Result<(), String>>;

pub struct Loaded {
    pub theme: ThemeAtmosphereStore,
    pub notice: Option<String>,
    /// Falso si guardar pisaría un archivo que no se pudo leer ni apartar.
    pub writable: bool,
}

pub fn load(dir: &Path) -> Loaded {
    let mut loaded = load_settings(dir);
    let path = dir.join(SETTINGS_FILE);
    // Si los ajustes traen su mapeo, mandan ellos: la copia puede ser más vieja.
    if loaded.writable && !has_mappings(&path) {
        restore_mappings(dir, &mut loaded);
    }
    loaded
}

/// Si los ajustes dicen algo del mapeo, aunque sea que no hay ninguno.
fn has_mappings(settings: &Path) -> bool {
    fs::read(settings).is_ok_and(|bytes| {
        serde_json::from_slice::<serde_json::Value>(&bytes)
            .is_ok_and(|json| json.get("seat_profiles").is_some())
    })
}

/// Recupera el mapeo de su copia. Si está dañada, la aparta antes de que se escriba encima.
fn restore_mappings(dir: &Path, loaded: &mut Loaded) {
    let idioma = loaded.theme.idioma;
    let path = dir.join(MAPPINGS_FILE);
    let (profiles, lost) = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)
            .map_or_else(|_| (Vec::new(), true), |json| read_profiles(&json)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            loaded.writable = false;
            return add_notice(
                loaded,
                idioma::ajustes::ajustes_error_leer_mapeo(idioma, &error.to_string()),
            );
        }
    };
    loaded.theme.seat_profiles = profiles;
    if lost {
        let (notice, writable) = keep_damaged_copy(
            dir,
            &path,
            DAMAGED_MAPPINGS_PREFIX,
            ParteDanada::Mapeos,
            idioma,
        );
        loaded.writable = writable;
        if let Some(notice) = notice {
            add_notice(loaded, notice);
        }
    }
}

fn add_notice(loaded: &mut Loaded, notice: String) {
    loaded.notice = Some(match loaded.notice.take() {
        Some(shown) => format!("{shown}\n{notice}"),
        None => notice,
    });
}

fn parse_settings(bytes: &[u8]) -> serde_json::Result<ThemeAtmosphereStore> {
    // Una lista también se leería, pero nunca la escribió esta app.
    serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(bytes)?;
    serde_json::from_slice(bytes)
}

pub(crate) fn valid_settings(bytes: &[u8]) -> bool {
    parse_settings(bytes).is_ok() && damaged_part(bytes).is_none()
}

fn load_settings(dir: &Path) -> Loaded {
    let path = dir.join(SETTINGS_FILE);
    let default_idioma = Idioma::default();
    let defaults = |notice, writable| Loaded {
        theme: ThemeAtmosphereStore::default(),
        notice,
        writable,
    };
    // Había ajustes y no se pueden leer: quizá el usuario había apagado las portadas de internet.
    let unknown = |notice: String, writable| {
        let mut loaded = defaults(
            Some(idioma::ajustes::ajustes_con_portadas_apagadas(default_idioma, &notice)),
            writable,
        );
        loaded.theme.fetch_store_covers = false;
        loaded
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // La sesión que apartó los dañados pudo cerrarse sin llegar a guardar otros.
            return if has_damaged_copy(dir) {
                unknown(
                    idioma::ajustes::AJUSTES_ANTERIORES_DANADOS
                        .get(default_idioma)
                        .to_owned(),
                    true,
                )
            } else {
                defaults(None, true)
            };
        }
        Err(error) => {
            return unknown(
                idioma::ajustes::ajustes_error_leer(default_idioma, &error.to_string()),
                false,
            );
        }
    };
    let parsed = parse_settings(&bytes);
    if let Ok(mut theme) = parsed {
        theme.intensity_pct = theme.intensity_pct.min(100);
        let idioma = theme.idioma;
        let (notice, writable) = match damaged_part(&bytes) {
            Some(part) => keep_damaged_copy(dir, &path, DAMAGED_PREFIX, part, idioma),
            None => (None, true),
        };
        return Loaded {
            theme,
            notice,
            writable,
        };
    }

    let aside = damaged_name(DAMAGED_PREFIX);
    match fs::rename(&path, dir.join(&aside)).map(|()| make_private(&dir.join(&aside))) {
        Ok(()) => unknown(
            idioma::ajustes::ajustes_danados_apartados(default_idioma, &aside),
            true,
        ),
        Err(error) => unknown(
            idioma::ajustes::ajustes_danados_no_apartados(default_idioma, &error.to_string()),
            false,
        ),
    }
}

const DAMAGED_PREFIX: &str = "ajustes.danado-";
const DAMAGED_MAPPINGS_PREFIX: &str = "mapeos.danado-";

fn has_damaged_copy(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|entry| entry.file_name().to_string_lossy().starts_with(DAMAGED_PREFIX))
    })
}

fn damaged_name(prefix: &str) -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{prefix}{stamp}.json")
}

/// De qué parte de los ajustes hubo que descartar algo al leerlos.
fn damaged_part(bytes: &[u8]) -> Option<ParteDanada> {
    let json = serde_json::from_slice::<serde_json::Value>(bytes).ok()?;
    let mappings = json.get("seat_profiles").is_some_and(|saved| read_profiles(saved).1);
    let folders = json.get("local_folders").is_some_and(|saved| crate::locales::leer(saved).1);
    match (mappings, folders) {
        (true, true) => Some(ParteDanada::Ambos),
        (true, false) => Some(ParteDanada::Mapeos),
        (false, true) => Some(ParteDanada::Locales),
        (false, false) => None,
    }
}

/// Guarda el original antes de que el próximo cambio lo pise. Sin copia, no se escribe encima.
fn keep_damaged_copy(
    dir: &Path,
    path: &Path,
    prefix: &str,
    part: ParteDanada,
    idioma: Idioma,
) -> (Option<String>, bool) {
    let aside = damaged_name(prefix);
    let copied = fs::File::open(path).and_then(|mut from| {
        let mut to = create_private(&dir.join(&aside))?;
        io::copy(&mut from, &mut to)?;
        to.sync_all()
    });
    match copied {
        Ok(_) => (
            Some(idioma::ajustes::ajustes_parte_danada_apartada(idioma, part, &aside)),
            true,
        ),
        Err(error) => (
            Some(idioma::ajustes::ajustes_parte_danada_no_copiada(
                idioma,
                part,
                &error.to_string(),
            )),
            false,
        ),
    }
}

/// Crea un archivo que solo lee y escribe este usuario. En Windows eso ya lo da la carpeta de datos,
/// de la que hereda sus permisos. `create_new` no pisa otro archivo ni sigue un enlace.
fn create_private(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

/// Igual para uno que ya existía, quizá de una versión que no lo protegía.
#[cfg_attr(not(unix), allow(unused_variables))]
fn make_private(path: &Path) {
    #[cfg(unix)]
    if let Err(error) =
        fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600))
    {
        eprintln!("No se pudo proteger {}: {error}", path.display());
    }
}

/// Distinto en cada llamada, también entre procesos.
fn unique_suffix() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{nanos}-{next}", std::process::id())
}

pub fn save(dir: &Path, theme: &ThemeAtmosphereStore) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    // Los ajustes ya llevan el mapeo: que falle su copia no impide guardarlos, solo se avisa.
    let copied = save_mappings(dir, &theme.seat_profiles);
    write_whole(dir, SETTINGS_FILE, &serde_json::to_vec_pretty(theme)?)?;
    copied
}

/// Pone al día la copia del mapeo. No hace nada si ya dice lo mismo, o si nunca hubo mapeo.
fn save_mappings(dir: &Path, profiles: &[SeatProfile]) -> io::Result<()> {
    let saved = match fs::read(dir.join(MAPPINGS_FILE)) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes).ok(),
        Err(error) if error.kind() == io::ErrorKind::NotFound && profiles.is_empty() => {
            return Ok(());
        }
        Err(_) => None,
    };
    let current = serde_json::to_value(profiles)?;
    if saved.as_ref() == Some(&current) {
        return Ok(());
    }
    write_whole(dir, MAPPINGS_FILE, &serde_json::to_vec_pretty(&current)?)
}

/// Escribe en un archivo temporal y lo renombra: nunca queda un archivo a medias.
fn write_whole(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let temp = dir.join(format!("{name}.{}.tmp", unique_suffix()));
    let mut file = create_private(&temp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, dir.join(name))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Guarda en otro hilo y junta los cambios seguidos, como al arrastrar la intensidad.
#[derive(Clone)]
pub struct SettingsWriter {
    tx: Sender<(ThemeAtmosphereStore, Option<Ack>)>,
}

impl SettingsWriter {
    /// Devuelve también el canal por el que llegan los errores al guardar, salvo los de `flush`.
    pub fn start(dir: PathBuf) -> (Self, Receiver<String>) {
        let (tx, rx) = flume::unbounded::<(ThemeAtmosphereStore, Option<Ack>)>();
        let (error_tx, error_rx) = flume::unbounded();
        thread::Builder::new()
            .name("tessel-settings".to_owned())
            .spawn(move || {
                let mut saved = None;
                while let Ok((mut theme, ack)) = rx.recv() {
                    let mut acks = Vec::from_iter(ack);
                    for (newer, ack) in rx.try_iter() {
                        theme = newer;
                        acks.extend(ack);
                    }
                    let result = if saved.as_ref() == Some(&theme) {
                        Ok(())
                    } else {
                        // Si falla a medias, lo que hay en disco ya no es lo último que se guardó.
                        saved = None;
                        save(&dir, &theme)
                            .map(|()| saved = Some(theme.clone()))
                            .map_err(|error| {
                                idioma::ajustes::ajustes_error_guardar(
                                    theme.idioma,
                                    &error.to_string(),
                                )
                            })
                    };
                    if let (Err(error), true) = (&result, acks.is_empty()) {
                        let _ = error_tx.send(error.clone());
                    }
                    for ack in acks {
                        let _ = ack.send(result.clone());
                    }
                }
            })
            .expect("settings writer must start");
        (Self { tx }, error_rx)
    }

    pub fn save(&self, theme: ThemeAtmosphereStore) {
        let _ = self.tx.send((theme, None));
    }

    /// Guarda y espera a que esté en disco. Se usa al cerrar. Tardar demasiado también es un error.
    pub fn flush(&self, theme: ThemeAtmosphereStore) -> Result<(), String> {
        let idioma = theme.idioma;
        let (ack, done) = flume::bounded(1);
        self.tx
            .send((theme, Some(ack)))
            .map_err(|_| idioma::ajustes::GUARDADO_DETENIDO.get(idioma).to_owned())?;
        done.recv_timeout(FLUSH_TIMEOUT)
            .unwrap_or_else(|_| Err(idioma::ajustes::DISCO_NO_RESPONDE.get(idioma).to_owned()))
    }
}

/// Aviso que detiene el cierre, o `None` si se puede cerrar: todo quedó guardado, o el usuario
/// insiste con el aviso (`shown`) todavía a la vista.
pub fn closing_notice(
    flushed: Result<(), String>,
    shown: Option<&str>,
    idioma: Idioma,
) -> Option<String> {
    let notice = idioma::ajustes::ajustes_aviso_cierre(idioma, &flushed.err()?);
    // El idioma pudo cambiar con el aviso a la vista.
    let tail = idioma::ajustes::CIERRA_OTRA_VEZ;
    let insists = shown.is_some_and(|shown| shown.ends_with(tail.en) || shown.ends_with(tail.es));
    (!insists).then_some(notice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ambientes::{AmbienteId, Catalogo};
    use crate::state::{CardWidth, CollectionStyle, DockStyle, OnLaunch, SeatProfile};
    use crate::teso::{modelo::ANIMALES, Teso};

    fn custom() -> ThemeAtmosphereStore {
        ThemeAtmosphereStore {
            idioma: Idioma::Es,
            dark_mode: false,
            couch_mode: true,
            deck_view: false,
            collection_style: CollectionStyle::Tarjeta,
            dock_style: DockStyle::Libro,
            card_width: CardWidth::Delgado,
            on_launch: OnLaunch::Minimize,
            atmosphere: AmbienteId::AURORA_BOREAL,
            intensity_pct: 73,
            retro_lines_pct: 36,
            animated_background: true,
            reduce_motion: true,
            fetch_store_covers: false,
            local_notice_accepted: true,
            local_folders: vec![std::env::temp_dir().to_str().unwrap().to_owned()],
            // Un animal que no se ofrece: lo guardado no se pierde.
            teso: ANIMALES[3].clone(),
            seat_profiles: vec![
                SeatProfile::default(),
                SeatProfile {
                    pad: [("X".to_owned(), "Confirmar".to_owned())].into(),
                    keyboard: [("W".to_owned(), "Saltar".to_owned())].into(),
                },
            ],
        }
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn settings_survive_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("datos");
        let first = load(&dir);
        assert_eq!(first.theme, ThemeAtmosphereStore::default());
        assert!(first.notice.is_none() && first.writable);

        save(&dir, &ThemeAtmosphereStore::default()).unwrap();
        save(&dir, &custom()).unwrap();
        assert_eq!(load(&dir).theme, custom());
        assert_eq!(files(&dir), [SETTINGS_FILE, MAPPINGS_FILE]);
    }

    #[test]
    fn simultaneous_saves_leave_one_complete_file() {
        let dir = tempfile::tempdir().unwrap();
        thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    // Windows puede negar un renombrado que coincide con otro.
                    let _ = save(dir.path(), &custom());
                });
            }
        });
        assert_eq!(load(dir.path()).theme, custom());
        assert_eq!(files(dir.path()), [SETTINGS_FILE, MAPPINGS_FILE]);
    }

    #[test]
    fn a_failed_copy_of_the_mappings_does_not_lose_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        // Una carpeta con ese nombre no se puede reemplazar por un archivo.
        fs::create_dir_all(dir.path().join(MAPPINGS_FILE).join("dentro")).unwrap();
        assert!(custom() != ThemeAtmosphereStore::default() && !custom().fetch_store_covers);
        assert!(save(dir.path(), &custom()).is_err());
        assert_eq!(load(dir.path()).theme, custom());
    }

    #[test]
    fn going_back_to_what_was_saved_after_a_failure_writes_it_again() {
        let dir = tempfile::tempdir().unwrap();
        let (writer, _errors) = SettingsWriter::start(dir.path().to_path_buf());
        let first = custom();
        writer.flush(first.clone()).unwrap();
        // Los ajustes no se pueden escribir, pero la copia del mapeo sí.
        let settings = dir.path().join(SETTINGS_FILE);
        fs::remove_file(&settings).unwrap();
        fs::create_dir_all(settings.join("dentro")).unwrap();
        let second = ThemeAtmosphereStore { seat_profiles: vec![SeatProfile::default()], ..custom() };
        assert!(writer.flush(second).is_err());
        fs::remove_dir_all(&settings).unwrap();
        writer.flush(first.clone()).unwrap();
        assert_eq!(load(dir.path()).theme, first);
        let copy = fs::read(dir.path().join(MAPPINGS_FILE)).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&copy).unwrap(),
            serde_json::to_value(&first.seat_profiles).unwrap()
        );
    }

    #[cfg(unix)]
    #[test]
    fn settings_are_private_to_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &custom()).unwrap();
        let all_private = |expected: usize| {
            let names = files(dir.path());
            assert_eq!(names.len(), expected, "{names:?}");
            for name in names {
                let mode = fs::metadata(dir.path().join(&name)).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o600, "{name}");
            }
        };
        all_private(2);
        // También lo que se aparta: un mapeo dañado y unos ajustes que una versión vieja dejó
        // abiertos a todos.
        let path = dir.path().join(SETTINGS_FILE);
        let mut json = serde_json::to_value(custom()).unwrap();
        json["seat_profiles"][0] = "roto".into();
        fs::write(&path, json.to_string()).unwrap();
        assert!(load(dir.path()).notice.is_some());
        all_private(3);
        fs::write(&path, "{").unwrap();
        fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).unwrap();
        assert!(load(dir.path()).notice.is_some());
        all_private(3);
    }

    /// Lo que deja una versión de antes del mapeo al abrir y cerrar: los mismos ajustes, sin él.
    fn rewrite_like_an_older_version(dir: &Path) {
        let path = dir.join(SETTINGS_FILE);
        let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        json.as_object_mut().unwrap().remove("seat_profiles").unwrap();
        fs::write(path, json.to_string()).unwrap();
    }

    #[test]
    fn an_older_version_does_not_erase_the_mappings() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &custom()).unwrap();
        // Dos veces: recuperar no gasta la copia.
        for _ in 0..2 {
            rewrite_like_an_older_version(dir.path());
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable);
            assert_eq!(loaded.theme, custom());
            save(dir.path(), &loaded.theme).unwrap();
        }
        // Quitar el mapeo a propósito también se recuerda.
        let cleared = ThemeAtmosphereStore { seat_profiles: Vec::new(), ..custom() };
        save(dir.path(), &cleared).unwrap();
        rewrite_like_an_older_version(dir.path());
        assert_eq!(load(dir.path()).theme, cleared);
    }

    #[test]
    fn the_copy_of_the_mappings_is_used_only_when_it_is_needed() {
        let good = r#"[{"pad":{"X":"Confirmar"}}]"#;
        let own = r#"{"seat_profiles":[{"pad":{"Y":"Saltar"}}]}"#;
        // (caso, ajustes, copia, botón que queda cambiado, se avisa y se aparta la copia)
        let cases = [
            ("normal", Some("{}"), Some(good), Some("X"), false),
            ("sin copia", Some("{}"), None, None, false),
            ("copia vacía", Some("{}"), Some("[]"), None, false),
            ("sin ajustes", None, Some(good), Some("X"), false),
            ("los ajustes traen el suyo", Some(own), Some(good), Some("Y"), false),
            ("vacío a propósito", Some(r#"{"seat_profiles":[]}"#), Some(good), None, false),
            ("copia dañada que no hace falta", Some(own), Some("{"), Some("Y"), false),
            ("copia cortada", Some("{}"), Some(&good[..good.len() - 1]), None, true),
            ("copia de cero bytes", Some("{}"), Some(""), None, true),
            ("no es una lista", Some("{}"), Some(r#"{"X":"Confirmar"}"#), None, true),
            ("dañada en parte", Some("{}"), Some(r#"[{"pad":{"X":"Confirmar","Y":7}}]"#), Some("X"), true),
        ];
        for (name, settings, copy, button, damaged) in cases {
            let dir = tempfile::tempdir().unwrap();
            for (file, text) in [(SETTINGS_FILE, settings), (MAPPINGS_FILE, copy)] {
                if let Some(text) = text {
                    fs::write(dir.path().join(file), text).unwrap();
                }
            }
            let loaded = load(dir.path());
            assert!(loaded.writable, "{name}");
            let pad = loaded.theme.seat_profile(0).pad;
            assert_eq!(pad.keys().map(String::as_str).collect::<Vec<_>>(), Vec::from_iter(button), "{name}");
            assert_eq!(loaded.notice.is_some(), damaged, "{name}");
            let aside: Vec<_> = files(dir.path())
                .into_iter()
                .filter(|file| file.starts_with(DAMAGED_MAPPINGS_PREFIX))
                .collect();
            assert_eq!(aside.len(), usize::from(damaged), "{name}");
            // Lo dañado se conserva entero aunque después se guarde encima.
            save(dir.path(), &loaded.theme).unwrap();
            if let [aside] = &aside[..] {
                assert!(loaded.notice.unwrap().contains(aside), "{name}");
                assert_eq!(fs::read_to_string(dir.path().join(aside)).unwrap(), copy.unwrap());
            }
            assert_eq!(load(dir.path()).theme, loaded.theme, "{name}");
        }
        // Unos ajustes dañados no se llevan el mapeo.
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), &custom()).unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), "{").unwrap();
        assert_eq!(load(dir.path()).theme.seat_profiles, custom().seat_profiles);
        // Si la copia no se puede leer, no se escribe encima.
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(MAPPINGS_FILE)).unwrap();
        let loaded = load(dir.path());
        assert!(!loaded.writable && loaded.notice.is_some());
    }

    #[test]
    fn missing_fields_use_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(SETTINGS_FILE),
            r#"{"dark_mode":false,"intensity_pct":250}"#,
        )
        .unwrap();
        let loaded = load(dir.path());
        assert!(loaded.notice.is_none());
        assert_eq!(
            loaded.theme,
            ThemeAtmosphereStore {
                dark_mode: false,
                intensity_pct: 100,
                ..Default::default()
            }
        );
    }

    #[test]
    fn settings_from_before_the_board_styles_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(SETTINGS_FILE),
            r#"{"dark_mode":false,"couch_mode":true,"deck_view":false,"collection_style":"Tarjeta",
                "atmosphere":"Estandar","intensity_pct":73,"static_mode":true,"fetch_store_covers":false}"#,
        )
        .unwrap();
        let loaded = load(dir.path());
        assert!(loaded.notice.is_none() && loaded.writable);
        assert_eq!(
            loaded.theme,
            ThemeAtmosphereStore {
                idioma: Idioma::En,
                dock_style: DockStyle::Mesa,
                card_width: CardWidth::Ancho,
                on_launch: OnLaunch::Hide,
                atmosphere: AmbienteId::ESTANDAR,
                retro_lines_pct: 15,
                animated_background: false,
                local_notice_accepted: false,
                local_folders: Vec::new(),
                teso: Teso::default(),
                seat_profiles: Vec::new(),
                ..custom()
            }
        );
    }

    #[test]
    fn every_saved_atmosphere_keeps_its_meaning() {
        let dir = tempfile::tempdir().unwrap();
        // Así los escribían las versiones anteriores.
        let old = [
            "Estandar", "RetroTv", "Solarpunk", "Cyberpunk", "Anime", "Vaporwave", "FosforoVerde",
            "HoraDorada", "PlanoTecnico", "Serigrafia", "AuroraBoreal", "Celuloide",
            "ConsolaPortatil", "TintaJaponesa",
        ];
        let catalog = Catalogo::de_fabrica();
        assert_eq!(catalog.ambientes.len(), old.len());
        for (name, atmosphere) in old.into_iter().zip(&catalog.ambientes) {
            let json = format!(r#"{{"dark_mode":false,"atmosphere":"{name}","intensity_pct":7}}"#);
            fs::write(dir.path().join(SETTINGS_FILE), json).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable);
            assert_eq!(loaded.theme.intensity_pct, 7);
            assert_eq!(&loaded.theme.atmosphere, atmosphere.id());
            assert!(catalog.aviso_si_falta(&loaded.theme.atmosphere, Idioma::Es).is_none());
            save(dir.path(), &loaded.theme).unwrap();
            let json = fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
            assert!(json.contains(&format!(r#""atmosphere": "{name}""#)), "{json}");
        }
    }

    #[test]
    fn a_missing_atmosphere_is_kept_and_a_broken_one_uses_the_default() {
        let dir = tempfile::tempdir().unwrap();
        for (saved, expected) in [
            (r#""mi-tema""#, "mi-tema"),
            (r#""../fuera""#, "RetroTv"),
            (r#""""#, "RetroTv"),
            ("7", "RetroTv"),
            ("null", "RetroTv"),
        ] {
            let json = format!(r#"{{"atmosphere":{saved},"intensity_pct":7}}"#);
            fs::write(dir.path().join(SETTINGS_FILE), json).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable);
            assert_eq!(loaded.theme.atmosphere.as_str(), expected);
            assert_eq!(loaded.theme.intensity_pct, 7);
        }
    }

    #[test]
    fn the_old_static_mode_becomes_reduced_motion() {
        let dir = tempfile::tempdir().unwrap();
        for was_static in [true, false] {
            fs::write(
                dir.path().join(SETTINGS_FILE),
                format!(r#"{{"intensity_pct":73,"static_mode":{was_static}}}"#),
            )
            .unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable);
            assert_eq!(loaded.theme.intensity_pct, 73);
            assert_eq!(loaded.theme.reduce_motion, was_static);
            assert!(!loaded.theme.animated_background);

            // Al guardar queda solo el nombre nuevo y se vuelve a leer igual.
            save(dir.path(), &loaded.theme).unwrap();
            let json = fs::read_to_string(dir.path().join(SETTINGS_FILE)).unwrap();
            assert!(json.contains("reduce_motion") && !json.contains("static_mode"));
            assert_eq!(load(dir.path()).theme, loaded.theme);
        }
    }

    #[test]
    fn a_damaged_teso_falls_back_without_losing_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let good = custom().teso.codigo();
        let cut = format!("\"{}\"", &good[..good.len() - 1]);
        for teso in [cut.as_str(), r#""TESO-""#, r#""<svg/>""#, "7", "null", "[1,2]"] {
            let mut json = serde_json::to_value(custom()).unwrap();
            assert_eq!(json["teso"], good.as_str());
            json["teso"] = serde_json::from_str(teso).unwrap();
            fs::write(dir.path().join(SETTINGS_FILE), json.to_string()).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable, "{teso}");
            assert_eq!(
                loaded.theme,
                ThemeAtmosphereStore {
                    teso: Teso::default(),
                    ..custom()
                }
            );
        }
    }

    #[test]
    fn unknown_values_do_not_lose_the_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        for style in [r#""Hexagonal""#, "7", "null"] {
            let mut json = serde_json::to_value(custom()).unwrap();
            json["dock_style"] = serde_json::from_str(style).unwrap();
            json["retro_lines_pct"] = 999.into();
            fs::write(dir.path().join(SETTINGS_FILE), json.to_string()).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none());
            assert_eq!(
                loaded.theme,
                ThemeAtmosphereStore {
                    dock_style: DockStyle::Mesa,
                    retro_lines_pct: 15,
                    ..custom()
                }
            );
        }
    }

    #[test]
    fn the_choice_for_opening_a_game_is_kept_and_an_odd_one_uses_the_default() {
        let dir = tempfile::tempdir().unwrap();
        for on_launch in OnLaunch::ALL {
            let chosen = ThemeAtmosphereStore { on_launch, ..custom() };
            save(dir.path(), &chosen).unwrap();
            assert_eq!(load(dir.path()).theme, chosen);
        }
        for odd in [r#""Cerrar""#, r#""""#, r#""hide""#, "7", "null", "[]"] {
            let mut json = serde_json::to_value(custom()).unwrap();
            json["on_launch"] = serde_json::from_str(odd).unwrap();
            fs::write(dir.path().join(SETTINGS_FILE), json.to_string()).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable, "{odd}");
            assert_eq!(loaded.theme, ThemeAtmosphereStore { on_launch: OnLaunch::Hide, ..custom() });
        }
        // Los ajustes de antes no lo traían.
        let mut json = serde_json::to_value(custom()).unwrap();
        json.as_object_mut().unwrap().remove("on_launch").unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), json.to_string()).unwrap();
        let loaded = load(dir.path());
        assert!(loaded.notice.is_none() && loaded.writable);
        assert_eq!(loaded.theme, ThemeAtmosphereStore { on_launch: OnLaunch::Hide, ..custom() });
    }

    #[test]
    fn a_damaged_mapping_keeps_the_rest_and_a_copy_of_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let mut json = serde_json::to_value(custom()).unwrap();
        json["seat_profiles"][0] = "roto".into();
        fs::write(dir.path().join(SETTINGS_FILE), json.to_string()).unwrap();
        let loaded = load(dir.path());
        assert!(loaded.writable);
        // El otro jugador conserva su mapeo y su lugar.
        assert_eq!(loaded.theme, custom());
        let names = files(dir.path());
        assert_eq!(names.len(), 2);
        let copy = names.iter().find(|name| *name != SETTINGS_FILE).unwrap();
        assert!(copy.starts_with("ajustes.danado-") && loaded.notice.unwrap().contains(copy));
        assert_eq!(fs::read_to_string(dir.path().join(copy)).unwrap(), json.to_string());

        // Ya guardado limpio, no vuelve a avisar.
        save(dir.path(), &loaded.theme).unwrap();
        assert!(load(dir.path()).notice.is_none());
        // Los ajustes, su copia dañada y la copia del mapeo.
        assert_eq!(files(dir.path()).len(), 3);
    }

    #[test]
    fn a_damaged_file_is_set_aside_with_a_notice() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), b"{\"dark_mode\":").unwrap();
        let loaded = load(dir.path());
        // No se sabe si las portadas de internet estaban apagadas: quedan apagadas y se dice.
        let safe = ThemeAtmosphereStore { fetch_store_covers: false, ..Default::default() };
        assert_eq!(loaded.theme, safe);
        assert!(loaded.writable);
        let names = files(dir.path());
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("ajustes.danado-"));
        let covers_off = idioma::ajustes::PORTADAS_APAGADAS.get(Idioma::default());
        let notice = loaded.notice.unwrap();
        assert!(notice.contains(&names[0]) && notice.contains(covers_off));
        // Si se cierra sin guardar, la próxima vez tampoco se encienden solas.
        let again = load(dir.path());
        assert!(again.writable && again.notice.unwrap().contains(covers_off));
        assert_eq!(again.theme, safe);
        assert_eq!(
            fs::read(dir.path().join(&names[0])).unwrap(),
            b"{\"dark_mode\":"
        );
        // Una vez guardados, vale lo que el usuario eligió.
        save(dir.path(), &ThemeAtmosphereStore::default()).unwrap();
        let chosen = load(dir.path());
        assert!(chosen.notice.is_none() && chosen.theme.fetch_store_covers);
    }

    #[test]
    fn settings_that_cannot_be_understood_keep_internet_covers_off() {
        let covers_off = idioma::ajustes::PORTADAS_APAGADAS.get(Idioma::default());
        let whole = serde_json::to_vec(&ThemeAtmosphereStore::default()).unwrap();
        let odd = br#"{"dark_mode":false,"fetch_store_covers":"no"}"#;
        for bytes in [&b""[..], b"null", b"[]", b"\xff\xfe", odd, &whole[..whole.len() - 1]] {
            let dir = tempfile::tempdir().unwrap();
            fs::write(dir.path().join(SETTINGS_FILE), bytes).unwrap();
            let loaded = load(dir.path());
            assert!(!loaded.theme.fetch_store_covers, "{bytes:?}");
            assert!(loaded.notice.unwrap().contains(covers_off));
        }
        // Tampoco si el archivo no se puede leer; y entonces no se pisa.
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(SETTINGS_FILE)).unwrap();
        let loaded = load(dir.path());
        assert!(!loaded.theme.fetch_store_covers && !loaded.writable);
        assert!(loaded.notice.unwrap().contains(covers_off));

        // Un archivo sano y viejo, de antes de ese ajuste, no pudo apagarlas.
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), "{}").unwrap();
        assert!(load(dir.path()).theme.fetch_store_covers);
    }

    #[test]
    fn closing_waits_for_the_last_change() {
        let dir = tempfile::tempdir().unwrap();
        let (writer, errors) = SettingsWriter::start(dir.path().to_path_buf());
        for intensity_pct in 0..60 {
            writer.save(ThemeAtmosphereStore {
                intensity_pct,
                ..Default::default()
            });
        }
        assert_eq!(writer.flush(custom()), Ok(()));
        assert_eq!(load(dir.path()).theme, custom());
        assert!(errors.is_empty());
    }

    #[test]
    fn save_errors_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("archivo");
        fs::write(&blocked, b"").unwrap();
        let (writer, errors) = SettingsWriter::start(blocked);
        // Al cerrar, el error llega a quien esperaba y no se repite por el otro canal.
        let error = writer.flush(custom()).unwrap_err();
        assert!(error.contains("No se pudieron guardar") && errors.is_empty());
        writer.save(custom());
        let error = errors.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(error.contains("No se pudieron guardar"));
    }

    #[test]
    fn closing_warns_once_when_settings_are_not_saved() {
        assert_eq!(closing_notice(Ok(()), None, Idioma::Es), None);
        let notice = closing_notice(Err("Falló".into()), Some("Otro aviso"), Idioma::Es).unwrap();
        assert!(notice.contains("Falló"));
        // Con el aviso a la vista, cerrar otra vez cierra. Si ya lo quitó, se avisa de nuevo.
        assert_eq!(closing_notice(Err("Falló".into()), Some(&notice), Idioma::Es), None);
        assert_eq!(closing_notice(Err("Falló".into()), Some(&notice), Idioma::En), None);
        assert!(closing_notice(Err("Falló".into()), None, Idioma::Es).is_some());
    }

    #[test]
    fn language_defaults_to_english_handles_unknown_values_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        // Archivo anterior sin el campo `idioma`: se lee completo y usa inglés.
        let mut legacy = serde_json::to_value(custom()).unwrap();
        legacy.as_object_mut().unwrap().remove("idioma").unwrap();
        fs::write(dir.path().join(SETTINGS_FILE), legacy.to_string()).unwrap();
        let loaded = load(dir.path());
        assert!(loaded.notice.is_none() && loaded.writable);
        assert_eq!(loaded.theme.idioma, Idioma::En);
        assert_eq!(loaded.theme.intensity_pct, custom().intensity_pct);
        assert_eq!(loaded.theme.atmosphere, custom().atmosphere);
        assert_eq!(loaded.theme.card_width, custom().card_width);

        // Valor desconocido en `idioma`: vuelve a inglés sin perder los demás ajustes.
        for bad in [
            serde_json::json!("Fr"),
            serde_json::json!("pt-BR"),
            serde_json::json!(42),
            serde_json::json!(null),
        ] {
            let mut raw = serde_json::to_value(custom()).unwrap();
            raw["idioma"] = bad.clone();
            fs::write(dir.path().join(SETTINGS_FILE), raw.to_string()).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable, "{bad}");
            assert_eq!(loaded.theme.idioma, Idioma::En, "{bad}");
            assert_eq!(loaded.theme.intensity_pct, custom().intensity_pct, "{bad}");
        }

        // Cada idioma se guarda y se vuelve a leer igual.
        for idioma in Idioma::ALL {
            let theme = ThemeAtmosphereStore { idioma, ..custom() };
            save(dir.path(), &theme).unwrap();
            let loaded = load(dir.path());
            assert!(loaded.notice.is_none() && loaded.writable, "{idioma:?}");
            assert_eq!(loaded.theme, theme, "{idioma:?}");
        }
    }
}
