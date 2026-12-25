//! Archivo de las colecciones guardadas. Vive en la carpeta de datos de la sesión, también en el
//! modo portátil; las versiones anteriores lo escribían siempre en la del usuario.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tessel_core::safe_store::{lock_file, write_atomic_with};

use crate::idioma::{self, Idioma};
use crate::views::filters::SmartCollection;

const FILE: &str = "smart_collections.json";
/// Lo tiene quien esté leyendo por primera vez, copiando, apartando o guardando: otra ventana de la
/// app no puede hacerlo a la vez.
const LOCK: &str = "smart_collections.lock";
const LOCK_WAIT: Duration = Duration::from_secs(2);
const DAMAGED: &str = "smart_collections.danado-";

pub struct Collections {
    /// Las que había al abrir la app.
    pub saved: Vec<SmartCollection>,
    pub notice: Option<String>,
    /// Dónde se guardan, o por qué no se puede.
    target: Result<PathBuf, String>,
}

impl Collections {
    /// Aplica un cambio a la lista que hay ahora en el disco, que otra ventana pudo cambiar, y
    /// devuelve cómo quedó. `known` es la que tiene quien llama: solo cuenta si no hay ninguna.
    pub fn update(
        &self,
        known: &[SmartCollection],
        idioma: Idioma,
        change: impl FnOnce(&mut Vec<SmartCollection>),
    ) -> Result<Vec<SmartCollection>, String> {
        let file = self.target.as_ref().map_err(Clone::clone)?;
        let _turn = lock_file(&file.with_file_name(LOCK), LOCK_WAIT)
            .map_err(|error| idioma::errores::formatear_io(idioma, &error))?;
        let mut collections = match read(file) {
            Found::Some(saved) => saved,
            Found::Missing => known.to_vec(),
            Found::Damaged => {
                return Err(idioma::biblioteca::COL_GUARDADAS_DANADAS.get(idioma).to_owned());
            }
            Found::Unreadable(error) => {
                return Err(idioma::biblioteca::col_no_se_pueden_leer(idioma, &error));
            }
        };
        change(&mut collections);
        write(file, &collections, idioma)?;
        Ok(collections)
    }
}

/// Quien llama ya tiene el turno.
fn write(file: &Path, collections: &[SmartCollection], idioma: Idioma) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(collections).map_err(|error| error.to_string())?;
    write_atomic_with(file, |out| Ok(out.write_all(&json)?))
        .map_err(|error| idioma::errores::formatear_anyhow(idioma, &error))
}

/// Unas colecciones dañadas que se apartaron sin que después se guardara ninguna lista.
fn set_aside_before(data_dir: &Path) -> Option<String> {
    let names = fs::read_dir(data_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.file_name());
    names
        .filter_map(|name| name.into_string().ok())
        .filter(|name| name.starts_with(DAMAGED))
        .max()
}

/// Donde las guardaban las versiones anteriores.
pub fn previous_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").or_else(|| std::env::var_os("LOCALAPPDATA"))?;
    Some(PathBuf::from(base).join("TesselGG").join(FILE))
}

enum Found {
    Missing,
    Damaged,
    Unreadable(String),
    Some(Vec<SmartCollection>),
}

fn read(file: &Path) -> Found {
    match fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_or(Found::Damaged, Found::Some),
        Err(error) if error.kind() == ErrorKind::NotFound => Found::Missing,
        Err(error) => Found::Unreadable(error.to_string()),
    }
}

/// Lee las colecciones de `data_dir`. Si ahí nunca hubo y `previous` tiene, las copia y lo dice; el
/// original no se toca. Si hay en los dos sitios no se mezclan. Lo que no se entiende se aparta.
pub fn open(data_dir: Option<&Path>, previous: Option<&Path>, idioma: Idioma) -> Collections {
    let Some(data_dir) = data_dir else {
        return Collections {
            saved: Vec::new(),
            notice: None,
            target: Err(idioma::biblioteca::COL_SESION_TEMPORAL.get(idioma).to_owned()),
        };
    };
    let file = data_dir.join(FILE);
    let ready = |saved, notice| Collections { saved, notice, target: Ok(file.clone()) };
    let turn = lock_file(&data_dir.join(LOCK), LOCK_WAIT);
    match (read(&file), &turn) {
        (Found::Some(saved), _) => ready(saved, None),
        // Sin el turno, otra ventana puede estar guardando justo ahora.
        (Found::Missing | Found::Damaged, Err(error)) => blocked(
            idioma,
            idioma::biblioteca::col_motivo_no_abrir(
                idioma,
                &idioma::errores::formatear_io(idioma, error),
            ),
        ),
        (Found::Missing, Ok(_)) => match set_aside_before(data_dir) {
            // Aquí ya hubo colecciones: no se traen otras.
            Some(aside) => {
                let notice = idioma::biblioteca::col_siguen_apartadas(idioma, &aside);
                ready(Vec::new(), Some(with_empty_list(&file, notice, idioma)))
            }
            None => match previous.filter(|previous| **previous != *file) {
                Some(previous) => adopt(previous, &file, idioma, ready),
                None => ready(Vec::new(), None),
            },
        },
        (Found::Damaged, Ok(_)) => {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let aside = format!("{DAMAGED}{stamp}.json");
            match fs::rename(&file, data_dir.join(&aside)) {
                Ok(()) => {
                    let notice = idioma::biblioteca::col_se_apartaron(idioma, &aside);
                    ready(Vec::new(), Some(with_empty_list(&file, notice, idioma)))
                }
                Err(error) => blocked(
                    idioma,
                    idioma::biblioteca::col_motivo_no_apartar(idioma, &error.to_string()),
                ),
            }
        }
        (Found::Unreadable(error), _) => {
            blocked(idioma, idioma::biblioteca::col_motivo_no_leer(idioma, &error))
        }
    }
}

/// Un archivo vacío deja claro que aquí ya hubo colecciones. Si no se puede escribir, se dice.
fn with_empty_list(file: &Path, notice: String, idioma: Idioma) -> String {
    match write(file, &[], idioma) {
        Ok(()) => notice,
        Err(error) => idioma::biblioteca::col_tampoco_lista_nueva(idioma, &notice, &error),
    }
}

/// Guardar pisaría colecciones que siguen ahí.
fn blocked(idioma: Idioma, why: String) -> Collections {
    Collections {
        saved: Vec::new(),
        notice: Some(idioma::biblioteca::col_bloqueadas_aviso(idioma, &why)),
        target: Err(idioma::biblioteca::col_bloqueadas_destino(idioma, &why)),
    }
}

fn adopt(
    previous: &Path,
    file: &Path,
    idioma: Idioma,
    ready: impl Fn(Vec<SmartCollection>, Option<String>) -> Collections,
) -> Collections {
    let place = previous.display().to_string();
    match read(previous) {
        Found::Missing => ready(Vec::new(), None),
        Found::Some(saved) if saved.is_empty() => ready(saved, None),
        Found::Some(saved) => {
            let copied = ready(saved, None);
            let notice = match write(file, &copied.saved, idioma) {
                Ok(()) => idioma::biblioteca::col_copiadas(idioma, copied.saved.len(), &place),
                Err(error) => idioma::biblioteca::col_no_copiadas(idioma, &place, &error),
            };
            Collections { notice: Some(notice), ..copied }
        }
        Found::Damaged => ready(
            Vec::new(),
            Some(idioma::biblioteca::col_origen_danadas(idioma, &place)),
        ),
        Found::Unreadable(error) => ready(
            Vec::new(),
            Some(idioma::biblioteca::col_origen_no_leidas(idioma, &place, &error)),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::filters::FilterCriteria;

    fn some(names: &[&str]) -> Vec<SmartCollection> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| SmartCollection::new_auto((*name).to_owned(), FilterCriteria::default(), i))
            .collect()
    }

    impl Collections {
        fn save(&self, collections: &[SmartCollection]) -> Result<(), String> {
            self.update(&[], Idioma::Es, |all| *all = collections.to_vec()).map(drop)
        }
    }

    #[test]
    fn two_windows_keep_what_each_other_saved() {
        let (_dir, data, _) = places();
        let (one, two) = (open(Some(&data), None, Idioma::Es), open(Some(&data), None, Idioma::Es));
        let names = |all: &[SmartCollection]| all.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        let [a, b, c] = some(&["A", "B", "C"]).try_into().unwrap();
        let known = one.update(&[], Idioma::Es, |all| all.push(a.clone())).unwrap();
        // La segunda abrió antes de que existiera «A».
        assert_eq!(names(&two.update(&[], Idioma::Es, |all| all.push(b.clone())).unwrap()), ["A", "B"]);
        // La primera no conoce «B» y borra la suya.
        assert_eq!(names(&one.update(&known, Idioma::Es, |all| all.retain(|x| x.id != a.id)).unwrap()), ["B"]);
        assert_eq!(names(&open(Some(&data), None, Idioma::Es).saved), ["B"]);
        // Si el archivo desaparece, vale la lista de quien guarda.
        fs::remove_file(data.join(FILE)).unwrap();
        assert_eq!(names(&one.update(&[b], Idioma::Es, |all| all.push(c)).unwrap()), ["B", "C"]);
        // Si otro lo dañó, no se pisa.
        fs::write(data.join(FILE), b"roto").unwrap();
        assert!(two.update(&known, Idioma::Es, |_| {}).is_err());
        assert_eq!(fs::read(data.join(FILE)).unwrap(), b"roto");
    }

    /// Carpeta de datos y archivo de la versión anterior, los dos por crear.
    fn places() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (data, previous) = (dir.path().join("portable"), dir.path().join("usuario").join(FILE));
        fs::create_dir_all(previous.parent().unwrap()).unwrap();
        (dir, data, previous)
    }

    fn put(file: &Path, collections: &[SmartCollection]) -> Vec<u8> {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, serde_json::to_vec(collections).unwrap()).unwrap();
        fs::read(file).unwrap()
    }

    #[test]
    fn collections_live_in_the_data_folder() {
        let (_dir, data, previous) = places();
        let first = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(first.saved.is_empty() && first.notice.is_none());
        let mine = some(&["Uno", "Dos"]);
        first.save(&mine).unwrap();
        assert!(!previous.exists());
        let again = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(again.saved == mine && again.notice.is_none());
    }

    #[test]
    fn earlier_collections_are_copied_once_and_announced() {
        let (_dir, data, previous) = places();
        let old = some(&["Vieja"]);
        let raw = put(&previous, &old);
        let first = open(Some(&data), Some(&previous), Idioma::Es);
        assert_eq!(first.saved, old);
        assert!(first.notice.unwrap().contains(&previous.display().to_string()));
        assert_eq!(fs::read(&previous).unwrap(), raw);

        // Ya copiadas mandan las de aquí, aunque el usuario las borre todas.
        let again = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(again.saved == old && again.notice.is_none());
        again.save(&[]).unwrap();
        assert!(open(Some(&data), Some(&previous), Idioma::Es).saved.is_empty());
        assert_eq!(fs::read(&previous).unwrap(), raw);
    }

    #[test]
    fn collections_in_both_places_are_never_mixed() {
        let (_dir, data, previous) = places();
        let mine = some(&["Mía"]);
        put(&data.join(FILE), &mine);
        let raw = put(&previous, &some(&["Otra"]));
        assert_eq!(open(Some(&data), Some(&previous), Idioma::Es).saved, mine);
        assert_eq!(fs::read(&previous).unwrap(), raw);
        // Sin modo portátil son el mismo archivo.
        let same = data.join(FILE);
        let opened = open(Some(&data), Some(&same), Idioma::Es);
        assert!(opened.saved == mine && opened.notice.is_none());
    }

    #[test]
    fn damaged_collections_are_set_aside_not_overwritten() {
        for bad in [&b""[..], b"[{\"id\":", b"{}", b"\xff"] {
            let (_dir, data, previous) = places();
            put(&previous, &some(&["Otra"]));
            fs::create_dir_all(&data).unwrap();
            fs::write(data.join(FILE), bad).unwrap();
            let opened = open(Some(&data), Some(&previous), Idioma::Es);
            assert!(opened.saved.is_empty());
            let notice = opened.notice.as_deref().unwrap();
            opened.save(&some(&["Nueva"])).unwrap();
            let aside = fs::read_dir(&data)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path.to_string_lossy().contains("danado"))
                .unwrap();
            assert_eq!(fs::read(&aside).unwrap(), bad);
            assert!(notice.contains(aside.file_name().unwrap().to_str().unwrap()));
        }
        // Las dañadas del sitio anterior ni se copian ni se tocan.
        let (_dir, data, previous) = places();
        fs::write(&previous, b"roto").unwrap();
        let opened = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(opened.saved.is_empty() && opened.notice.is_some());
        assert_eq!(fs::read(&previous).unwrap(), b"roto");
    }

    #[test]
    fn another_window_in_the_middle_is_never_overwritten() {
        let (_dir, data, previous) = places();
        put(&previous, &some(&["Vieja"]));
        // Otra ventana está abriendo o guardando: ni se copia ni se aparta nada.
        let turn = lock_file(&data.join(LOCK), Duration::ZERO).unwrap();
        let waiting = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(waiting.saved.is_empty() && waiting.notice.is_some());
        assert!(waiting.save(&some(&["A"])).is_err() && !data.join(FILE).exists());
        drop(turn);
        // Ya se guardó la suya: es la que se abre.
        let mine = some(&["Mía"]);
        put(&data.join(FILE), &mine);
        let opened = open(Some(&data), Some(&previous), Idioma::Es);
        assert_eq!(opened.saved, mine);
        let _turn = lock_file(&data.join(LOCK), Duration::ZERO).unwrap();
        assert!(opened.save(&some(&["Tarde"])).is_err());
        assert_eq!(open(Some(&data), Some(&previous), Idioma::Es).saved, mine);
    }

    #[test]
    fn damaged_collections_are_remembered_even_without_a_new_list() {
        let (_dir, data, previous) = places();
        put(&previous, &some(&["Otra"]));
        // Se apartaron, pero no se llegó a guardar la lista vacía.
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join(format!("{DAMAGED}7.json")), b"roto").unwrap();
        let opened = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(opened.saved.is_empty() && opened.notice.unwrap().contains("danado-7"));
        let again = open(Some(&data), Some(&previous), Idioma::Es);
        assert!(again.saved.is_empty() && again.notice.is_none());
        // Si no se puede escribir, se dice.
        let notice = with_empty_list(
            &data.join(format!("{DAMAGED}7.json")).join(FILE),
            String::new(),
            Idioma::Es,
        );
        assert!(notice.contains("Tampoco se pudo"));
    }

    #[test]
    fn a_failed_save_is_an_error() {
        assert!(open(None, None, Idioma::Es).save(&some(&["A"])).is_err());
        // Una carpeta donde va el archivo: ni se lee ni se pisa.
        let (_dir, data, _) = places();
        fs::create_dir_all(data.join(FILE)).unwrap();
        let opened = open(Some(&data), None, Idioma::Es);
        assert!(opened.notice.is_some() && opened.save(&some(&["A"])).is_err());
        assert!(data.join(FILE).is_dir());
        // Una carpeta de datos que no se puede crear.
        let (dir, ..) = places();
        let blocked = dir.path().join("archivo");
        fs::write(&blocked, b"").unwrap();
        assert!(open(Some(&blocked), None, Idioma::Es).save(&some(&["A"])).is_err());
    }
}
