//! Vista dividida: qué parte de cada pantalla usa cada jugador.
//!
//! Prepara el acomodo y [`placement`] decide cuándo llevar cada ventana a su zona. No sabe de ningún sistema ni de la interfaz:
//! los monitores llegan por [`MonitorSource`].
//!
//! Para una interfaz:
//! 1. [`MonitorSource::monitors`] da las pantallas. Con `None` no se conocen: hay que decirlo y no
//!    dibujar una inventada.
//! 2. [`SplitLayouts::open`] lee lo guardado y [`SplitLayouts::layout_for`] da el acomodo de un juego.
//!    Con [`Origin::Adapted`] hay que avisar de que se adaptó.
//! 3. [`LayoutEditor`] hace los cambios, con «Deshacer» y «Restablecer». Cancelar es soltarlo sin
//!    guardar.
//! 4. [`Layout::zones`] y [`Layout::borders`] dicen qué dibujar. Las medidas son partes de [`FULL`] de
//!    su monitor, no píxeles; [`Rect::scaled`] las pasa al tamaño en que se dibuja.
//! 5. [`SplitLayouts::save`] guarda. Si falla, el editor debe seguir abierto.
//!
//! Con teclado o mando: [`LayoutEditor::swap`], [`LayoutEditor::move_to_monitor`],
//! [`LayoutEditor::place_beside`], [`LayoutEditor::nudge_border`] y [`LayoutEditor::border_to_guide`]
//! hacen lo mismo que el mouse.

mod area;
mod editor;
mod layout;
pub mod placement;
mod store;

pub use area::{Axis, Rect, Side};
pub use editor::{Drag, LayoutEditor};
pub use layout::{Border, BorderId, Layout, Template, Zone};
pub use store::{Fitted, Origin, SplitLayouts, SplitOpenNotice, SplitStoreError};

use serde::{Deserialize, Serialize};

/// El ancho y el alto de cualquier monitor en las medidas de los acomodos. Se divide exacto entre
/// 1..=8, tercios y cuartos.
pub const FULL: i32 = 10_080;
/// Lo menos que puede medir una zona, de ancho y de alto: una décima parte de su monitor.
pub const MIN_ZONE: i32 = FULL / 10;
pub const MAX_PLAYERS: u8 = 8;

/// Una pantalla, en píxeles del escritorio. La posición puede ser negativa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    /// Nombre que le da el sistema. No tiene que ser estable: también se compara por tamaño.
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub primary: bool,
}

impl Monitor {
    /// Unas medidas con las que se puede trabajar.
    pub fn is_usable(&self) -> bool {
        const FAR: i32 = 1 << 20;
        let near = |place: i32| (-FAR..=FAR).contains(&place);
        (1..=FAR).contains(&self.w) && (1..=FAR).contains(&self.h) && near(self.x) && near(self.y)
    }

    fn same_screen(&self, other: &Self) -> bool {
        self.id == other.id && self.same_size(other)
    }

    fn same_size(&self, other: &Self) -> bool {
        (self.w, self.h) == (other.w, other.h)
    }

    fn is_portrait(&self) -> bool {
        self.h > self.w
    }
}

/// De dónde salen los monitores. Cada sistema pone el suyo.
pub trait MonitorSource {
    /// Los conectados ahora. `None` si este sistema no los da: nunca uno supuesto.
    fn monitors(&self) -> Option<Vec<Monitor>>;
}

#[cfg(test)]
mod tests;
