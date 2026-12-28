use super::{CatalogStore, Rc};

impl CatalogStore {
    /// Al escanear, al volver del vigilante o al cambiar una partida, fuera del dibujado.
    pub(crate) fn aplicar_historial(&mut self) {
        if self.demo {
            return;
        }
        for juego in &mut self.games {
            let horas = self.historial.registro(&juego.canonical_id).and_then(|dato| dato.horas());
            if juego.hours_played != horas {
                Rc::make_mut(juego).hours_played = horas;
            }
        }
    }
}
