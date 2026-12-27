//! La lista de amigos: agregarlos, ver quién está, invitarlos y entrar con ellos. No se conecta a nada
//! hasta que se pide, y luego se acuerda.

use std::path::PathBuf;

use tessel_net::online::{EndpointId, FriendView, Online, OnlineError, Overview, Presence, Reach, connects_by_itself, short};

use super::*;
use crate::idioma::amigos as i18n;

/// Las 56 letras, y sitio de sobra para guiones.
const LARGO: usize = 70;

#[derive(Default)]
enum Linea {
    #[default]
    Apagada,
    Conectando,
    /// Soltarlo espera a la red: siempre en segundo plano.
    Encendida(Arc<Online>),
}

pub(super) struct Amigos {
    carpeta: Option<PathBuf>,
    linea: Linea,
    /// Cambia al conectar o desconectar: lo que llegue de antes ya no cuenta.
    turno: u64,
    vista: Overview,
    pub(super) codigo: String,
    copiado: bool,
    nota: Option<OnlineError>,
    sin_guardar: bool,
    /// Se pulsó **Quitar** una vez.
    quitando: Option<EndpointId>,
    /// A quien se invita en cuanto abra la sala.
    por_invitar: Option<EndpointId>,
    alcance: Reach,
}

impl Default for Amigos {
    fn default() -> Self {
        Self {
            carpeta: None,
            linea: Linea::Apagada,
            turno: 0,
            vista: Overview::default(),
            codigo: String::new(),
            copiado: false,
            nota: None,
            sin_guardar: false,
            quitando: None,
            por_invitar: None,
            alcance: Reach::Internet,
        }
    }
}

impl Amigos {
    pub(super) fn new(carpeta: Option<&Path>) -> Self {
        Self { carpeta: carpeta.map(|carpeta| carpeta.join("amigos")), ..Self::default() }
    }

    fn online(&self) -> Option<&Arc<Online>> {
        match &self.linea {
            Linea::Encendida(online) => Some(online),
            _ => None,
        }
    }

    pub(super) fn conectado(&self) -> bool {
        self.online().is_some()
    }

    pub(super) fn olvidar_invitacion(&mut self) {
        self.por_invitar = None;
    }

    pub(super) fn escribir(&mut self, texto: &str) {
        self.nota = None;
        let libre = LARGO.saturating_sub(self.codigo.len());
        let letras = texto.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-');
        self.codigo.extend(letras.map(|c| c.to_ascii_uppercase()).take(libre));
    }
}

fn nombre(idioma: Idioma, id: &EndpointId, nombre: &str) -> String {
    if nombre.is_empty() { i18n::sin_nombre(idioma, &short(id)) } else { nombre.to_owned() }
}

impl SectionsView {
    /// Si la última vez se quedó conectado, se conecta solo.
    pub(in crate::views) fn amigos_al_abrir(&mut self, cx: &mut Context<Self>) {
        let Some(carpeta) = self.sala.amigos.carpeta.clone() else { return };
        let quiere = cx.background_executor().spawn(async move { connects_by_itself(&carpeta) });
        cx.spawn(async move |this, cx| {
            if quiere.await {
                let _ = this.update(cx, |this, cx| this.conectar_amigos(cx));
            }
        })
        .detach();
    }

    fn conectar_amigos(&mut self, cx: &mut Context<Self>) {
        let nombre = self.nombre_en_sala(cx);
        let amigos = &mut self.sala.amigos;
        let Some(carpeta) = amigos.carpeta.clone().filter(|_| matches!(amigos.linea, Linea::Apagada)) else { return };
        amigos.turno += 1;
        amigos.linea = Linea::Conectando;
        amigos.sin_guardar = false;
        amigos.nota = None;
        let (turno, alcance) = (amigos.turno, amigos.alcance);
        let hecho = cx.background_executor().spawn(async move { Online::start(&carpeta, &nombre, alcance).map(Arc::new) });
        cx.spawn(async move |this, cx| {
            let hecho = hecho.await;
            let sobra = hecho.as_ref().ok().cloned();
            let _ = this.update(cx, |this, cx| {
                if this.sala.amigos.turno != turno {
                    return;
                }
                match hecho {
                    Ok(online) => {
                        this.seguir_amigos(Arc::downgrade(&online), cx);
                        this.sala.amigos.linea = Linea::Encendida(online);
                        this.sala_con_amigos();
                    }
                    Err(error) => {
                        this.sala.amigos.linea = Linea::Apagada;
                        this.sala.amigos.nota = Some(error);
                    }
                }
                cx.notify();
            });
            // Si se desconectó mientras tanto, esta era la última.
            cx.background_executor().spawn(async move { drop(sobra) }).detach();
        })
        .detach();
        cx.notify();
    }

    fn desconectar_amigos(&mut self, cx: &mut Context<Self>) {
        let amigos = &mut self.sala.amigos;
        amigos.turno += 1;
        amigos.vista = Overview::default();
        (amigos.nota, amigos.quitando, amigos.por_invitar, amigos.copiado) = (None, None, None, false);
        if let Linea::Encendida(online) = std::mem::take(&mut amigos.linea) {
            let turno = amigos.turno;
            let hecho = cx.background_executor().spawn(async move { online.forget_connection() });
            cx.spawn(async move |this, cx| {
                if hecho.await.is_err() {
                    let _ = this.update(cx, |this, cx| {
                        if this.sala.amigos.turno == turno {
                            this.sala.amigos.sin_guardar = true;
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
        cx.notify();
    }

    /// Mira quién está mientras siga conectado. No lo sujeta.
    fn seguir_amigos(&self, online: Weak<Online>, cx: &mut Context<Self>) {
        let turno = self.sala.amigos.turno;
        cx.spawn(async move |this, cx| {
            let fondo = cx.background_executor().clone();
            while let Some(online) = online.upgrade() {
                let Ok(nombre) = this.update(cx, |this, cx| this.nombre_en_sala(cx)) else { return };
                let vista = fondo
                    .spawn(async move {
                        online.set_name(&nombre);
                        online.overview()
                    })
                    .await;
                let sigue = this.update(cx, |this, cx| {
                    let amigos = &mut this.sala.amigos;
                    if amigos.turno == turno && amigos.vista != vista {
                        amigos.vista = vista;
                        cx.notify();
                    }
                    amigos.turno == turno
                });
                if !sigue.unwrap_or(false) {
                    return;
                }
                fondo.timer(CADA).await;
            }
        })
        .detach();
    }

    /// Dice a los amigos qué sala hay ahora, e invita a quien esperaba a que abriera.
    pub(super) fn sala_con_amigos(&mut self) {
        let Some(online) = self.sala.amigos.online().cloned() else { return };
        match &self.sala.estado {
            Estado::Dentro { conexion, .. } => {
                if let Conexion::Anfitrion(sala) = &**conexion {
                    online.host(Some(sala.code()));
                    if let Some(id) = self.sala.amigos.por_invitar.take() {
                        online.invite(id);
                    }
                }
            }
            _ => online.host(None),
        }
    }

    /// Cambia la lista, que se guarda en disco.
    fn con_amigos(&mut self, cx: &mut Context<Self>, tarea: impl FnOnce(&Online) -> Result<(), OnlineError> + Send + 'static) {
        let Some(online) = self.sala.amigos.online().cloned() else { return };
        self.sala.amigos.nota = None;
        self.sala.amigos.quitando = None;
        let turno = self.sala.amigos.turno;
        let hecho = cx.background_executor().spawn(async move { (tarea(&online), online.overview()) });
        cx.spawn(async move |this, cx| {
            let (hecho, vista) = hecho.await;
            let _ = this.update(cx, |this, cx| {
                if this.sala.amigos.turno == turno {
                    this.sala.amigos.nota = hecho.err();
                    this.sala.amigos.vista = vista;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn agregar_amigo(&mut self, cx: &mut Context<Self>) {
        if !self.sala.amigos.conectado() || self.sala.amigos.codigo.is_empty() {
            return;
        }
        let codigo = std::mem::take(&mut self.sala.amigos.codigo);
        self.con_amigos(cx, move |online| online.add(&codigo));
    }

    fn quitar_amigo(&mut self, id: EndpointId, cx: &mut Context<Self>) {
        if self.sala.amigos.quitando == Some(id) {
            self.con_amigos(cx, move |online| online.remove(id));
        } else {
            self.sala.amigos.quitando = Some(id);
            cx.notify();
        }
    }

    /// Sin sala abierta, la abre primero.
    fn invitar_amigo(&mut self, id: EndpointId, cx: &mut Context<Self>) {
        self.sala.amigos.por_invitar = Some(id);
        if self.en_sala() {
            self.sala_con_un_invitado_mas(id);
        } else {
            self.abrir_sala(cx);
        }
        cx.notify();
    }

    fn sala_con_un_invitado_mas(&mut self, id: EndpointId) {
        // Si la sala todavía está abriendo, se le invita al terminar.
        if matches!(self.sala.estado, Estado::Dentro { .. }) {
            self.sala.amigos.por_invitar = None;
            if let Some(online) = self.sala.amigos.online() {
                online.invite(id);
            }
        }
    }

    fn entrar_con_amigo(&mut self, id: EndpointId, cx: &mut Context<Self>) {
        let Some(online) = self.sala.amigos.online().cloned().filter(|_| !self.en_sala()) else { return };
        let nombre = self.nombre_en_sala(cx);
        self.conectar(Estado::Entrando, cx, move || {
            online.join(id, &nombre).map(Conexion::Invitado).map_err(|error| match error {
                RoomError::Unreachable | RoomError::Refused => Nota::SinLlegar,
                error => Nota::Fallo(error),
            })
        });
    }

    fn copiar_codigo_de_amigo(&mut self, cx: &mut Context<Self>) {
        if let Some(online) = self.sala.amigos.online() {
            cx.write_to_clipboard(ClipboardItem::new_string(online.code().to_owned()));
            self.sala.amigos.copiado = true;
            cx.notify();
        }
    }

    /// `None` si no hay dónde guardarlos.
    pub(super) fn render_amigos(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let idioma = self.idioma;
        let p = self.palette;
        let amigos = &self.sala.amigos;
        amigos.carpeta.as_ref()?;
        let fila = || div().flex().flex_wrap().items_center().gap(px(9.));
        let nota = amigos.nota.as_ref().map(|error| self.texto(i18n::fallo(idioma, error), p.danger));
        let online = match &amigos.linea {
            Linea::Encendida(online) => online,
            linea => {
                let listo = matches!(linea, Linea::Apagada);
                let texto = if listo { i18n::CONECTAR } else { i18n::CONECTANDO };
                return Some(
                    self.tarjeta()
                        .child(self.titulo(i18n::TITULO.get(idioma), 17.))
                        .child(self.texto(i18n::TEXTO.get(idioma), p.ink))
                        .child(self.texto(i18n::PRIVACIDAD.get(idioma), p.ink_muted))
                        .children(nota)
                        .when(amigos.sin_guardar, |el| el.child(self.texto(i18n::SIN_GUARDAR.get(idioma), p.danger)))
                        .child(fila().child(self.boton_si(listo, "amigos-conectar", texto.get(idioma), true, cx, Self::conectar_amigos))),
                );
            }
        };
        let en_linea = amigos.vista.friends.iter().filter(|amigo| matches!(amigo.presence, Presence::Online { .. })).count();
        let solicitudes: Vec<_> = amigos.vista.requests.iter().map(|(id, dicho)| {
            let id = *id;
            self.fila_de_amigo(nombre(idioma, &id, dicho))
                .child(self.pill(i18n::QUIERE.get(idioma), p.accent_text))
                .child(self.boton_si(true, SharedString::from(format!("amigo-aceptar-{id}")), i18n::ACEPTAR.get(idioma), true, cx, move |this, cx| {
                    this.con_amigos(cx, move |online| online.accept(id));
                }))
                .child(self.boton_si(true, SharedString::from(format!("amigo-rechazar-{id}")), i18n::RECHAZAR.get(idioma), false, cx, move |this, cx| {
                    this.con_amigos(cx, move |online| online.reject(id));
                }))
        }).collect();
        let filas: Vec<_> = amigos.vista.friends.iter().map(|amigo| self.render_amigo(amigo, cx)).collect();
        let vacio = (filas.is_empty() && solicitudes.is_empty()).then(|| self.texto(i18n::NADIE.get(idioma), p.ink_muted));
        let copiar = if amigos.copiado { super::i18n::COPIADO } else { super::i18n::COPIAR };
        Some(
            self.tarjeta()
                .child(
                    fila()
                        .justify_between()
                        .child(self.titulo(i18n::TITULO.get(idioma), 17.))
                        .child(self.counter(i18n::cuantos(idioma, en_linea, filas.len()))),
                )
                .children(nota)
                .children(solicitudes)
                .children(filas)
                .children(vacio)
                .child(
                    fila()
                        .child(self.render_campo(Campo::Amigo, i18n::CODIGO.get(idioma).to_owned(), window, cx))
                        .child(self.boton_si(true, "amigo-pegar", super::i18n::PEGAR.get(idioma), false, cx, |this, cx| {
                            this.pegar_en(Campo::Amigo, cx);
                        }))
                        .child(self.boton_si(!amigos.codigo.is_empty(), "amigo-agregar", i18n::AGREGAR.get(idioma), true, cx, Self::agregar_amigo)),
                )
                .child(self.titulo(i18n::TU_CODIGO.get(idioma), 14.))
                .child(self.texto(i18n::TU_CODIGO_TEXTO.get(idioma), p.ink_muted))
                .child(
                    div()
                        .id("amigos-tu-codigo")
                        .aria_label(i18n::TU_CODIGO.get(idioma))
                        .w_full()
                        .px(px(14.))
                        .py(px(10.))
                        .rounded(px(p.radio(shape::CONTROL)))
                        .bg(rgb(p.surface_2))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(online.code().to_owned()),
                )
                .child(
                    fila()
                        .child(self.boton_si(true, "amigos-copiar", copiar.get(idioma), true, cx, Self::copiar_codigo_de_amigo))
                        .child(self.boton_si(true, "amigos-desconectar", i18n::DESCONECTAR.get(idioma), false, cx, Self::desconectar_amigos)),
                ),
        )
    }

    fn fila_de_amigo(&self, nombre: String) -> Div {
        let p = self.palette;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(9.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(p.surface_2))
            .child(div().flex_1().min_w(px(120.)).truncate().text_size(px(15.)).font_weight(FontWeight::BOLD).child(nombre))
    }

    fn render_amigo(&self, amigo: &FriendView, cx: &mut Context<Self>) -> Div {
        let idioma = self.idioma;
        let p = self.palette;
        let id = amigo.id;
        let (estado, color) = match amigo.presence {
            _ if amigo.invites => (i18n::TE_INVITA, p.accent_text),
            Presence::Online { direct: true } => (i18n::EN_LINEA, p.ok),
            Presence::Online { direct: false } => (i18n::CON_REPETIDOR, p.ok),
            Presence::Asked => (i18n::SIN_ACEPTAR, p.ink_muted),
            Presence::Offline => (i18n::SIN_CONEXION, p.ink_muted),
        };
        let anfitrion = matches!(&self.sala.estado, Estado::Dentro { conexion, .. } if matches!(&**conexion, Conexion::Anfitrion(_)));
        let puede = matches!(amigo.presence, Presence::Online { .. }) && (anfitrion || !self.en_sala());
        let boton = |que: &str| SharedString::from(format!("amigo-{que}-{id}"));
        let entrar = (amigo.invites && !self.en_sala()).then(|| {
            self.boton_si(true, boton("entrar"), i18n::ENTRAR.get(idioma), true, cx, move |this, cx| this.entrar_con_amigo(id, cx))
        });
        let invitar = puede.then(|| {
            let texto = if amigo.invited { i18n::INVITADO } else { i18n::INVITAR };
            self.boton_si(!amigo.invited, boton("invitar"), texto.get(idioma), !amigo.invites, cx, move |this, cx| {
                this.invitar_amigo(id, cx);
            })
        });
        let quitar = if self.sala.amigos.quitando == Some(id) { i18n::SEGURO } else { i18n::QUITAR };
        self.fila_de_amigo(nombre(idioma, &id, &amigo.name))
            .child(self.pill(estado.get(idioma), color))
            .children(entrar)
            .children(invitar)
            .child(self.boton_si(true, boton("quitar"), quitar.get(idioma), false, cx, move |this, cx| this.quitar_amigo(id, cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::{super::tests::{hasta, nombres, pantalla}, *};
    use ::core::prelude::v1::test;

    fn conectada(cx: &mut TestAppContext, nombre: &str, carpeta: &Path) -> Entity<SectionsView> {
        let view = pantalla(cx, nombre);
        view.update(cx, |view, cx| {
            view.sala.amigos = Amigos { alcance: Reach::SameProcess, ..Amigos::new(Some(carpeta)) };
            view.conectar_amigos(cx);
        });
        hasta(cx, "se conecta", |cx| view.read_with(cx, |view, _| view.sala.amigos.conectado()));
        view
    }

    #[gpui_kit::test]
    fn two_friends_add_invite_and_play_without_sharing_a_room_code(cx: &mut TestAppContext) {
        let (una, otra) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let ana = conectada(cx, "Ana", una.path());
        let beto = conectada(cx, "Beto", otra.path());

        // El código viaja por el portapapeles.
        beto.update(cx, |view, cx| view.copiar_codigo_de_amigo(cx));
        ana.update(cx, |view, cx| {
            view.pegar_en(Campo::Amigo, cx);
            view.agregar_amigo(cx);
        });
        hasta(cx, "llega la solicitud", |cx| beto.read_with(cx, |view, _| view.sala.amigos.vista.requests.len() == 1));
        beto.update(cx, |view, cx| {
            let (id, nombre) = view.sala.amigos.vista.requests[0].clone();
            assert_eq!(nombre, "Ana");
            view.con_amigos(cx, move |online| online.accept(id));
        });
        for view in [&ana, &beto] {
            hasta(cx, "se ven", |cx| {
                view.read_with(cx, |view, _| {
                    view.sala.amigos.vista.friends.first().is_some_and(|amigo| matches!(amigo.presence, Presence::Online { .. }))
                })
            });
        }

        // Invitar sin sala la abre.
        ana.update(cx, |view, cx| view.invitar_amigo(view.sala.amigos.vista.friends[0].id, cx));
        hasta(cx, "le llega", |cx| beto.read_with(cx, |view, _| view.sala.amigos.vista.friends[0].invites));
        beto.update(cx, |view, cx| view.entrar_con_amigo(view.sala.amigos.vista.friends[0].id, cx));
        for view in [&ana, &beto] {
            hasta(cx, "juntos en la sala", |cx| nombres(view, cx) == ["Ana", "Beto"]);
        }

        // Cerrar la sala retira la invitación.
        ana.update(cx, |view, cx| view.salir_de_sala(cx));
        hasta(cx, "Beto sale", |cx| {
            beto.read_with(cx, |view, _| !view.en_sala() && !view.sala.amigos.vista.friends[0].invites)
        });

        // Quitar pide confirmarlo.
        ana.update(cx, |view, cx| {
            let id = view.sala.amigos.vista.friends[0].id;
            view.quitar_amigo(id, cx);
            assert_eq!(view.sala.amigos.vista.friends.len(), 1);
            view.quitar_amigo(id, cx);
        });
        hasta(cx, "ya no está", |cx| ana.read_with(cx, |view, _| view.sala.amigos.vista.friends.is_empty()));

        // Desconectarse se recuerda.
        assert!(connects_by_itself(&una.path().join("amigos")));
        ana.update(cx, |view, cx| view.desconectar_amigos(cx));
        hasta(cx, "se recuerda", |_| !connects_by_itself(&una.path().join("amigos")));
        assert!(!ana.read_with(cx, |view, _| view.sala.amigos.conectado()));
    }

    #[gpui_kit::test]
    fn disconnecting_still_works_when_the_choice_cannot_be_saved(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let view = conectada(cx, "Ana", dir.path());
        let file = dir.path().join("amigos/amigos.toml");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        view.update(cx, |view, cx| view.desconectar_amigos(cx));
        hasta(cx, "se avisa", |cx| view.read_with(cx, |view, _| view.sala.amigos.sin_guardar));
        view.read_with(cx, |view, _| assert!(!view.sala.amigos.conectado()));
    }

    #[gpui_kit::test]
    fn a_wrong_friend_code_is_explained(cx: &mut TestAppContext) {
        let carpeta = tempfile::tempdir().unwrap();
        let view = conectada(cx, "Ana", carpeta.path());
        view.update(cx, |view, cx| {
            view.sala.escribir(Campo::Amigo, "hola ñ!");
            assert_eq!(view.sala.amigos.codigo, "HOLA");
            view.agregar_amigo(cx);
        });
        hasta(cx, "falla", |cx| view.read_with(cx, |view, _| view.sala.amigos.nota == Some(OnlineError::BadCode)));
        // El propio tampoco.
        view.update(cx, |view, cx| {
            view.copiar_codigo_de_amigo(cx);
            view.pegar_en(Campo::Amigo, cx);
            view.agregar_amigo(cx);
        });
        hasta(cx, "falla", |cx| view.read_with(cx, |view, _| view.sala.amigos.nota == Some(OnlineError::Yourself)));
    }
}
