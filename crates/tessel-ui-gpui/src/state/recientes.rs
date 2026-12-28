use std::cmp::Reverse;

use super::{CatalogStore, Rc};
use crate::idioma::{general, Idioma};

impl CatalogStore {
    /// Al escanear, al volver del vigilante o al cambiar una partida, fuera del dibujado. Los últimos
    /// jugados quedan primero; los demás, en el orden en que estaban.
    pub(crate) fn aplicar_historial(&mut self) {
        if self.demo {
            return;
        }
        for juego in &mut self.games {
            let dato = self.historial.registro(&juego.canonical_id);
            let (horas, ultima) = (dato.and_then(|dato| dato.horas()), dato.map(|dato| dato.ultima));
            if (juego.hours_played, juego.last_played) != (horas, ultima) {
                let juego = Rc::make_mut(juego);
                (juego.hours_played, juego.last_played) = (horas, ultima);
            }
        }
        self.games.sort_by_key(|juego| Reverse(juego.last_played));
    }
}

pub(super) fn hace(idioma: Idioma, ultima: u64) -> String {
    let dias = dias_entre(ultima, crate::historial::ahora(), tessel_win32_ffi::local_time::utc_offset());
    general::hace_dias(idioma, dias)
}

/// Días del calendario del equipo, no de 24 horas: lo de anoche es de ayer. Una fecha futura, por un reloj
/// que se atrasó, cuenta como hoy.
fn dias_entre(antes: u64, ahora: u64, zona: i64) -> u64 {
    let dia = |fecha: u64| i64::try_from(fecha).unwrap_or(i64::MAX).saturating_add(zona).div_euclid(24 * 60 * 60);
    dia(ahora).saturating_sub(dia(antes)).max(0) as u64
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{historial::Historial, segundo_plano::Estado, state::GameCardModel, views::filters::QuickOrder};
    use tessel_core::scanners::{GameSource, UnifiedGameEntry};

    const HORA: u64 = 60 * 60;

    fn juego(id: &str) -> GameCardModel {
        let mut juego = GameCardModel::from(UnifiedGameEntry {
            canonical_id: id.to_owned(),
            title: id.to_owned(),
            editions: Vec::new(),
            preferred_cover: None,
        });
        juego.source = GameSource::LocalCustom;
        juego
    }

    fn ids(catalogo: &CatalogStore) -> Vec<&str> {
        catalogo.visible_games(0).into_iter().map(|juego| juego.canonical_id.as_str()).collect()
    }

    #[test]
    fn los_ultimos_jugados_van_primero_tambien_al_volver_a_escanear() {
        let carpeta = tempfile::tempdir().unwrap();
        let mut catalogo = CatalogStore {
            historial: Historial::abrir(Some(carpeta.path()), false),
            ..Default::default()
        };
        let escaneo = || ["a", "b", "c", "d"].map(juego).to_vec();
        catalogo.finish_scan(escaneo(), String::new());
        assert_eq!(ids(&catalogo), ["a", "b", "c", "d"]);

        for (turno, id, inicio, horas) in [(1, "c", 0, 5), (2, "b", 10 * HORA, 1)] {
            catalogo.historial.aviso(turno, id, Estado::Jugando, inicio);
            catalogo.historial.aviso(turno, id, Estado::Terminado, inicio + horas * HORA);
            catalogo.aplicar_historial();
        }
        assert_eq!(ids(&catalogo), ["b", "c", "a", "d"]);
        catalogo.finish_scan(escaneo(), String::new());
        assert_eq!(ids(&catalogo), ["b", "c", "a", "d"]);

        catalogo.criteria.order = QuickOrder::MostHours;
        catalogo.filter_most_hours = true;
        assert_eq!(ids(&catalogo), ["c", "b", "a", "d"]);
        assert_eq!(catalogo.games[0].hours_label(Idioma::Es), "1 h");
        assert_eq!(catalogo.games[3].last_played_label(Idioma::Es), "Sin registro");
    }

    #[test]
    fn la_demo_conserva_su_orden_y_sus_horas() {
        let mut demo = CatalogStore::with_samples(Idioma::Es);
        let antes = demo.games.clone();
        demo.historial.aviso(1, &antes[3].canonical_id, Estado::Jugando, 100);
        demo.aplicar_historial();
        assert_eq!(demo.games, antes);
    }

    #[test]
    fn los_dias_son_los_del_calendario_del_equipo() {
        let mexico = -6 * HORA as i64;
        // Las 5:00 y las 7:00 universales son las 23:00 y la 1:00 en México.
        assert_eq!(dias_entre(5 * HORA, 7 * HORA, mexico), 1);
        assert_eq!(dias_entre(5 * HORA, 7 * HORA, 0), 0);
        assert_eq!(dias_entre(7 * HORA, 29 * HORA, mexico), 0);
        assert_eq!(dias_entre(900 * HORA, 5 * HORA, mexico), 0);
        assert_eq!(dias_entre(u64::MAX, 5, mexico), 0);
    }

    #[test]
    fn la_fecha_se_lee_en_los_dos_idiomas() {
        for (dias, en, es) in [
            (0, "today", "hoy"),
            (1, "yesterday", "ayer"),
            (2, "2 days ago", "hace 2 días"),
            (6, "6 days ago", "hace 6 días"),
            (7, "1 wk ago", "hace 1 sem."),
            (29, "4 wks ago", "hace 4 sem."),
            (30, "1 mo ago", "hace 1 mes"),
            (75, "2 mos ago", "hace 2 meses"),
        ] {
            assert_eq!(general::hace_dias(Idioma::En, dias), en);
            assert_eq!(general::hace_dias(Idioma::Es, dias), es);
        }
    }
}
