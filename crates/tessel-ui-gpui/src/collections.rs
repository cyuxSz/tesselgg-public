//! Archivo de las colecciones guardadas. Vive en la carpeta de datos de la sesión, también en el
//! modo portátil; las versiones anteriores lo escribían siempre en la del usuario.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use tessel_core::safe_store::write_atomic_with;

use crate::views::filters::SmartCollection;

const FILE: &str = "smart_collections.json";

pub struct Collections {
    /// Las que había al abrir la app.
    pub saved: Vec<SmartCollection>,
    pub notice: Option<String>,
    /// Dónde se guardan, o por qué no se puede.
    target: Result<PathBuf, String>,
}

impl Collections {
    pub fn save(&self, collections: &[SmartCollection]) -> Result<(), String> {
        let file = self.target.as_ref().map_err(Clone::clone)?;
        let json = serde_json::to_vec_pretty(collections).map_err(|error| error.to_string())?;
        write_atomic_with(file, |out| Ok(out.write_all(&json)?)).map_err(|error| format!("{error:#}"))
    }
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
pub fn open(data_dir: Option<&Path>, previous: Option<&Path>) -> Collections {
    let Some(data_dir) = data_dir else {
        return Collections {
            saved: Vec::new(),
            notice: None,
            target: Err("esta sesión es temporal y se perderían al cerrar".to_owned()),
        };
    };
    let file = data_dir.join(FILE);
    let ready = |saved, notice| Collections { saved, notice, target: Ok(file.clone()) };
    match read(&file) {
        Found::Some(saved) => ready(saved, None),
        Found::Missing => match previous.filter(|previous| **previous != *file) {
            Some(previous) => adopt(previous, ready),
            None => ready(Vec::new(), None),
        },
        Found::Damaged => {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
            let aside = format!("smart_collections.danado-{stamp}.json");
            match fs::rename(&file, data_dir.join(&aside)) {
                Ok(()) => {
                    // Un archivo vacío deja claro que aquí ya hubo colecciones: no se traen otras.
                    let empty = ready(Vec::new(), None);
                    let _ = empty.save(&[]);
                    let notice = format!("Las colecciones estaban dañadas. Se apartaron en «{aside}».");
                    ready(Vec::new(), Some(notice))
                }
                Err(error) => blocked(format!("están dañadas y no se pudieron apartar: {error}")),
            }
        }
        Found::Unreadable(error) => blocked(format!("no se pueden leer: {error}")),
    }
}

/// Guardar pisaría colecciones que siguen ahí.
fn blocked(why: String) -> Collections {
    Collections {
        saved: Vec::new(),
        notice: Some(format!("Las colecciones {why}. No se guardarán cambios en esta sesión.")),
        target: Err(format!("las que ya había {why}")),
    }
}

fn adopt(
    previous: &Path,
    ready: impl Fn(Vec<SmartCollection>, Option<String>) -> Collections,
) -> Collections {
    let place = previous.display();
    match read(previous) {
        Found::Missing => ready(Vec::new(), None),
        Found::Some(saved) if saved.is_empty() => ready(saved, None),
        Found::Some(saved) => {
            let copied = ready(saved, None);
            let notice = match copied.save(&copied.saved) {
                Ok(()) => format!(
                    "Se copiaron a esta carpeta de datos {} colecciones que estaban en «{place}». \
                     Las originales siguen ahí.",
                    copied.saved.len()
                ),
                Err(error) => format!(
                    "Las colecciones siguen en «{place}»: no se pudieron copiar a esta carpeta de \
                     datos: {error}"
                ),
            };
            Collections { notice: Some(notice), ..copied }
        }
        Found::Damaged => ready(
            Vec::new(),
            Some(format!("Las colecciones de «{place}» están dañadas y no se copiaron.")),
        ),
        Found::Unreadable(error) => ready(
            Vec::new(),
            Some(format!("Las colecciones de «{place}» no se pudieron leer: {error}")),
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

    /// Carpeta de datos y archivo de la versión anterior, los dos por crear.
    fn places() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (data, previous) = (dir.path().join("portable"), dir.path().join("usuario").join(FILE));
        fs::create_dir_all(previous.parent().unwrap()).unwrap();
        (dir, data, previous)
    }

    fn write(file: &Path, collections: &[SmartCollection]) -> Vec<u8> {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, serde_json::to_vec(collections).unwrap()).unwrap();
        fs::read(file).unwrap()
    }

    #[test]
    fn collections_live_in_the_data_folder() {
        let (_dir, data, previous) = places();
        let first = open(Some(&data), Some(&previous));
        assert!(first.saved.is_empty() && first.notice.is_none());
        let mine = some(&["Uno", "Dos"]);
        first.save(&mine).unwrap();
        assert!(!previous.exists());
        let again = open(Some(&data), Some(&previous));
        assert!(again.saved == mine && again.notice.is_none());
    }

    #[test]
    fn earlier_collections_are_copied_once_and_announced() {
        let (_dir, data, previous) = places();
        let old = some(&["Vieja"]);
        let raw = write(&previous, &old);
        let first = open(Some(&data), Some(&previous));
        assert_eq!(first.saved, old);
        assert!(first.notice.unwrap().contains(&previous.display().to_string()));
        assert_eq!(fs::read(&previous).unwrap(), raw);

        // Ya copiadas mandan las de aquí, aunque el usuario las borre todas.
        let again = open(Some(&data), Some(&previous));
        assert!(again.saved == old && again.notice.is_none());
        again.save(&[]).unwrap();
        assert!(open(Some(&data), Some(&previous)).saved.is_empty());
        assert_eq!(fs::read(&previous).unwrap(), raw);
    }

    #[test]
    fn collections_in_both_places_are_never_mixed() {
        let (_dir, data, previous) = places();
        let mine = some(&["Mía"]);
        write(&data.join(FILE), &mine);
        let raw = write(&previous, &some(&["Otra"]));
        assert_eq!(open(Some(&data), Some(&previous)).saved, mine);
        assert_eq!(fs::read(&previous).unwrap(), raw);
        // Sin modo portátil son el mismo archivo.
        let same = data.join(FILE);
        let opened = open(Some(&data), Some(&same));
        assert!(opened.saved == mine && opened.notice.is_none());
    }

    #[test]
    fn damaged_collections_are_set_aside_not_overwritten() {
        for bad in [&b""[..], b"[{\"id\":", b"{}", b"\xff"] {
            let (_dir, data, previous) = places();
            write(&previous, &some(&["Otra"]));
            fs::create_dir_all(&data).unwrap();
            fs::write(data.join(FILE), bad).unwrap();
            let opened = open(Some(&data), Some(&previous));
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
        let opened = open(Some(&data), Some(&previous));
        assert!(opened.saved.is_empty() && opened.notice.is_some());
        assert_eq!(fs::read(&previous).unwrap(), b"roto");
    }

    #[test]
    fn a_failed_save_is_an_error() {
        assert!(open(None, None).save(&some(&["A"])).is_err());
        // Una carpeta donde va el archivo: ni se lee ni se pisa.
        let (_dir, data, _) = places();
        fs::create_dir_all(data.join(FILE)).unwrap();
        let opened = open(Some(&data), None);
        assert!(opened.notice.is_some() && opened.save(&some(&["A"])).is_err());
        assert!(data.join(FILE).is_dir());
        // Una carpeta de datos que no se puede crear.
        let (dir, ..) = places();
        let blocked = dir.path().join("archivo");
        fs::write(&blocked, b"").unwrap();
        assert!(open(Some(&blocked), None).save(&some(&["A"])).is_err());
    }
}
