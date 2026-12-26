//! Los acomodos guardados, por juego y número de jugadores.

use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Layout, Monitor};
use crate::reason::Because;
use crate::safe_store::{DamagedFileNotice, copy_aside, load_toml, lock_file, save_toml};

/// Error tipado al leer o guardar acomodos de Vista dividida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitStoreError {
    TemporarySession,
    NewerFormat,
}

impl fmt::Display for SplitStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TemporarySession => {
                f.write_str("Esta sesión es temporal y se perdería al cerrar")
            }
            Self::NewerFormat => f.write_str("los guardó una versión más nueva de TesselGG"),
        }
    }
}

impl std::error::Error for SplitStoreError {}

/// Aviso tipado al leer los acomodos de Vista dividida.
#[derive(Debug)]
pub enum SplitOpenNotice {
    /// El archivo entero estaba dañado y se empieza sin ninguno.
    Damaged(DamagedFileNotice),
    /// Solo se dañaron unos acomodos: los demás siguen, y el archivo de antes se conserva entero.
    SomeDamaged(DamagedFileNotice),
    ReadFailed(anyhow::Error),
}

const FILE: &str = "split_layouts.toml";
const LOCK: &str = "split_layouts.lock";
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// Cuántos juegos de monitores se recuerdan para cada juego y número de jugadores.
const MAX_SETUPS: usize = 16;
/// Sube cada vez que el archivo guarda algo que esta versión no conoce, aunque sea un campo más: al
/// guardar se perdería.
const FORMAT: i64 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    format: i64,
    #[serde(default)]
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    game: String,
    layout: Layout,
}

/// De dónde salió un acomodo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// No había ninguno guardado: son partes iguales.
    Default,
    /// El guardado, sin cambios. También si ahora hay un monitor más o están en otro sitio.
    Saved,
    /// Se guardó con otros monitores y se ajustó a los de ahora. Hay que avisarlo. El guardado no se
    /// toca y vuelve cuando regresen los suyos.
    Adapted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fitted {
    pub layout: Layout,
    pub origin: Origin,
}

/// Los acomodos guardados en la carpeta de datos.
#[derive(Debug)]
pub struct SplitLayouts {
    /// `None` en una sesión temporal.
    file: Option<PathBuf>,
    saved: Saved,
}

impl fmt::Display for SplitOpenNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged(damaged) => damaged.fmt(f),
            Self::SomeDamaged(damaged) => {
                write!(f, "{damaged} Solo se perdieron los acomodos dañados; los demás siguen.")
            }
            Self::ReadFailed(error) => {
                write!(f, "No se pueden leer los acomodos de Vista dividida: {error:#}")
            }
        }
    }
}

impl SplitLayouts {
    /// Nunca falla: si no se puede leer empieza sin ninguno y devuelve el aviso. De un archivo dañado se
    /// guarda una copia y siguen los acomodos que sí se leen. Sin carpeta de datos nada se guarda.
    pub fn open(data_dir: Option<&Path>) -> (Self, Option<String>) {
        let (store, notice) = Self::open_typed(data_dir);
        (store, notice.map(|notice| notice.to_string()))
    }

    /// Igual que [`Self::open`], pero devuelve un aviso tipado para traducirlo en la interfaz.
    pub fn open_typed(data_dir: Option<&Path>) -> (Self, Option<SplitOpenNotice>) {
        let file = data_dir.map(|dir| dir.join(FILE));
        let (saved, notice) = match file.as_deref().filter(|file| file.exists()).map(read) {
            None => (Saved::default(), None),
            Some(Ok((saved, notice, _))) => (saved, notice),
            Some(Err(error)) => (Saved::default(), Some(SplitOpenNotice::ReadFailed(error))),
        };
        (Self { file, saved }, notice)
    }

    /// El acomodo de ese juego para los monitores de ahora: el guardado con esos mismos, el último
    /// guardado con otros, ya ajustado, o partes iguales. `None` sin monitores o con un número de
    /// jugadores que no vale.
    pub fn layout_for(&self, game: &str, players: u8, monitors: &[Monitor]) -> Option<Fitted> {
        let equal = Layout::equal(monitors, players)?;
        let own = || self.saved.entries.iter().filter(|entry| entry.is_of(game, players));
        let same = own().find(|entry| entry.layout.is_for(monitors));
        let Some(entry) = same.or_else(|| own().next()) else {
            return Some(Fitted { layout: equal, origin: Origin::Default });
        };
        let (layout, changed) = entry.layout.adapted_to(monitors)?;
        Some(Fitted { layout, origin: if changed { Origin::Adapted } else { Origin::Saved } })
    }

    /// Guarda el acomodo de ese juego para sus jugadores y sus monitores. No pisa el que se guardó con
    /// otros monitores ni lo que haya guardado otra ventana. Devuelve un aviso si el archivo estaba
    /// dañado.
    pub fn save(&mut self, game: &str, layout: &Layout) -> Result<Option<String>> {
        Ok(self.save_typed(game, layout)?.map(|notice| notice.to_string()))
    }

    /// Igual que [`Self::save`], con el aviso tipado.
    pub fn save_typed(&mut self, game: &str, layout: &Layout) -> Result<Option<SplitOpenNotice>> {
        let file = self.file.as_deref().because(SplitStoreError::TemporarySession)?;
        let (mut saved, notice, _turn) = read(file)?;
        let players = layout.players();
        let monitors: Vec<_> = layout.monitors().cloned().collect();
        saved.entries.retain(|entry| !(entry.is_of(game, players) && entry.layout.is_for(&monitors)));
        // El más reciente va primero.
        saved.entries.insert(0, Entry { game: game.to_owned(), layout: layout.clone() });
        let mut kept = 0;
        saved.entries.retain(|entry| {
            let own = entry.is_of(game, players);
            kept += usize::from(own);
            !own || kept <= MAX_SETUPS
        });
        saved.format = FORMAT;
        save_toml(file, &saved)?;
        self.saved = saved;
        Ok(notice)
    }
}

impl Entry {
    fn is_of(&self, game: &str, players: u8) -> bool {
        self.game == game && self.layout.players() == players
    }
}

/// Lee con el turno tomado, que dura lo que el archivo devuelto: apartar uno dañado o guardar encima
/// no se cruza con otra ventana. El de una versión más nueva es un error: no está dañado, así que ni se
/// aparta ni se pisa.
fn read(file: &Path) -> Result<(Saved, Option<SplitOpenNotice>, std::fs::File)> {
    let turn = lock_file(&file.with_file_name(LOCK), LOCK_WAIT)?;
    let raw = std::fs::read_to_string(file).unwrap_or_default();
    let table = raw.parse::<toml::Table>().unwrap_or_default();
    let format = table.get("format").and_then(toml::Value::as_integer);
    ensure!(format.is_none_or(|format| format <= FORMAT), SplitStoreError::NewerFormat);
    if let Some(saved) = undamaged(&table, format) {
        let aside = copy_aside(file, raw.as_bytes())?;
        if let Err(error) = save_toml(file, &saved) {
            // El dañado sigue en su sitio, así que la copia sobra: se hará otra al volver a leer.
            let _ = std::fs::remove_file(&aside);
            return Err(error);
        }
        let notice = DamagedFileNotice { file: file.to_path_buf(), aside };
        return Ok((saved, Some(SplitOpenNotice::SomeDamaged(notice)), turn));
    }
    let loaded = load_toml(file)?;
    Ok((loaded.value, loaded.warning_notice.map(SplitOpenNotice::Damaged), turn))
}

/// Los acomodos que sí se leen, cuando el archivo tiene de los dos. `None` si todos están bien o si no se
/// salva ninguno.
fn undamaged(table: &toml::Table, format: Option<i64>) -> Option<Saved> {
    let all = table.get("entries")?.as_array()?;
    let entries: Vec<Entry> =
        all.iter().filter_map(|entry| entry.clone().try_into().ok()).collect();
    (!entries.is_empty() && entries.len() < all.len())
        .then(|| Saved { format: format.unwrap_or_default(), entries })
}
