//! Perfiles de los jugadores: lo que hay en disco (`disco`) y lo que se ve (`estado`).
//!
//! Qué gana: con un perfil elegido, su Teso y su mapeo salen del perfil. Los de `ajustes.json`
//! solo se copian al perfil la primera vez, y después sirven para jugar sin perfil.

pub mod disco;
pub mod estado;
#[cfg(test)]
mod pruebas;

pub use disco::{Adopcion, Cambio, Carpetas, Respaldo};
pub use estado::{ASIENTOS, Carga, Dialogo, PerfilesStore};

use tessel_core::profiles::PlayerProfile;

use crate::{
    idioma::{self, Idioma},
    state::{CambioBoton, SeatProfile},
    teso::Teso,
};

/// Cómo se llama cada dispositivo dentro del mapeo guardado, y si es el teclado.
const DISPOSITIVOS: [(&str, bool); 2] = [("pad", false), ("keyboard", true)];

/// El Teso del perfil. `None` si no tiene o si lo guardó una versión que no se entiende.
pub fn teso_de(perfil: &PlayerProfile) -> Option<Teso> {
    Teso::desde_codigo(perfil.teso()?).ok()
}

pub fn mapeo_de(perfil: &PlayerProfile) -> SeatProfile {
    let mut mapeo = SeatProfile::default();
    for (nombre, teclado) in DISPOSITIVOS {
        mapeo.remaps_mut(teclado).extend(perfil.remaps(nombre));
    }
    mapeo
}

/// «Mapeo propio · 2 cambios».
pub fn mapeo_en_texto(perfil: &PlayerProfile, idioma: Idioma) -> String {
    let mapeo = mapeo_de(perfil);
    idioma::teso::mapeo_resumen(idioma, mapeo.pad.len() + mapeo.keyboard.len())
}

fn poner_mapeo(perfil: &mut PlayerProfile, mapeo: &SeatProfile) -> anyhow::Result<()> {
    for (nombre, teclado) in DISPOSITIVOS {
        let cambios = mapeo.remaps(teclado).clone().into_iter().collect();
        perfil.set_remaps(nombre, &cambios)?;
    }
    Ok(())
}

/// Cambia un botón sobre el mapeo que tenga `perfil` en ese momento.
fn cambiar_boton(perfil: &mut PlayerProfile, teclado: bool, cambio: &CambioBoton) -> anyhow::Result<()> {
    for (nombre, _) in DISPOSITIVOS.into_iter().filter(|(_, suyo)| *suyo == teclado) {
        let mut cambios = perfil.remaps(nombre).into_iter().collect();
        cambio.aplicar(&mut cambios);
        perfil.set_remaps(nombre, &cambios.into_iter().collect())?;
    }
    Ok(())
}

/// Sin el prefijo `\\?\` que Windows añade a las rutas completas: no todo programa lo entiende.
pub fn ruta_simple(texto: &str) -> String {
    texto.replace(r"\\?\UNC\", r"\\").replace(r"\\?\", "")
}
