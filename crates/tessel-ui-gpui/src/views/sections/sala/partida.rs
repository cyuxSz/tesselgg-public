//! Compartir la ventana de un juego con la sala, y ver la que comparte otro.

use tessel_net::streaming::{Broadcast, Control, Quality, Status, StreamError, View};
use tessel_win32_ffi::{capture::Shareable, process_list::program_path, xinput::poll_xinput_slot};

use super::*;
use crate::idioma::partida as i18n;

enum Nota {
    Fallo(StreamError),
    /// No se pudo ver la de otro.
    SinVer(RoomError),
    /// La vista se cerró sola.
    Termino,
}

#[derive(Default)]
enum Estado {
    #[default]
    Nada,
    /// Leyendo ventanas, empezando o soltando una partida.
    Ocupado,
    Eligiendo(Vec<Shareable>),
    /// Soltarlas espera a sus hilos: siempre en segundo plano.
    Compartiendo { partida: Arc<Broadcast>, titulo: String, como_va: Status },
    Viendo(Arc<View>),
}

pub(super) struct Partida {
    estado: Estado,
    nota: Option<Nota>,
    calidad: Quality,
    control: Control,
    /// Quien invita está compartiendo.
    pub(super) hay: bool,
    ventanas: fn() -> Vec<Shareable>,
    sigue: fn(&Shareable) -> bool,
}

impl Default for Partida {
    fn default() -> Self {
        Self {
            estado: Estado::Nada,
            nota: None,
            calidad: Quality::default(),
            control: Control::default(),
            hay: false,
            ventanas: tessel_win32_ffi::capture::windows,
            sigue: tessel_win32_ffi::capture::is_open,
        }
    }
}

impl Partida {
    /// Devuelve si hay algo nuevo que dibujar, y lo que hay que soltar en segundo plano.
    pub(super) fn mirar(&mut self, hay: bool) -> (bool, Option<Box<dyn std::any::Any + Send>>) {
        let mut cambio = std::mem::replace(&mut self.hay, hay) != hay;
        let fin = match &mut self.estado {
            Estado::Compartiendo { partida, como_va, .. } => {
                let ahora = partida.status();
                cambio |= *como_va != ahora;
                *como_va = ahora;
                como_va.end.clone().map(Nota::Fallo)
            }
            Estado::Viendo(vista) => vista.ended().then_some(Nota::Termino),
            Estado::Eligiendo(ventanas) => {
                // Solo se quitan: si salieran nuevas, las demás cambiarían de sitio justo al ir a pulsar.
                let antes = ventanas.len();
                ventanas.retain(self.sigue);
                cambio |= ventanas.len() != antes;
                None
            }
            _ => None,
        };
        let Some(fin) = fin else { return (cambio, None) };
        let viejo = self.soltar();
        self.nota = Some(fin);
        (true, viejo)
    }

    /// Deja de compartir o de ver.
    pub(super) fn soltar(&mut self) -> Option<Box<dyn std::any::Any + Send>> {
        self.nota = None;
        match std::mem::take(&mut self.estado) {
            Estado::Compartiendo { partida, .. } => Some(Box::new(partida)),
            Estado::Viendo(vista) => Some(Box::new(vista)),
            _ => None,
        }
    }
}

/// El juego que abrió la app va primero, por jugador si hay varias copias, y las ventanas de TesselGG no salen. Las
/// demás, como estaban.
fn ordenar(
    mut ventanas: Vec<Shareable>,
    de_tesselgg: impl Fn(u32) -> bool,
    del_juego: &[(u32, Option<u8>)],
) -> Vec<Shareable> {
    ventanas.retain(|ventana| !de_tesselgg(ventana.pid));
    let suya = |pid| del_juego.iter().find(|(suyo, _)| *suyo == pid).map(|(_, jugador)| *jugador);
    ventanas.sort_by_key(|ventana| suya(ventana.pid).map_or((2, 0), |de| de.map_or((1, 0), |jugador| (0, jugador))));
    for ventana in &mut ventanas {
        // Las copias se llaman igual.
        if let Some(Some(jugador)) = suya(ventana.pid) {
            ventana.title = format!("P{} · {}", jugador + 1, ventana.title);
        }
    }
    ventanas
}

/// Otra copia, con otros datos o en otra carpeta, también es TesselGG.
fn de_tesselgg(pid: u32) -> bool {
    let nombre = |ruta: std::path::PathBuf| ruta.file_name().map(|nombre| nombre.to_ascii_lowercase());
    let suyo = program_path(pid).and_then(nombre);
    suyo.is_some() && suyo == std::env::current_exe().ok().and_then(nombre)
}

impl SectionsView {
    /// Hace algo que puede tardar y pone lo que resulte, si sigue en la misma sala.
    fn partida_en_marcha<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        tarea: impl FnOnce() -> T + Send + 'static,
        listo: impl FnOnce(&mut Partida, T) + 'static,
    ) {
        self.sala.partida.estado = Estado::Ocupado;
        self.sala.partida.nota = None;
        let turno = self.sala.turno;
        let hecho = cx.background_executor().spawn(async move { tarea() });
        cx.spawn(async move |this, cx| {
            let hecho = hecho.await;
            let sobra = this
                .update(cx, |this, cx| {
                    if this.sala.turno != turno || !matches!(this.sala.partida.estado, Estado::Ocupado) {
                        return Some(hecho);
                    }
                    listo(&mut this.sala.partida, hecho);
                    cx.notify();
                    None
                })
                .ok()
                .flatten();
            // Salió de la sala mientras tanto. Soltarlo espera a sus hilos.
            cx.background_executor().spawn(async move { drop(sobra) }).detach();
        })
        .detach();
        cx.notify();
    }

    fn elegir_ventana(&mut self, cx: &mut Context<Self>) {
        let ventanas = self.sala.partida.ventanas;
        let juego = crate::segundo_plano::juego_abierto(cx);
        let buscar = move || {
            let ventanas = ventanas();
            let pids: Vec<u32> = ventanas.iter().map(|ventana| ventana.pid).collect();
            let del_juego = juego.map(|juego| juego.del_juego(&pids)).unwrap_or_default();
            ordenar(ventanas, de_tesselgg, &del_juego)
        };
        self.partida_en_marcha(cx, buscar, |partida, ventanas| partida.estado = Estado::Eligiendo(ventanas));
    }

    fn compartir(&mut self, ventana: Shareable, cx: &mut Context<Self>) {
        let super::Estado::Dentro { conexion, .. } = &self.sala.estado else { return };
        let (conexion, calidad) = (conexion.clone(), self.sala.partida.calidad);
        let titulo = ventana.title.clone();
        self.partida_en_marcha(
            cx,
            move || match &*conexion {
                Conexion::Anfitrion(sala) => Broadcast::start(sala, &ventana, calidad).map(Arc::new),
                Conexion::Invitado(_) => Err(StreamError::NotSupported),
            },
            |sitio, hecho| match hecho {
                Ok(partida) => sitio.estado = Estado::Compartiendo { partida, titulo, como_va: Status::default() },
                Err(error) => {
                    sitio.estado = Estado::Nada;
                    sitio.nota = Some(Nota::Fallo(error));
                }
            },
        );
    }

    fn ver_partida(&mut self, cx: &mut Context<Self>) {
        let super::Estado::Dentro { conexion, jugadores } = &self.sala.estado else { return };
        let anfitrion = jugadores.first().map_or("", |jugador| jugador.name.as_str());
        let (conexion, titulo) = (conexion.clone(), i18n::partida_de(self.idioma, anfitrion));
        let control = self.sala.partida.control;
        self.partida_en_marcha(
            cx,
            move || match &*conexion {
                Conexion::Invitado(lugar) => View::open(lugar, &titulo, control).map(Arc::new),
                Conexion::Anfitrion(_) => Err(RoomError::Refused),
            },
            |partida, hecho| match hecho {
                Ok(vista) => partida.estado = Estado::Viendo(vista),
                Err(error) => {
                    partida.estado = Estado::Nada;
                    partida.nota = Some(Nota::SinVer(error));
                }
            },
        );
    }

    fn dejar_partida(&mut self, cx: &mut Context<Self>) {
        if matches!(self.sala.partida.estado, Estado::Ocupado) {
            return;
        }
        if let Some(viejo) = self.sala.partida.soltar() {
            self.soltar_partida(viejo, cx);
        } else {
            cx.notify();
        }
    }

    pub(super) fn soltar_partida(&mut self, viejo: Box<dyn std::any::Any + Send>, cx: &mut Context<Self>) {
        // Si terminó sola, se sigue viendo el motivo mientras se cierran los hilos.
        let nota = self.sala.partida.nota.take();
        self.partida_en_marcha(cx, move || drop(viejo), |partida, ()| partida.estado = Estado::Nada);
        self.sala.partida.nota = nota;
    }

    /// Botones de los que uno está elegido.
    fn opciones<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        opciones: Vec<(T, String)>,
        elegida: T,
        cx: &mut Context<Self>,
        poner: fn(&mut Partida, T),
    ) -> Div {
        let botones = opciones.into_iter().enumerate().map(|(n, (valor, texto))| {
            self.boton_si(true, (id, n), texto, valor == elegida, cx, move |this, cx| {
                poner(&mut this.sala.partida, valor);
                cx.notify();
            })
        });
        div().flex().flex_wrap().gap(px(9.)).children(botones.collect::<Vec<_>>())
    }

    pub(super) fn render_partida(&self, conexion: &Conexion, jugadores: &[Player], cx: &mut Context<Self>) -> Div {
        let idioma = self.idioma;
        let p = self.palette;
        let sitio = &self.sala.partida;
        let fila = || div().flex().flex_wrap().items_center().gap(px(9.));
        let nota = sitio.nota.as_ref().map(|nota| match nota {
            Nota::Fallo(error) => self.texto(i18n::fallo(idioma, error), p.danger),
            Nota::SinVer(error) => self.texto(crate::idioma::sala::fallo(idioma, error), p.danger),
            Nota::Termino => self.texto(i18n::TERMINO.get(idioma), p.ink),
        });
        let invita = matches!(conexion, Conexion::Anfitrion(_));
        let titulo = if invita { i18n::COMPARTIR_TITULO } else { i18n::VER_TITULO };
        let tarjeta = self.tarjeta().child(self.titulo(titulo.get(idioma), 17.)).children(nota);
        match &sitio.estado {
            Estado::Ocupado => tarjeta.child(self.texto(i18n::UN_MOMENTO.get(idioma), p.ink_muted)),
            Estado::Nada if invita => tarjeta
                .child(self.texto(i18n::COMPARTIR_TEXTO.get(idioma), p.ink_muted))
                .child(self.opciones(
                    "partida-calidad",
                    vec![
                        (Quality::Smooth, i18n::FLUIDA.get(idioma).to_owned()),
                        (Quality::Sharp, i18n::NITIDA.get(idioma).to_owned()),
                    ],
                    sitio.calidad,
                    cx,
                    |partida, calidad| partida.calidad = calidad,
                ))
                .child(fila().child(self.boton_si(true, "partida-elegir", i18n::ELEGIR.get(idioma), true, cx, Self::elegir_ventana))),
            Estado::Eligiendo(ventanas) => {
                let filas = ventanas.iter().map(|ventana| {
                    let elegida = ventana.clone();
                    fila()
                        .flex_nowrap()
                        .justify_between()
                        .min_h(px(38.))
                        .child(div().min_w(px(0.)).truncate().text_size(px(14.)).child(ventana.title.clone()))
                        .child(self.boton_si(true, ("partida-ventana", ventana.id as usize), i18n::COMPARTIR.get(idioma), true, cx, move |this, cx| {
                            this.compartir(elegida.clone(), cx);
                        }))
                });
                let filas: Vec<_> = filas.collect();
                let guia = if filas.is_empty() { i18n::SIN_VENTANAS } else { i18n::CUAL };
                tarjeta
                    .child(self.texto(guia.get(idioma), p.ink_muted))
                    .children(filas)
                    .child(
                        fila()
                            .child(self.boton_si(true, "partida-otra-vez", i18n::ACTUALIZAR.get(idioma), false, cx, Self::elegir_ventana))
                            .child(self.boton_si(true, "partida-no", i18n::CANCELAR.get(idioma), false, cx, Self::dejar_partida)),
                    )
            }
            Estado::Compartiendo { titulo, como_va, .. } => {
                let miran: Vec<_> = jugadores
                    .iter()
                    .filter(|jugador| como_va.viewers.contains(&jugador.seat))
                    .map(|jugador| jugador.name.as_str())
                    .collect();
                tarjeta
                    .child(self.texto(titulo.clone(), p.ink))
                    .child(self.texto(i18n::miran(idioma, &miran), p.ink_muted))
                    .when(como_va.no_sound, |el| el.child(self.texto(i18n::SIN_SONIDO.get(idioma), p.danger)))
                    .when(como_va.no_driver, |el| el.child(self.texto(i18n::SIN_CONTROLADOR.get(idioma), p.danger)))
                    .child(fila().child(self.boton_si(true, "partida-parar", i18n::DEJAR.get(idioma), false, cx, Self::dejar_partida)))
            }
            Estado::Viendo(_) => tarjeta
                .child(self.texto(i18n::TECLAS.get(idioma), p.ink_muted))
                .child(fila().child(self.boton_si(true, "partida-cerrar", i18n::DEJAR_DE_VER.get(idioma), false, cx, Self::dejar_partida))),
            Estado::Nada if !sitio.hay => tarjeta.child(self.texto(i18n::NO_HAY.get(idioma), p.ink_muted)),
            Estado::Nada => {
                let mandos = (0..4).map(|hueco| (Control::Pad(hueco), i18n::mando(idioma, hueco + 1)));
                let controles = std::iter::once((Control::Keyboard, i18n::TECLADO.get(idioma).to_owned())).chain(mandos);
                tarjeta
                    .child(self.texto(i18n::CON_QUE.get(idioma), p.ink_muted))
                    .child(self.opciones("partida-control", controles.collect(), sitio.control, cx, |partida, control| {
                        partida.control = control;
                    }))
                    .child(fila().child(self.boton_si(true, "partida-ver", i18n::VER.get(idioma), true, cx, Self::ver_partida)))
            }
        }
    }

    /// Al entrar, juega con el primer mando que haya; si no hay, con el teclado.
    pub(super) fn buscar_mando(&self, cx: &mut Context<Self>) {
        let turno = self.sala.turno;
        let hueco = cx.background_executor().spawn(async { (0..4).find(|hueco| poll_xinput_slot(*hueco).is_some()) });
        cx.spawn(async move |this, cx| {
            let hueco = hueco.await;
            let _ = this.update(cx, |this, cx| {
                if this.sala.turno == turno {
                    this.sala.partida.control = hueco.map_or(Control::Keyboard, Control::Pad);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::*, *};
    use ::core::prelude::v1::test;

    fn nada(view: &SectionsView) -> bool {
        matches!(view.sala.partida.estado, Estado::Nada)
    }

    #[test]
    fn the_game_goes_first_and_tesselgg_is_not_offered() {
        let ventana = |pid, title: &str| Shareable { id: pid as isize, pid, title: title.into() };
        let todas = vec![ventana(1, "Navegador"), ventana(2, "TesselGG"), ventana(3, "Juego"), ventana(4, "Notas"), ventana(3, "Juego 2")];
        let titulos = |del_juego: &[(u32, Option<u8>)]| {
            let lista = ordenar(todas.clone(), |pid| pid == 2, del_juego);
            lista.into_iter().map(|ventana| ventana.title).collect::<Vec<_>>()
        };
        assert_eq!(titulos(&[(3, None)]), ["Juego", "Juego 2", "Navegador", "Notas"]);
        // Con una copia por jugador, cada una dice de quién es.
        assert_eq!(
            titulos(&[(4, Some(0)), (3, Some(1))]),
            ["P1 · Notas", "P2 · Juego", "P2 · Juego 2", "Navegador"]
        );
        assert_eq!(titulos(&[]), ["Navegador", "Juego", "Notas", "Juego 2"]);
        assert_eq!(de_tesselgg(std::process::id()), cfg!(windows));
        assert!(!de_tesselgg(0));
    }

    #[gpui_kit::test]
    fn stopping_waits_for_the_threads_and_keeps_the_reason(cx: &mut TestAppContext) {
        let ana = pantalla(cx, "Ana");
        for salir in [false, true] {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            ana.update(cx, |view, cx| {
                view.sala.partida.nota = Some(Nota::Termino);
                view.soltar_partida(Box::new(tx), cx);
                assert!(matches!(view.sala.partida.estado, Estado::Ocupado));
                assert!(matches!(view.sala.partida.nota, Some(Nota::Termino)));
                if salir {
                    view.salir_de_sala(cx);
                    assert!(nada(view));
                }
            });
            cx.run_until_parked();
            assert_eq!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
            ana.read_with(cx, |view, _| {
                assert!(nada(view));
                assert_eq!(matches!(view.sala.partida.nota, Some(Nota::Termino)), !salir);
            });
        }
    }

    #[test]
    fn a_window_that_closes_leaves_the_list_and_none_is_added() {
        let ventana = |id| Shareable { id, pid: 1, title: "Juego".into() };
        let mut partida = Partida {
            estado: Estado::Eligiendo(vec![ventana(1), ventana(2), ventana(3)]),
            sigue: |ventana| ventana.id != 2,
            ventanas: || panic!("no se vuelve a buscar"),
            ..Partida::default()
        };
        assert!(partida.mirar(false).0);
        assert!(matches!(&partida.estado, Estado::Eligiendo(quedan) if *quedan == [ventana(1), ventana(3)]));
        // Sin cambios no se dibuja otra vez.
        assert!(!partida.mirar(false).0);
    }

    #[gpui_kit::test]
    fn a_window_that_closed_before_sharing_is_explained(cx: &mut TestAppContext) {
        let ana = pantalla(cx, "Ana");
        ana.update(cx, |view, cx| {
            view.sala.partida.ventanas = || vec![Shareable { id: 0, pid: 0, title: "Juego".into() }];
            view.sala.partida.sigue = |_| true;
            view.abrir_sala(cx);
        });
        hasta(cx, "Ana abre", |cx| nombres(&ana, cx) == ["Ana"]);
        ana.update(cx, |view, cx| view.elegir_ventana(cx));
        hasta(cx, "la lista", |cx| {
            ana.read_with(cx, |view, _| matches!(&view.sala.partida.estado, Estado::Eligiendo(ventanas) if ventanas.len() == 1))
        });
        ana.update(cx, |view, cx| view.compartir((view.sala.partida.ventanas)().remove(0), cx));
        hasta(cx, "se explica", |cx| ana.read_with(cx, |view, _| matches!(view.sala.partida.nota, Some(Nota::Fallo(_)))));
        ana.update(cx, |view, cx| {
            // La sala sigue, y se puede elegir otra.
            assert!(nada(view) && view.en_sala());
            view.elegir_ventana(cx);
            view.salir_de_sala(cx);
        });
        cx.run_until_parked();
        // Lo que llegó tarde no aparece fuera de la sala.
        ana.read_with(cx, |view, _| assert!(nada(view) && view.sala.partida.nota.is_none()));
    }

    #[gpui_kit::test]
    fn a_guest_knows_when_there_is_something_to_watch(cx: &mut TestAppContext) {
        let (ana, beto) = (pantalla(cx, "Ana"), pantalla(cx, "Beto"));
        ana.update(cx, |view, cx| view.abrir_sala(cx));
        hasta(cx, "Ana abre", |cx| nombres(&ana, cx) == ["Ana"]);
        let codigo = codigo(&ana, cx);
        beto.update(cx, |view, cx| {
            view.sala.escribir(Campo::Codigo, &codigo);
            view.entrar_en_sala(cx);
        });
        hasta(cx, "Beto entra", |cx| nombres(&beto, cx).len() == 2);
        assert!(!beto.read_with(cx, |view, _| view.sala.partida.hay));
        let compartida = ana.read_with(cx, |view, _| match &view.sala.estado {
            super::super::Estado::Dentro { conexion, .. } => match &**conexion {
                Conexion::Anfitrion(sala) => sala.share(),
                Conexion::Invitado(_) => None,
            },
            _ => None,
        });
        hasta(cx, "Beto sabe que hay partida", |cx| beto.read_with(cx, |view, _| view.sala.partida.hay));
        drop(compartida);
        hasta(cx, "y que terminó", |cx| !beto.read_with(cx, |view, _| view.sala.partida.hay));
    }
}
