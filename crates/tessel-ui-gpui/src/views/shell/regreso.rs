//! Dónde estaba el usuario, para cerrar la app mientras juega y abrirla igual al terminar.

use gpui_kit::*;
use serde::{Deserialize, Serialize};

use super::MainWindow;
use crate::{
    state::{
        CatalogStore, DeviceKind, DockState, GameCardModel, GameSource, LaunchStatus, NavSection,
        SeatDevice, SessionStore,
    },
    views::{filters::FilterCriteria, library::LugarBiblioteca, session_dock::LugarTablero},
};

/// Todo lo que no está ya guardado en el disco. Lo que falte se queda como al abrir de nuevo.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lugar {
    pub ventana: Option<LugarVentana>,
    catalogo: LugarCatalogo,
    sesion: LugarSesion,
    /// El perfil de cada asiento.
    perfiles: Vec<Option<String>>,
    audio: LugarAudio,
    seccion: Option<NavSection>,
    busqueda: String,
    coleccion_guardada: Option<String>,
    biblioteca: LugarBiblioteca,
    tablero: Option<LugarTablero>,
}

/// Las medidas son las que tendrá al dejar de estar maximizada.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LugarVentana {
    medidas: [f32; 4],
    pub estado: EstadoVentana,
    /// Dónde se veía, en píxeles de la pantalla: izquierda, arriba, derecha y abajo.
    pub pixeles: Option<[i32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EstadoVentana {
    Normal,
    Maximizada,
    Completa,
}

impl LugarVentana {
    pub fn de(bounds: WindowBounds, pixeles: Option<[i32; 4]>) -> Self {
        let (estado, medidas) = match bounds {
            WindowBounds::Windowed(medidas) => (EstadoVentana::Normal, medidas),
            WindowBounds::Maximized(medidas) => (EstadoVentana::Maximizada, medidas),
            WindowBounds::Fullscreen(medidas) => (EstadoVentana::Completa, medidas),
        };
        let Bounds { origin, size } = medidas;
        let medidas = [origin.x, origin.y, size.width, size.height].map(f32::from);
        Self { medidas, estado, pixeles }
    }

    /// `None` si no son medidas de una ventana.
    pub fn bounds(&self) -> Option<WindowBounds> {
        let [x, y, w, h] = self.medidas;
        if !self.medidas.iter().all(|lado| lado.is_finite()) || w < 1. || h < 1. {
            return None;
        }
        let medidas = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        Some(match self.estado {
            EstadoVentana::Normal => WindowBounds::Windowed(medidas),
            EstadoVentana::Maximizada => WindowBounds::Maximized(medidas),
            EstadoVentana::Completa => WindowBounds::Fullscreen(medidas),
        })
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct LugarCatalogo {
    /// Para verlos ya, sin esperar al escaneo, que después los pone al día.
    juegos: Vec<GameCardModel>,
    elegido: Option<String>,
    busqueda: String,
    tienda: Option<GameSource>,
    mas_horas: bool,
    sin_instalar: bool,
    multijugador: bool,
    criterios: FilterCriteria,
}

impl LugarCatalogo {
    fn de(catalogo: &CatalogStore) -> Self {
        Self {
            juegos: catalogo.games.iter().map(|juego| (**juego).clone()).collect(),
            elegido: catalogo.selected_game_id.clone(),
            busqueda: catalogo.search_query.clone(),
            tienda: catalogo.active_store_filter,
            mas_horas: catalogo.filter_most_hours,
            sin_instalar: catalogo.filter_uninstalled,
            multijugador: catalogo.filter_multiplayer,
            criterios: catalogo.criteria.clone(),
        }
    }

    fn poner(self, catalogo: &mut CatalogStore) {
        catalogo.games = self.juegos.into_iter().map(Into::into).collect();
        catalogo.aplicar_historial();
        catalogo.selected_game_id = self.elegido;
        catalogo.search_query = self.busqueda;
        catalogo.active_store_filter = self.tienda;
        catalogo.filter_most_hours = self.mas_horas;
        catalogo.filter_uninstalled = self.sin_instalar;
        catalogo.filter_multiplayer = self.multijugador;
        catalogo.criteria = self.criterios;
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
struct LugarSesion {
    tablero: DockState,
    grupo: bool,
    jugadores: u8,
    anfitrion: bool,
    lan: bool,
    letras_nintendo: bool,
    /// Lo que usaba cada asiento y si espera a su mando.
    asientos: Vec<Option<(DeviceKind, Espera)>>,
    lanzamiento: Option<LaunchStatus>,
    portada: Option<(String, String)>,
    aviso: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Espera {
    /// El teclado no se desconecta.
    Nada,
    /// Es el único mando: el primero que se vea en ese hueco es el suyo.
    Hueco(usize),
    /// Con varios no se sabe cuál es cuál: se le pregunta a cada uno.
    Pregunta,
}

impl Default for LugarSesion {
    fn default() -> Self {
        Self::de(&SessionStore::default())
    }
}

impl LugarSesion {
    fn de(sesion: &SessionStore) -> Self {
        let con_mando = |asiento: &SeatDevice| asiento.kind != DeviceKind::KeyboardMouse;
        let sentados = sesion.seats.iter().filter_map(|asiento| asiento.device);
        let conectados = sesion.pads.iter().flatten().count();
        let unico = sentados.filter(con_mando).count() == 1 && conectados <= 1;
        let asientos = sesion.seats.iter().map(|asiento| {
            let device = asiento.device?;
            let espera = match device.kind {
                DeviceKind::KeyboardMouse => Espera::Nada,
                // Al volver a empezar, el único mando ocupa el primer hueco.
                _ if unico && device.connected && !asiento.reserved => Espera::Hueco(0),
                _ => Espera::Pregunta,
            };
            Some((device.kind, espera))
        });
        Self {
            tablero: sesion.dock,
            grupo: sesion.multi_mode,
            jugadores: sesion.player_count,
            anfitrion: sesion.is_host,
            lan: sesion.lan_enabled,
            letras_nintendo: sesion.swap_abxy,
            asientos: asientos.collect(),
            lanzamiento: sesion.last_launch.clone(),
            portada: sesion.cover_error.clone(),
            aviso: sesion.notice.clone(),
        }
    }

    fn poner(self, sesion: &mut SessionStore) {
        sesion.dock = self.tablero;
        sesion.set_player_count(self.jugadores);
        sesion.multi_mode = self.grupo;
        sesion.is_host = self.anfitrion;
        sesion.lan_enabled = self.lan;
        sesion.swap_abxy = self.letras_nintendo;
        for (asiento, guardado) in sesion.seats.iter_mut().zip(self.asientos) {
            let Some((kind, espera)) = guardado else { continue };
            let pad = match espera {
                Espera::Hueco(hueco) if hueco < sesion.pads.len() => Some(hueco),
                _ => None,
            };
            asiento.device = Some(SeatDevice { kind, pad, connected: espera == Espera::Nada });
            asiento.reserved = espera != Espera::Nada && pad.is_none();
        }
        sesion.last_launch = self.lanzamiento;
        sesion.cover_error = self.portada;
        if let Some(aviso) = &self.aviso {
            sesion.add_notice(aviso);
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct LugarAudio {
    solo_juego: Option<bool>,
    cortina: Option<bool>,
    salida: Option<String>,
    volumen: Option<u8>,
}

impl MainWindow {
    /// Todo lo que hace falta para volver aquí. `None` si hay algo a medias que se perdería: un editor o
    /// un menú abiertos, un nombre sin guardar, un trabajo en marcha o una sala.
    pub fn lugar(&self, cx: &App) -> Option<Lugar> {
        let (catalogo, sesion) = (self.stores.catalog.read(cx), self.stores.session.read(cx));
        let perfiles = self.stores.perfiles.read(cx);
        let a_medias = catalogo.demo
            || catalogo.is_scanning
            || self.settings_open
            || self.filters_open
            || self.modes_modal.read(cx).open
            || self.controller_lab.read(cx).is_open()
            || self.teso.read(cx).a_medias()
            || self.split_editor.read(cx).is_open()
            || self.filters_popover.read(cx).open
            || perfiles.ocupado(self.stores.idioma(cx)).is_some()
            || perfiles.dialogo.is_some()
            || sesion.asking.is_some()
            || self.sections.read(cx).en_sala();
        if a_medias {
            return None;
        }
        let audio = self.stores.audio_privacy.read(cx);
        Some(Lugar {
            ventana: None,
            catalogo: LugarCatalogo::de(catalogo),
            sesion: LugarSesion::de(sesion),
            perfiles: perfiles.asientos().to_vec(),
            audio: LugarAudio {
                solo_juego: Some(audio.game_only_no_discord_echo),
                cortina: Some(audio.privacy_curtain_alt_tab),
                salida: audio.selected_output_device.clone(),
                volumen: Some(audio.volume_pct),
            },
            seccion: Some(self.section),
            busqueda: self.query.clone(),
            coleccion_guardada: self.filters_popover.read(cx).active_collection_id.clone(),
            biblioteca: self.library_view.read(cx).lugar(),
            tablero: Some(self.session_dock.read(cx).lugar()),
        })
    }

    /// Deja la ventana, recién creada, como estaba.
    pub fn volver_a(&mut self, lugar: Lugar, cx: &mut Context<Self>) {
        let Lugar { mut catalogo, sesion, perfiles, audio, seccion, busqueda, .. } = lugar;
        catalogo.criterios = catalogo.criterios.for_mode(false);
        self.stores.perfiles.update(cx, |store, cx| {
            store.recordar_asientos(perfiles);
            cx.notify();
        });
        self.filters_popover.update(cx, |filtros, cx| {
            filtros.criteria = catalogo.criterios.clone();
            filtros.active_collection_id = lugar.coleccion_guardada;
            cx.notify();
        });
        self.stores.catalog.update(cx, |store, cx| {
            catalogo.poner(store);
            cx.notify();
        });
        self.stores.session.update(cx, |store, cx| {
            sesion.poner(store);
            cx.notify();
        });
        self.stores.audio_privacy.update(cx, |store, cx| {
            store.game_only_no_discord_echo = audio.solo_juego.unwrap_or(store.game_only_no_discord_echo);
            store.privacy_curtain_alt_tab = audio.cortina.unwrap_or(store.privacy_curtain_alt_tab);
            store.selected_output_device = audio.salida.or(store.selected_output_device.take());
            store.volume_pct = audio.volumen.unwrap_or(store.volume_pct).min(100);
            cx.notify();
        });
        self.section = seccion.filter(|seccion| seccion.available(false)).unwrap_or(self.section);
        if let Some(page) = Self::secondary_section(self.section) {
            self.sections.update(cx, |view, cx| view.set_section(page, cx));
        }
        self.query = busqueda;
        self.library_view.update(cx, |vista, cx| {
            vista.volver_a(lugar.biblioteca);
            cx.notify();
        });
        if let Some(tablero) = lugar.tablero {
            self.session_dock.update(cx, |vista, cx| {
                vista.volver_a(tablero, cx);
                cx.notify();
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ida_y_vuelta<T: Serialize + serde::de::DeserializeOwned>(algo: &T) -> T {
        serde_json::from_str(&serde_json::to_string(algo).unwrap()).unwrap()
    }

    #[::core::prelude::v1::test]
    fn the_window_returns_to_its_size_and_state() {
        let medidas = Bounds::new(point(px(-1200.), px(40.)), size(px(1000.), px(700.)));
        for bounds in [
            WindowBounds::Windowed(medidas),
            WindowBounds::Maximized(medidas),
            WindowBounds::Fullscreen(medidas),
        ] {
            let vuelta = ida_y_vuelta(&LugarVentana::de(bounds, Some([1, 2, 3, 4])));
            assert_eq!(vuelta.bounds(), Some(bounds));
            assert_eq!(vuelta.pixeles, Some([1, 2, 3, 4]));
        }
        let nada = Bounds::new(point(px(0.), px(0.)), size(px(0.), px(700.)));
        assert_eq!(LugarVentana::de(WindowBounds::Windowed(nada), None).bounds(), None);
    }

    #[::core::prelude::v1::test]
    fn the_library_returns_with_its_game_and_filters() {
        let mut antes = CatalogStore::demo_seed();
        antes.selected_game_id = Some("witcher-3".to_owned());
        antes.search_query = "wit".to_owned();
        antes.active_store_filter = Some(GameSource::GogGalaxy);
        antes.filter_multiplayer = true;
        antes.criteria.multiplayer = true;
        let mut despues = CatalogStore::default();
        ida_y_vuelta(&LugarCatalogo::de(&antes)).poner(&mut despues);
        assert_eq!(despues.games, antes.games);
        assert_eq!(despues.selected_game_id, antes.selected_game_id);
        assert_eq!(despues.search_query, antes.search_query);
        assert_eq!(despues.active_store_filter, antes.active_store_filter);
        assert_eq!(despues.criteria, antes.criteria);
        assert!(despues.filter_multiplayer && !despues.filter_uninstalled);
    }

    fn sesion(mandos: usize) -> SessionStore {
        let mut sesion = SessionStore::default();
        sesion.link_keyboard(0, crate::idioma::Idioma::Es).unwrap();
        for mando in 0..mandos {
            sesion.pad_seen(mando, DeviceKind::Xbox);
            sesion.link_pad(mando);
        }
        sesion.multi_mode = true;
        sesion.set_player_count(3);
        sesion.dock = DockState::Completo;
        sesion
    }

    #[::core::prelude::v1::test]
    fn a_single_pad_gets_its_seat_back_without_questions() {
        let antes = sesion(1);
        let mut despues = SessionStore::default();
        ida_y_vuelta(&LugarSesion::de(&antes)).poner(&mut despues);
        assert_eq!((despues.dock, despues.multi_mode, despues.player_count), (DockState::Completo, true, 3));
        assert_eq!(despues.device(0), antes.device(0));
        assert!(!despues.device(1).unwrap().connected);
        despues.pad_seen(0, DeviceKind::Xbox);
        assert_eq!(despues.device(1), antes.device(1));
        assert_eq!(despues.unsure_pad(1), None);
    }

    #[::core::prelude::v1::test]
    fn with_several_pads_each_one_is_asked() {
        let mut despues = SessionStore::default();
        ida_y_vuelta(&LugarSesion::de(&sesion(2))).poner(&mut despues);
        // Pudieron volver en otro orden: ninguno toma el asiento del otro sin confirmarlo.
        for mando in [0, 1] {
            despues.pad_seen(mando, DeviceKind::Xbox);
        }
        for asiento in [1, 2] {
            assert!(!despues.device(asiento).unwrap().connected);
            assert!(despues.unsure_pad(asiento).is_some());
        }
    }

    #[::core::prelude::v1::test]
    fn two_equal_pads_that_return_in_another_order_get_their_own_seats() {
        use crate::{idioma::Idioma, state::Link};
        use tessel_input::gamepad::{EAST, SOUTH};
        let volver = || {
            let mut despues = SessionStore::default();
            ida_y_vuelta(&LugarSesion::de(&sesion(2))).poner(&mut despues);
            despues.pad_seen(0, DeviceKind::Xbox);
            despues.pad_seen(1, DeviceKind::Xbox);
            despues
        };
        let preguntar = |sesion: &mut SessionStore, mando| {
            assert_eq!(sesion.unsure_pressed(mando, SOUTH), None);
            sesion.question_shown(sesion.question_id);
            sesion.question(Idioma::Es).unwrap()
        };
        // Se jugó con P2 y P3, y Windows los dio al revés.
        let mut despues = volver();
        assert!(preguntar(&mut despues, 0).contains("P2"));
        assert_eq!(despues.unsure_pressed(0, EAST), None);
        assert!(despues.question(Idioma::Es).unwrap().contains("P3"));
        despues.question_shown(despues.question_id);
        assert_eq!(despues.unsure_pressed(0, SOUTH), Some(Link::Already(2)));
        assert!(preguntar(&mut despues, 1).contains("P2"));
        assert_eq!(despues.unsure_pressed(1, SOUTH), Some(Link::Already(1)));
        // Nadie queda en un asiento nuevo: con uno de más se abriría otra copia del juego.
        assert_eq!((despues.player_count, despues.device(3)), (3, None));

        // Si al otro ya se le preguntaba, su botón no contesta por un asiento que no ha visto.
        let mut despues = volver();
        assert!(preguntar(&mut despues, 1).contains("P3"));
        assert_eq!(despues.settle_pad(0, false), None);
        assert_eq!(despues.unsure_pressed(1, SOUTH), None);
        assert!(!despues.device(1).unwrap().connected);
        assert!(despues.question(Idioma::Es).unwrap().contains("P2"));

        // Si ninguno es de ahí, se sientan aparte y no se pregunta sin fin.
        let mut despues = volver();
        for mando in [0, 1] {
            let veces = (0..9).take_while(|_| despues.settle_pad(mando, false).is_none()).count();
            assert!(veces < 3, "{veces}");
        }
        assert_eq!([0, 1].map(|mando| despues.seat_of_pad(mando)), [Some(3), Some(4)]);
    }

    #[::core::prelude::v1::test]
    fn something_missing_or_unknown_is_not_an_error() {
        let vacio: Lugar = serde_json::from_str("{\"otra_cosa\": 1}").unwrap();
        assert!(vacio.ventana.is_none() && vacio.catalogo.juegos.is_empty());
        assert_eq!(vacio.sesion.jugadores, 1);
    }
}
