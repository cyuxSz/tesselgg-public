//! Los acomodos guardados, por juego y número de jugadores.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::{Layout, Monitor};
use crate::safe_store::{Loaded, load_toml, lock_file, save_toml};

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

impl SplitLayouts {
    /// Nunca falla: si no se puede leer empieza sin ninguno y devuelve el aviso. Un archivo dañado se
    /// aparta y se conserva. Sin carpeta de datos nada se guarda.
    pub fn open(data_dir: Option<&Path>) -> (Self, Option<String>) {
        let file = data_dir.map(|dir| dir.join(FILE));
        let (saved, warning) = match file.as_deref().filter(|file| file.exists()).map(read) {
            None => (Saved::default(), None),
            Some(Ok((loaded, _))) => (loaded.value, loaded.warning),
            Some(Err(error)) => {
                let warning = format!("No se pueden leer los acomodos de Vista dividida: {error:#}");
                (Saved::default(), Some(warning))
            }
        };
        (Self { file, saved }, warning)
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
    /// dañado y se apartó.
    pub fn save(&mut self, game: &str, layout: &Layout) -> Result<Option<String>> {
        let file = self.file.as_deref().context("Esta sesión es temporal y se perdería al cerrar")?;
        let (Loaded { value: mut saved, warning }, _turn) = read(file)?;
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
        Ok(warning)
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
fn read(file: &Path) -> Result<(Loaded<Saved>, std::fs::File)> {
    let turn = lock_file(&file.with_file_name(LOCK), LOCK_WAIT)?;
    let raw = std::fs::read_to_string(file).unwrap_or_default();
    let format = raw.parse::<toml::Table>().ok().and_then(|table| table.get("format")?.as_integer());
    ensure!(format.is_none_or(|format| format <= FORMAT), "los guardó una versión más nueva de TesselGG");
    Ok((load_toml(file)?, turn))
}
