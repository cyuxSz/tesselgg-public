//! Los amigos, y la sala: abrir una y compartir su código, o entrar con el de otro, ver quién está y
//! salir. La ventana nunca espera a la red: todo lo que puede tardar pasa en segundo plano.

mod amigos;
mod partida;

use std::{
    net::Ipv4Addr,
    path::Path,
    sync::{Arc, Weak},
    time::Duration,
};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::profiles::HOST_NAME;
use tessel_net::room::{End, Guest, MAX_PLAYERS, Player, Room, RoomError, local_address};

use super::{SectionsView, shape};
use crate::{
    idioma::{Idioma, sala as i18n},
    perfiles::PerfilesStore,
};

/// Cada cuánto se mira quién está.
const CADA: Duration = Duration::from_millis(500);
/// Las 26 letras, y sitio de sobra para guiones.
const LARGO_CODIGO: usize = 40;
const LARGO_NOMBRE: usize = 32;

enum Conexion {
    Anfitrion(Room),
    Invitado(Guest),
}

impl Conexion {
    /// Puede esperar a la red: no se llama desde el hilo de la ventana.
    fn mirar(&self) -> Visto {
        match self {
            Self::Anfitrion(sala) => Visto { jugadores: sala.players(), hay_partida: false, fin: None },
            Self::Invitado(lugar) => {
                Visto { jugadores: lugar.players(), hay_partida: lugar.sharing(), fin: lugar.end() }
            }
        }
    }

    fn asiento(&self) -> u8 {
        match self {
            Self::Anfitrion(_) => 1,
            Self::Invitado(lugar) => lugar.seat(),
        }
    }
}

struct Visto {
    jugadores: Vec<Player>,
    /// Quien invita comparte una.
    hay_partida: bool,
    fin: Option<End>,
}

#[derive(Default)]
enum Estado {
    #[default]
    Fuera,
    Abriendo,
    Entrando,
    /// Al soltar la conexión se cierra la sala o se sale de ella.
    Dentro { conexion: Arc<Conexion>, jugadores: Vec<Player> },
}

enum Nota {
    SinRed,
    /// La sala de un amigo que invitó.
    SinLlegar,
    Fallo(RoomError),
    Fin(End),
}

impl Nota {
    fn texto(&self, idioma: Idioma) -> String {
        match self {
            Self::SinRed => i18n::SIN_RED.get(idioma).to_owned(),
            Self::SinLlegar => crate::idioma::amigos::SIN_LLEGAR.get(idioma).to_owned(),
            Self::Fallo(error) => i18n::fallo(idioma, error),
            Self::Fin(fin) => i18n::fin(idioma, *fin).to_owned(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Campo {
    Nombre,
    Codigo,
    /// El código de un amigo.
    Amigo,
}

pub(in crate::views) struct Sala {
    estado: Estado,
    /// Cambia al abrir, entrar o salir: lo que llegue de un intento anterior ya no cuenta.
    turno: u64,
    nombre: String,
    codigo: String,
    nota: Option<Nota>,
    copiado: bool,
    partida: partida::Partida,
    amigos: amigos::Amigos,
    perfiles: Option<Entity<PerfilesStore>>,
    /// Uno por [`Campo`].
    focos: Option<[FocusHandle; 3]>,
    direccion: fn() -> Option<Ipv4Addr>,
}

impl Default for Sala {
    fn default() -> Self {
        Self {
            estado: Estado::Fuera,
            turno: 0,
            nombre: String::new(),
            codigo: String::new(),
            nota: None,
            copiado: false,
            partida: Default::default(),
            amigos: Default::default(),
            perfiles: None,
            focos: None,
            direccion: local_address,
        }
    }
}

impl Sala {
    /// Sin carpeta no hay dónde guardar a los amigos.
    pub(in crate::views) fn new(
        perfiles: Entity<PerfilesStore>,
        carpeta: Option<&Path>,
        cx: &mut Context<SectionsView>,
    ) -> Self {
        let focos = [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()].map(|foco| foco.tab_index(0).tab_stop(true));
        Self { perfiles: Some(perfiles), focos: Some(focos), amigos: amigos::Amigos::new(carpeta), ..Self::default() }
    }

    fn foco(&self, campo: Campo) -> Option<&FocusHandle> {
        self.focos.as_ref().map(|focos| &focos[campo as usize])
    }

    fn escribir(&mut self, campo: Campo, texto: &str) {
        self.nota = None;
        match campo {
            Campo::Nombre => {
                let libre = LARGO_NOMBRE.saturating_sub(self.nombre.chars().count());
                self.nombre.extend(texto.chars().filter(|c| !c.is_control()).take(libre));
            }
            Campo::Codigo => {
                let libre = LARGO_CODIGO.saturating_sub(self.codigo.len());
                let letras = texto.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-');
                self.codigo.extend(letras.map(|c| c.to_ascii_uppercase()).take(libre));
            }
            Campo::Amigo => self.amigos.escribir(texto),
        }
    }
}

impl SectionsView {
    /// Hay una sala abierta, o se está entrando en una: cerrar la app la cortaría.
    pub(in crate::views) fn en_sala(&self) -> bool {
        !matches!(self.sala.estado, Estado::Fuera)
    }

    /// El del perfil de quien usa este equipo, si no se escribió otro.
    fn nombre_sugerido(&self, cx: &App) -> String {
        let perfiles = self.sala.perfiles.as_ref().map(|perfiles| perfiles.read(cx));
        let perfil = perfiles.and_then(|perfiles| perfiles.en_asiento(0).or_else(|| perfiles.activo()));
        // El nombre de fábrica no dice quién es, y al entrar en la de otro confunde.
        let perfil = perfil.filter(|perfil| perfil.nickname != HOST_NAME);
        perfil.map_or_else(|| i18n::JUGADOR.get(self.idioma).to_owned(), |perfil| perfil.nickname.clone())
    }

    fn nombre_en_sala(&self, cx: &App) -> String {
        match self.sala.nombre.trim() {
            "" => self.nombre_sugerido(cx),
            nombre => nombre.to_owned(),
        }
    }

    fn abrir_sala(&mut self, cx: &mut Context<Self>) {
        if self.en_sala() {
            return;
        }
        // Un amigo llega por internet aunque no haya una red de casa.
        let sin_red = self.sala.amigos.conectado().then_some(Ipv4Addr::LOCALHOST);
        // Preguntarla puede tardar.
        let direccion = self.sala.direccion;
        let nombre = self.nombre_en_sala(cx);
        self.conectar(Estado::Abriendo, cx, move || {
            let direccion = direccion().or(sin_red).ok_or(Nota::SinRed)?;
            Room::open(direccion, &nombre, MAX_PLAYERS).map(Conexion::Anfitrion).map_err(Nota::Fallo)
        });
    }

    fn entrar_en_sala(&mut self, cx: &mut Context<Self>) {
        if self.en_sala() || self.sala.codigo.is_empty() {
            return;
        }
        let (codigo, nombre) = (self.sala.codigo.clone(), self.nombre_en_sala(cx));
        self.conectar(Estado::Entrando, cx, move || {
            Guest::join(&codigo, &nombre).map(Conexion::Invitado).map_err(Nota::Fallo)
        });
    }

    fn conectar(
        &mut self,
        estado: Estado,
        cx: &mut Context<Self>,
        tarea: impl FnOnce() -> Result<Conexion, Nota> + Send + 'static,
    ) {
        self.sala.turno += 1;
        self.sala.estado = estado;
        self.sala.nota = None;
        self.sala.copiado = false;
        let turno = self.sala.turno;
        let hecho = cx.background_executor().spawn(async move { tarea() });
        cx.spawn(async move |this, cx| {
            let hecho = hecho.await.map(Arc::new);
            let conexion = hecho.as_ref().ok().cloned();
            let vigente = this.update(cx, |this, cx| {
                let vigente = this.sala.turno == turno;
                if vigente {
                    match hecho {
                        Ok(conexion) => this.dentro(conexion, cx),
                        Err(nota) => {
                            this.sala.estado = Estado::Fuera;
                            this.sala.amigos.olvidar_invitacion();
                            this.sala.nota = Some(nota);
                        }
                    }
                    cx.notify();
                }
                vigente
            });
            // Se canceló mientras tanto. Soltarla espera a la red.
            if !vigente.unwrap_or(false) {
                cx.background_executor().spawn(async move { drop(conexion) }).detach();
            }
        })
        .detach();
        cx.notify();
    }

    fn dentro(&mut self, conexion: Arc<Conexion>, cx: &mut Context<Self>) {
        self.sala.codigo.clear();
        self.seguir_sala(Arc::downgrade(&conexion), cx);
        self.sala.estado = Estado::Dentro { conexion, jugadores: Vec::new() };
        self.sala_con_amigos();
        self.buscar_mando(cx);
    }

    /// Mira quién está mientras dure. No la sujeta: al salir se cierra enseguida.
    fn seguir_sala(&self, conexion: Weak<Conexion>, cx: &mut Context<Self>) {
        let turno = self.sala.turno;
        cx.spawn(async move |this, cx| {
            let fondo = cx.background_executor().clone();
            while let Some(conexion) = conexion.upgrade() {
                let visto = fondo.spawn(async move { conexion.mirar() }).await;
                if !this.update(cx, |this, cx| this.visto(turno, visto, cx)).unwrap_or(false) {
                    return;
                }
                fondo.timer(CADA).await;
            }
        })
        .detach();
    }

    /// Falso si ya no hay que seguir mirando.
    fn visto(&mut self, turno: u64, Visto { jugadores, hay_partida, fin }: Visto, cx: &mut Context<Self>) -> bool {
        if self.sala.turno != turno {
            return false;
        }
        if let Some(fin) = fin {
            self.salir_de_sala(cx);
            self.sala.nota = Some(Nota::Fin(fin));
            return false;
        }
        if let Estado::Dentro { jugadores: antes, .. } = &mut self.sala.estado
            && *antes != jugadores
        {
            *antes = jugadores;
            cx.notify();
        }
        let (cambio, viejo) = self.sala.partida.mirar(hay_partida);
        if let Some(viejo) = viejo {
            self.soltar_partida(viejo, cx);
        } else if cambio {
            cx.notify();
        }
        true
    }

    /// Cierra la propia, sale de la de otro o deja de intentarlo.
    fn salir_de_sala(&mut self, cx: &mut Context<Self>) {
        self.sala.turno += 1;
        self.sala.nota = None;
        self.sala.copiado = false;
        let partida = self.sala.partida.soltar();
        self.sala.partida.hay = false;
        if let Estado::Dentro { conexion, .. } = std::mem::take(&mut self.sala.estado) {
            // Primero la partida: usa la conexión.
            cx.background_executor().spawn(async move { drop((partida, conexion)) }).detach();
        }
        self.sala.amigos.olvidar_invitacion();
        self.sala_con_amigos();
        cx.notify();
    }

    fn copiar_codigo(&mut self, cx: &mut Context<Self>) {
        if let Estado::Dentro { conexion, .. } = &self.sala.estado
            && let Conexion::Anfitrion(sala) = &**conexion
        {
            cx.write_to_clipboard(ClipboardItem::new_string(sala.code().to_owned()));
            self.sala.copiado = true;
            cx.notify();
        }
    }

    fn pegar_en(&mut self, campo: Campo, cx: &mut Context<Self>) {
        if let Some(texto) = cx.read_from_clipboard().and_then(|item| item.text()) {
            match campo {
                Campo::Nombre => {}
                Campo::Codigo => self.sala.codigo.clear(),
                Campo::Amigo => self.sala.amigos.codigo.clear(),
            }
            self.sala.escribir(campo, &texto);
            cx.notify();
        }
    }

    /// Falso si la tecla no es de este campo.
    fn tecla(&mut self, campo: Campo, ev: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let ks = &ev.keystroke;
        if ks.modifiers.secondary(cx) && ks.key.eq_ignore_ascii_case("v") {
            self.pegar_en(campo, cx);
        } else if ks.modifiers.secondary(cx) || ks.modifiers.alt {
            return false;
        } else if ks.key == "backspace" {
            match campo {
                Campo::Nombre => self.sala.nombre.pop(),
                Campo::Codigo => self.sala.codigo.pop(),
                Campo::Amigo => self.sala.amigos.codigo.pop(),
            };
            self.sala.nota = None;
            cx.notify();
        } else if ks.key == "enter" && campo == Campo::Codigo {
            self.entrar_en_sala(cx);
        } else if ks.key == "enter" && campo == Campo::Amigo {
            self.agregar_amigo(cx);
        } else if let Some(texto) =
            ks.key_char.as_deref().filter(|texto| ks.key != "tab" && !texto.chars().any(char::is_control))
        {
            self.sala.escribir(campo, texto);
            cx.notify();
        } else {
            return false;
        }
        true
    }

    fn render_campo(
        &self,
        campo: Campo,
        guia: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = self.palette;
        let (id, etiqueta, valor) = match campo {
            Campo::Nombre => ("sala-nombre", i18n::NOMBRE, &self.sala.nombre),
            Campo::Codigo => ("sala-codigo", i18n::CODIGO, &self.sala.codigo),
            Campo::Amigo => ("amigo-codigo", crate::idioma::amigos::CODIGO, &self.sala.amigos.codigo),
        };
        let foco = self.sala.foco(campo).cloned();
        let activo = foco.as_ref().is_some_and(|foco| foco.is_focused(window));
        let vacio = valor.is_empty();
        div()
            .id(id)
            .role(Role::TextInput)
            .aria_label(etiqueta.get(self.idioma))
            .when_some(foco, |el, foco| el.track_focus(&foco))
            .flex()
            .flex_1()
            .min_w(px(180.))
            .items_center()
            .h(px(42.))
            .px(px(13.))
            .rounded(px(p.radio(shape::CONTROL)))
            .overflow_hidden()
            .border_2()
            .border_color(rgb(if activo { p.accent } else { p.border }))
            .bg(rgb(p.surface_2))
            .cursor_text()
            .text_size(px(15.))
            .whitespace_nowrap()
            .text_color(rgb(if vacio { p.ink_muted } else { p.ink }))
            // Con el cursor dentro y sin escribir, la guía no se confunde con lo escrito.
            .when(!(vacio && activo), |el| el.child(if vacio { guia } else { valor.clone() }))
            .when(activo, |el| {
                el.child(div().flex_shrink_0().ml(px(1.)).w(px(2.)).h(px(18.)).bg(rgb(p.accent_text)))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if let Some(foco) = this.sala.foco(campo) {
                        foco.focus(window, cx);
                    }
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, ev: &KeyDownEvent, _, cx| {
                if this.tecla(campo, ev, cx) {
                    cx.stop_propagation();
                }
            }))
    }

    /// Todavía sin sala: abrir una o entrar en la de otro.
    fn render_fuera(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let idioma = self.idioma;
        let p = self.palette;
        let fila = || div().flex().flex_wrap().items_center().gap(px(9.));
        let tarjeta = |titulo: &'static str, texto: &'static str| {
            self.tarjeta()
                .flex_1()
                .min_w(px(280.))
                .child(self.titulo(titulo, 17.))
                .child(self.texto(texto, p.ink_muted))
        };
        let esperando = match self.sala.estado {
            Estado::Abriendo => Some(i18n::ABRIENDO),
            Estado::Entrando => Some(i18n::ENTRANDO),
            _ => None,
        };
        if let Some(texto) = esperando {
            return div().flex().flex_col().gap(px(14.)).child(
                self.tarjeta().child(
                    fila()
                        .justify_between()
                        .child(self.titulo(texto.get(idioma), 15.))
                        .child(self.boton_si(true, "sala-cancelar", i18n::CANCELAR.get(idioma), false, cx, Self::salir_de_sala)),
                ),
            );
        }
        let nombre = self
            .tarjeta()
            .child(self.titulo(i18n::NOMBRE.get(idioma), 14.))
            .child(fila().child(self.render_campo(Campo::Nombre, self.nombre_sugerido(cx), window, cx)));
        let crear = tarjeta(i18n::CREAR_TITULO.get(idioma), i18n::CREAR_TEXTO.get(idioma)).child(
            fila().mt_auto().child(self.boton_si(true, "sala-abrir", i18n::CREAR.get(idioma), true, cx, Self::abrir_sala)),
        );
        let listo = !self.sala.codigo.is_empty();
        let entrar = tarjeta(i18n::ENTRAR_TITULO.get(idioma), i18n::ENTRAR_TEXTO.get(idioma)).child(
            fila()
                .child(self.render_campo(Campo::Codigo, i18n::CODIGO.get(idioma).to_owned(), window, cx))
                .child(self.boton_si(true, "sala-pegar", i18n::PEGAR.get(idioma), false, cx, |this, cx| {
                    this.pegar_en(Campo::Codigo, cx);
                }))
                .child(self.boton_si(listo, "sala-entrar", i18n::ENTRAR.get(idioma), true, cx, Self::entrar_en_sala)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(nombre)
            .child(div().flex().flex_wrap().gap(px(14.)).child(crear).child(entrar))
    }

    fn render_dentro(&self, conexion: &Conexion, jugadores: &[Player], cx: &mut Context<Self>) -> Div {
        let idioma = self.idioma;
        let p = self.palette;
        let salir = |texto: &'static str, cx: &mut Context<Self>| {
            self.boton_si(true, "sala-salir", texto, false, cx, Self::salir_de_sala)
        };
        let cabeza = match conexion {
            Conexion::Anfitrion(sala) => self
                .tarjeta()
                .child(self.titulo(i18n::TU_SALA.get(idioma), 17.))
                .child(self.texto(i18n::COMPARTE.get(idioma), p.ink_muted))
                .child(
                    div()
                        .id("sala-tu-codigo")
                        .aria_label(i18n::CODIGO.get(idioma))
                        .w_full()
                        .px(px(14.))
                        .py(px(12.))
                        .rounded(px(p.radio(shape::CONTROL)))
                        .bg(rgb(p.surface_2))
                        .text_center()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(FontWeight::BOLD)
                        .child(sala.code().to_owned()),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(9.))
                        .child(self.boton_si(
                            true,
                            "sala-copiar",
                            if self.sala.copiado { i18n::COPIADO } else { i18n::COPIAR }.get(idioma),
                            true,
                            cx,
                            Self::copiar_codigo,
                        ))
                        .child(salir(i18n::CERRAR.get(idioma), cx)),
                ),
            Conexion::Invitado(_) => {
                let titulo = jugadores.first().map(|anfitrion| i18n::sala_de(idioma, &anfitrion.name));
                self.tarjeta()
                    .children(titulo.map(|titulo| self.titulo(titulo, 17.)))
                    .child(div().flex().child(salir(i18n::SALIR.get(idioma), cx)))
            }
        };
        let propio = conexion.asiento();
        let filas = jugadores.iter().map(|jugador| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_h(px(34.))
                .child(self.pill_jugador(jugador.seat))
                .child(div().min_w(px(0.)).truncate().text_size(px(15.)).font_weight(FontWeight::BOLD).child(jugador.name.clone()))
                .when(jugador.seat == propio, |el| el.child(self.pill(i18n::TU.get(idioma), p.ok)))
                .when(jugador.seat == 1, |el| el.child(self.pill(i18n::ANFITRION.get(idioma), p.accent_text)))
        });
        let quien = self
            .tarjeta()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(9.))
                    .child(self.titulo(i18n::QUIEN_ESTA.get(idioma), 17.))
                    .child(self.counter(i18n::cuantos(idioma, jugadores.len(), MAX_PLAYERS))),
            )
            .children(filas);
        div().flex().flex_col().gap(px(14.)).child(cabeza).child(self.render_partida(conexion, jugadores, cx)).child(quien)
    }

    fn pill_jugador(&self, asiento: u8) -> Div {
        let p = self.palette;
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(p.radio(7.)))
            .bg(rgb(p.surface_2))
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(p.ink))
            .child(format!("P{asiento}"))
    }

    pub(super) fn render_sala(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.idioma;
        let p = self.palette;
        let nota = self.sala.nota.as_ref().map(|nota| {
            let color = if matches!(nota, Nota::Fin(End::Closed)) { p.ink } else { p.danger };
            self.tarjeta().child(self.texto(nota.texto(idioma), color))
        });
        let cuerpo = match &self.sala.estado {
            Estado::Dentro { conexion, jugadores } => self.render_dentro(conexion, jugadores, cx),
            _ => self.render_fuera(window, cx),
        };
        let amigos = self.render_amigos(window, cx);
        // Con una sala abierta, primero la sala.
        let (antes, despues) = if self.en_sala() { (None, amigos) } else { (amigos, None) };
        self.page("sala-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(900.))
                .gap(px(14.))
                .child(self.heading(i18n::TITULO.get(idioma), i18n::SUBTITULO.get(idioma)))
                .children(nota)
                .children(antes)
                .child(cuerpo)
                .children(despues),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{Palette, Section}, *};
    use ::core::prelude::v1::test;

    pub(super) fn pantalla(cx: &mut TestAppContext, nombre: &str) -> Entity<SectionsView> {
        cx.new(|_| {
            let mut view = SectionsView::new(Section::Friends, Palette::for_preset(&Default::default(), true));
            view.sala.direccion = || Some(Ipv4Addr::LOCALHOST);
            view.sala.nombre = nombre.to_owned();
            view
        })
    }

    /// Los hilos de la sala son de verdad y el reloj de la ventana no: se adelanta hasta que pase.
    pub(super) fn hasta(cx: &mut TestAppContext, que: &str, listo: impl Fn(&mut TestAppContext) -> bool) {
        for _ in 0..1000 {
            cx.executor().advance_clock(CADA);
            cx.run_until_parked();
            if listo(cx) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no pasó: {que}");
    }

    pub(super) fn nombres(view: &Entity<SectionsView>, cx: &TestAppContext) -> Vec<String> {
        view.read_with(cx, |view, _| match &view.sala.estado {
            Estado::Dentro { jugadores, .. } => jugadores.iter().map(|jugador| jugador.name.clone()).collect(),
            _ => Vec::new(),
        })
    }

    pub(super) fn codigo(view: &Entity<SectionsView>, cx: &TestAppContext) -> String {
        view.read_with(cx, |view, _| match &view.sala.estado {
            Estado::Dentro { conexion, .. } => match &**conexion {
                Conexion::Anfitrion(sala) => sala.code().to_owned(),
                Conexion::Invitado(_) => panic!("no es quien invita"),
            },
            _ => panic!("no hay sala"),
        })
    }

    #[gpui_kit::test]
    fn two_screens_share_a_room_from_opening_to_closing(cx: &mut TestAppContext) {
        let (ana, beto) = (pantalla(cx, "Ana"), pantalla(cx, "  Beto "));
        ana.update(cx, |view, cx| view.abrir_sala(cx));
        hasta(cx, "Ana abre", |cx| nombres(&ana, cx) == ["Ana"]);
        assert!(ana.read_with(cx, |view, _| view.en_sala()));

        // El código viaja por el portapapeles, y pegarlo reemplaza lo escrito.
        ana.update(cx, |view, cx| view.copiar_codigo(cx));
        beto.update(cx, |view, cx| {
            view.sala.escribir(Campo::Codigo, "otra cosa");
            view.pegar_en(Campo::Codigo, cx);
            assert_eq!(view.sala.codigo, codigo_de(cx));
            view.entrar_en_sala(cx);
        });
        for view in [&ana, &beto] {
            hasta(cx, "se ven", |cx| nombres(view, cx) == ["Ana", "Beto"]);
        }

        // Beto sale: Ana sigue con su sala y su lugar queda libre.
        beto.update(cx, |view, cx| view.salir_de_sala(cx));
        assert!(!beto.read_with(cx, |view, _| view.en_sala()));
        hasta(cx, "Beto sale", |cx| nombres(&ana, cx) == ["Ana"]);

        // Vuelve con el mismo código, y Ana la cierra: él se entera.
        let mismo = codigo(&ana, cx);
        beto.update(cx, |view, cx| {
            view.sala.escribir(Campo::Codigo, &mismo.to_lowercase());
            view.entrar_en_sala(cx);
        });
        hasta(cx, "Beto vuelve", |cx| nombres(&beto, cx) == ["Ana", "Beto"]);
        ana.update(cx, |view, cx| view.salir_de_sala(cx));
        hasta(cx, "Beto se entera", |cx| !beto.read_with(cx, |view, _| view.en_sala()));
        beto.read_with(cx, |view, _| assert!(matches!(view.sala.nota, Some(Nota::Fin(End::Closed)))));
    }

    fn codigo_de(cx: &App) -> String {
        cx.read_from_clipboard().and_then(|item| item.text()).unwrap()
    }

    #[gpui_kit::test]
    fn a_wrong_code_or_no_network_is_explained_and_can_be_retried(cx: &mut TestAppContext) {
        let view = pantalla(cx, "");
        // Sin escribir nada no se intenta.
        view.update(cx, |view, cx| view.entrar_en_sala(cx));
        assert!(!view.read_with(cx, |view, _| view.en_sala()));
        view.update(cx, |view, cx| {
            view.sala.escribir(Campo::Codigo, "hola");
            view.entrar_en_sala(cx);
        });
        hasta(cx, "falla", |cx| view.read_with(cx, |view, _| view.sala.nota.is_some()));
        view.read_with(cx, |view, _| {
            assert!(matches!(view.sala.nota, Some(Nota::Fallo(RoomError::BadCode))));
            // Lo escrito sigue ahí para corregirlo.
            assert!(view.sala.codigo == "HOLA" && !view.en_sala());
        });
        view.update(cx, |view, cx| {
            view.sala.direccion = || None;
            view.abrir_sala(cx);
        });
        hasta(cx, "avisa", |cx| {
            view.read_with(cx, |view, _| matches!(view.sala.nota, Some(Nota::SinRed)) && !view.en_sala())
        });
        // Al arreglarse la red, se abre. Sin nombre ni perfil se entra con uno cualquiera.
        view.update(cx, |view, cx| {
            view.sala.direccion = || Some(Ipv4Addr::LOCALHOST);
            view.abrir_sala(cx);
        });
        hasta(cx, "abre", |cx| nombres(&view, cx) == [i18n::JUGADOR.get(Idioma::En)]);
    }

    #[gpui_kit::test]
    fn a_cancelled_attempt_never_leaves_you_inside(cx: &mut TestAppContext) {
        let ana = pantalla(cx, "Ana");
        ana.update(cx, |view, cx| view.abrir_sala(cx));
        hasta(cx, "Ana abre", |cx| nombres(&ana, cx) == ["Ana"]);
        let codigo = codigo(&ana, cx);
        let beto = pantalla(cx, "Beto");
        beto.update(cx, |view, cx| {
            view.sala.escribir(Campo::Codigo, &codigo);
            view.entrar_en_sala(cx);
            assert!(view.en_sala());
            view.salir_de_sala(cx);
        });
        cx.run_until_parked();
        assert!(!beto.read_with(cx, |view, _| view.en_sala()));
        // Aunque llegara a entrar, su lugar queda libre.
        hasta(cx, "Ana sigue sola", |cx| nombres(&ana, cx) == ["Ana"]);
        // Dos veces seguidas no abren dos salas.
        ana.update(cx, |view, cx| view.abrir_sala(cx));
        assert_eq!(self::codigo(&ana, cx), codigo);
    }

    #[test]
    fn the_fields_only_take_what_fits() {
        let mut sala = Sala::default();
        sala.escribir(Campo::Codigo, " ab12-\ncd34 ñ!");
        assert_eq!(sala.codigo, "AB12-CD34");
        sala.escribir(Campo::Codigo, &"x".repeat(100));
        assert_eq!(sala.codigo.len(), LARGO_CODIGO);
        sala.escribir(Campo::Nombre, &format!("Ñandú\t{}", "a".repeat(100)));
        assert!(sala.nombre.starts_with("Ñandúa") && sala.nombre.chars().count() == LARGO_NOMBRE);
    }
}
