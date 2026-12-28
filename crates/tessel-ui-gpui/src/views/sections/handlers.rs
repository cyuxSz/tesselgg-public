//! La pantalla de handlers: qué permisos pide cada uno, qué cambiaría en un juego, aplicarlo y
//! deshacerlo. Nada se aplica sin haber visto antes los cambios.

use std::path::{Path, PathBuf};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::scanners::GameSource;
use tessel_handlers::{
    apply::{Applied, Away, Plan, apply, plan, undo, undo_shown},
    format::Handler,
    moved::{Candidate, FileState, Known, Leftover, forget, look, reconnect, store_id},
};

mod crear;

use super::{SectionsView, shape};
use crate::{
    handlers::{Carpetas, Diferencia, Fallo, Lejos, Lista, compatibles, diferencia, legible, nombre_de_carpeta, tamano},
    idioma::{Idioma, handlers as i18n},
    state::CatalogStore,
};

enum Nota {
    Agregado(Handler),
    Aplicado,
    SinCambios,
    Deshecho,
    Reconectado,
    RespaldoBorrado,
    Fallo(Fallo),
}

impl Nota {
    fn texto(&self, idioma: Idioma) -> String {
        match self {
            Self::Agregado(handler) => i18n::agregado(idioma, nombre(handler, idioma)),
            Self::Aplicado => i18n::APLICADO.get(idioma).to_owned(),
            Self::SinCambios => i18n::SIN_CAMBIOS.get(idioma).to_owned(),
            Self::Deshecho => i18n::DESHECHO.get(idioma).to_owned(),
            Self::Reconectado => i18n::RECONECTADO.get(idioma).to_owned(),
            Self::RespaldoBorrado => i18n::RESPALDO_BORRADO.get(idioma).to_owned(),
            Self::Fallo(fallo) => i18n::fallo(idioma, fallo),
        }
    }
}

/// Lo que cambiaría en un archivo.
struct Cambio {
    path: String,
    nuevo: bool,
    lineas: Diferencia,
}

/// Un handler que se está preparando para un juego.
struct Elegido {
    handler: Handler,
    /// Los de la biblioteca que tienen su programa.
    juegos: Vec<(String, PathBuf)>,
    juego: Option<PathBuf>,
    jugadores: u8,
    /// Lo que se enseña y se va a aplicar. Se borra si cambia el juego o los jugadores.
    plan: Option<(Plan, Vec<Cambio>)>,
}

#[derive(Default)]
pub(in crate::views) struct Handlers {
    /// Ausentes en una sesión temporal.
    carpetas: Option<Carpetas>,
    catalogo: Option<Entity<CatalogStore>>,
    lista: Lista,
    leido: bool,
    /// Se está leyendo o escribiendo: mientras, no se pulsa nada.
    ocupado: bool,
    elegido: Option<Elegido>,
    nota: Option<Nota>,
    /// La última lectura falló. Aparte de la nota: lo que se pidió antes sí pudo salir bien.
    sin_leer: Option<Fallo>,
    /// Lo que no se devolvió al deshacer, porque cambió después, y de qué respaldo es.
    cambiados: Option<(PathBuf, Vec<String>, String)>,
    /// La carpeta que se eligió a mano para un respaldo sin su juego, ya comprobada.
    a_mano: Option<(PathBuf, Candidate)>,
    /// El respaldo que se pidió quitar y lo que se enseñó que se borraría. Falta confirmarlo.
    por_borrar: Option<(Away, Leftover)>,
    /// Las carpetas de la biblioteca en la última lectura.
    conocidas: Vec<Known>,
    asistente: Option<crear::Asistente>,
    /// De dónde se baja el catálogo, si lo hay.
    web: Option<std::sync::Arc<dyn tessel_handlers::catalog::Fetch + Send + Sync>>,
    /// La lista, con los de sus juegos delante, y cuántos son.
    del_catalogo: Option<(Vec<tessel_handlers::catalog::Listed>, usize)>,
    teclados: Option<tessel_win32_ffi::keyboards::Keyboards>,
    sin_teclados: Option<String>,
    scroll: ScrollHandle,
}

fn nombre(handler: &Handler, idioma: Idioma) -> &str {
    match idioma {
        Idioma::En => &handler.name().en,
        Idioma::Es => &handler.name().es,
    }
}

fn cambios(plan: &Plan) -> Vec<Cambio> {
    plan.steps()
        .iter()
        .map(|step| Cambio {
            path: step.path.clone(),
            nuevo: step.before.is_none(),
            lineas: diferencia(step.before.as_deref().unwrap_or_default(), &step.after),
        })
        .collect()
}

impl Handlers {
    pub(in crate::views) fn new(datos: Option<&Path>, catalogo: Entity<CatalogStore>) -> Self {
        Self { carpetas: datos.map(Carpetas::en), catalogo: Some(catalogo), web: crear::web(), ..Self::default() }
    }

    /// Al volver a la pantalla se lee otra vez.
    pub(super) fn stale(&mut self) {
        self.leido = false;
        self.nota = None;
        self.sin_leer = None;
        self.elegido = None;
        self.asistente = None;
        self.a_mano = None;
        self.por_borrar = None;
    }

    fn abierto(&self) -> bool {
        matches!(self.asistente, Some(crear::Asistente::Mirado(_)))
            || self.elegido.as_ref().is_some_and(|elegido| {
                self.lista.handlers.iter().any(|handler| handler.id() == elegido.handler.id())
            })
    }

    fn poner(&mut self, lista: Result<Lista, Fallo>) {
        match lista {
            Ok(lista) => {
                // Lo que ya no está aplicado tampoco tiene nada pendiente.
                // Y si ya es otro respaldo, sus archivos no son los que se enseñaron.
                self.cambiados.take_if(|(root, _, mark)| {
                    !lista.aplicados.iter().any(|(dir, aplicado)| dir == root && aplicado.mark == *mark)
                });
                self.a_mano.take_if(|(backup, _)| !lista.lejos.iter().any(|lejos| lejos.respaldo.backup == *backup));
                // Si ya no es lo que se enseñó, se vuelve a preguntar.
                self.por_borrar.take_if(|(respaldo, sobrante)| {
                    !lista.lejos.iter().any(|lejos| {
                        lejos.respaldo == *respaldo && lejos.sobrante.as_ref() == Some(sobrante)
                    })
                });
                self.lista = lista;
                self.sin_leer = None;
            }
            Err(fallo) => self.sin_leer = Some(fallo),
        }
    }
}

impl SectionsView {
    /// Las carpetas de los handlers, con las de la biblioteca de este momento.
    fn carpetas(&mut self, cx: &Context<Self>) -> Option<Carpetas> {
        let mut carpetas = self.handlers.carpetas.clone()?;
        self.handlers.conocidas = self.conocidas(cx);
        carpetas.conocidas = self.handlers.conocidas.clone();
        Some(carpetas)
    }

    fn conocidas(&self, cx: &Context<Self>) -> Vec<Known> {
        let Some(catalogo) = &self.handlers.catalogo else { return Vec::new() };
        let editions = catalogo.read(cx).games.iter().flat_map(|game| &game.editions);
        editions
            .map(|edition| Known {
                // El de un juego local sale del nombre de su carpeta: no dice qué juego es.
                id: (edition.source != GameSource::LocalCustom).then(|| edition.id.clone()),
                dir: edition.install_dir.clone(),
            })
            .collect()
    }

    /// La biblioteca terminó de leerse o cambió: un juego que se movió puede salir ahora.
    pub fn biblioteca_cambio(&mut self, cx: &mut Context<Self>) {
        self.biblioteca_de_mods_cambio(cx);
        // Si se está leyendo, se lee con las de antes: hay que repetirlo.
        let importa = self.handlers.ocupado || !self.handlers.lista.lejos.is_empty();
        if importa && self.conocidas(cx) != self.handlers.conocidas {
            self.handlers.leido = false;
            cx.notify();
        }
    }

    /// Se vuelve a la pantalla desde otra: mientras, un juego pudo moverse. Lo que se estaba escribiendo
    /// sigue.
    pub(in crate::views) fn releer_handlers(&mut self, cx: &mut Context<Self>) {
        self.handlers.leido = false;
        cx.notify();
    }

    /// Hace algo con el disco fuera de la ventana y luego lo cuenta.
    fn en_fondo<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        tarea: impl FnOnce() -> R + Send + 'static,
        luego: impl FnOnce(&mut Self, R, &mut Context<Self>) + 'static,
    ) {
        self.handlers.ocupado = true;
        let hecho = cx.background_executor().spawn(async move { tarea() });
        cx.spawn(async move |this, cx| {
            let resultado = hecho.await;
            let _ = this.update(cx, |this, cx| {
                this.handlers.ocupado = false;
                luego(this, resultado, cx);
                // Sin un handler abierto, el aviso sale arriba.
                let aviso = this.handlers.nota.is_some() || this.handlers.sin_leer.is_some();
                if aviso && this.handlers.elegido.is_none() {
                    this.handlers.scroll.set_offset(Point::default());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Pregunta por un archivo o una carpeta.
    fn preguntar(
        &mut self,
        carpeta: bool,
        texto: &'static str,
        cx: &mut Context<Self>,
        luego: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static,
    ) {
        let elegida = cx.prompt_for_paths(PathPromptOptions {
            files: !carpeta,
            directories: carpeta,
            multiple: false,
            prompt: Some(texto.into()),
        });
        cx.spawn(async move |this, cx| {
            let elegida = elegida.await;
            let _ = this.update(cx, |this, cx| {
                match elegida {
                    Ok(Ok(Some(rutas))) => {
                        if let Some(ruta) = rutas.into_iter().next() {
                            luego(this, ruta, cx);
                        }
                    }
                    Ok(Err(error)) => {
                        this.handlers.nota = Some(Nota::Fallo(Fallo::Disco(error.to_string())));
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn leer_handlers(&mut self, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.en_fondo(cx, move || carpetas.leer(), |this, lista, _| this.handlers.poner(lista));
    }

    fn agregar_handler(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.handlers.elegido = None;
        self.handlers.asistente = None;
        let tarea = move || carpetas.agregar(&file).map(|handler| (handler, carpetas.leer()));
        self.en_fondo(cx, tarea, |this, hecho, _| {
            this.handlers.nota = Some(match hecho {
                Ok((handler, lista)) => {
                    this.handlers.poner(lista);
                    Nota::Agregado(handler)
                }
                Err(fallo) => Nota::Fallo(fallo),
            });
        });
    }

    fn quitar_handler(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.handlers.elegido = None;
        self.handlers.nota = None;
        let tarea = move || (carpetas.quitar(&id), carpetas.leer());
        self.en_fondo(cx, tarea, |this, (hecho, lista), _| {
            this.handlers.poner(lista);
            this.handlers.nota = hecho.err().map(Nota::Fallo);
        });
    }

    fn elegir_handler(&mut self, handler: Handler, cx: &mut Context<Self>) {
        self.handlers.nota = None;
        let juegos: Vec<(String, PathBuf)> = self.handlers.catalogo.as_ref().map_or_else(Vec::new, |catalogo| {
            let games = &catalogo.read(cx).games;
            games
                .iter()
                .flat_map(|game| {
                    game.editions.iter().map(|edition| (game.title.clone(), edition.install_dir.clone()))
                })
                .collect()
        });
        let program = handler.program().to_owned();
        self.en_fondo(cx, move || compatibles(juegos, &program), move |this, juegos, _| {
            this.handlers.elegido = Some(Elegido {
                juego: (juegos.len() == 1).then(|| juegos[0].1.clone()),
                juegos,
                jugadores: handler.players()[0],
                handler,
                plan: None,
            });
        });
    }

    fn elegir_juego(&mut self, juego: PathBuf, cx: &mut Context<Self>) {
        if let Some(elegido) = &mut self.handlers.elegido {
            elegido.juego = Some(juego);
            elegido.plan = None;
            self.handlers.nota = None;
            cx.notify();
        }
    }

    fn cambiar_jugadores(&mut self, mas: bool, cx: &mut Context<Self>) {
        if let Some(elegido) = &mut self.handlers.elegido {
            let n = if mas { elegido.jugadores + 1 } else { elegido.jugadores.saturating_sub(1) };
            if elegido.handler.allows(n) {
                elegido.jugadores = n;
                elegido.plan = None;
                self.handlers.nota = None;
                cx.notify();
            }
        }
    }

    fn ver_cambios(&mut self, cx: &mut Context<Self>) {
        let Some(elegido) = &mut self.handlers.elegido else { return };
        let Some(juego) = elegido.juego.clone() else { return };
        elegido.plan = None;
        self.handlers.nota = None;
        let (handler, jugadores) = (elegido.handler.clone(), elegido.jugadores);
        let conocidas = self.conocidas(cx);
        let tarea = move || {
            // Con su id se le reconoce si después se mueve.
            plan(&handler, &juego, jugadores)
                .map(|plan| (cambios(&plan), plan.of_game(store_id(&juego, &conocidas))))
        };
        self.en_fondo(cx, tarea, |this, hecho, _| match hecho {
            Ok((_, plan)) if plan.is_empty() => this.handlers.nota = Some(Nota::SinCambios),
            Ok((cambios, plan)) => {
                if let Some(elegido) = &mut this.handlers.elegido {
                    elegido.plan = Some((plan, cambios));
                }
            }
            Err(error) => this.handlers.nota = Some(Nota::Fallo(Fallo::Juego(error))),
        });
    }

    fn aplicar_handler(&mut self, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        let Some((plan, _)) = self.handlers.elegido.as_mut().and_then(|elegido| elegido.plan.take()) else {
            return;
        };
        let tarea = move || (apply(&plan, &carpetas.respaldos), carpetas.leer());
        self.en_fondo(cx, tarea, |this, (hecho, lista), _| {
            this.handlers.poner(lista);
            this.handlers.nota = Some(match hecho {
                Ok(()) => {
                    this.handlers.elegido = None;
                    Nota::Aplicado
                }
                Err(error) => Nota::Fallo(Fallo::Juego(error)),
            });
        });
    }

    fn deshacer_handler(&mut self, juego: PathBuf, todo: bool, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.handlers.elegido = None;
        self.handlers.nota = None;
        let root = juego.clone();
        // Lo que se acepta perder es lo que se está enseñando.
        let visto = (self.handlers.lista.aplicados.iter())
            .find(|(dir, _)| todo && *dir == juego)
            .map(|(_, aplicado)| aplicado.clone());
        let tarea = move || {
            let hecho = match &visto {
                Some(aplicado) => undo_shown(&juego, &carpetas.respaldos, aplicado),
                None => undo(&juego, &carpetas.respaldos, false),
            };
            (hecho, carpetas.leer())
        };
        self.en_fondo(cx, tarea, move |this, (hecho, lista), _| {
            this.handlers.poner(lista);
            match hecho {
                Ok(paths) if paths.is_empty() => this.handlers.nota = Some(Nota::Deshecho),
                Ok(paths) => {
                    let mut aplicados = this.handlers.lista.aplicados.iter();
                    let suyo = aplicados.find(|(dir, _)| *dir == root).map(|(_, aplicado)| aplicado.mark.clone());
                    this.handlers.cambiados = suyo.map(|mark| (root, paths, mark));
                }
                Err(error) => this.handlers.nota = Some(Nota::Fallo(Fallo::Juego(error))),
            }
        });
    }

    /// Comprueba la carpeta que se eligió a mano. Unirla se pide después, con lo que se encontró a la
    /// vista.
    fn mirar_carpeta(&mut self, respaldo: Away, dir: PathBuf, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.handlers.elegido = None;
        self.handlers.nota = None;
        self.handlers.a_mano = None;
        self.handlers.por_borrar = None;
        let backup = respaldo.backup.clone();
        let tarea = move || look(&respaldo, &dir, &carpetas.conocidas, &carpetas.respaldos);
        self.en_fondo(cx, tarea, move |this, vista, _| match vista {
            Ok(candidata) => this.handlers.a_mano = Some((backup, candidata)),
            Err(error) => this.handlers.nota = Some(Nota::Fallo(Fallo::Juego(error))),
        });
    }

    fn reconectar(&mut self, respaldo: Away, candidata: Candidate, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        self.handlers.elegido = None;
        self.handlers.nota = None;
        let tarea = move || (reconnect(&respaldo, &candidata, &carpetas.respaldos), carpetas.leer());
        self.en_fondo(cx, tarea, |this, (hecho, lista), _| {
            this.handlers.a_mano = None;
            this.handlers.poner(lista);
            this.handlers.nota = Some(match hecho {
                Ok(()) => Nota::Reconectado,
                Err(error) => Nota::Fallo(Fallo::Juego(error)),
            });
        });
    }

    /// Borra lo que se acaba de confirmar. Sin haberlo visto antes no se borra nada.
    fn borrar_respaldo(&mut self, respaldo: Away, cx: &mut Context<Self>) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        let Some((pedido, sobrante)) = self.handlers.por_borrar.take() else { return };
        if pedido != respaldo {
            return;
        }
        self.handlers.elegido = None;
        self.handlers.nota = None;
        let tarea = move || {
            (forget(&respaldo, sobrante, &carpetas.conocidas, &carpetas.respaldos), carpetas.leer())
        };
        self.en_fondo(cx, tarea, |this, (hecho, lista), _| {
            this.handlers.poner(lista);
            this.handlers.nota = Some(match hecho {
                Ok(()) => Nota::RespaldoBorrado,
                Err(error) => Nota::Fallo(Fallo::Juego(error)),
            });
        });
    }

    /// Un botón que no responde mientras se lee o se escribe.
    fn boton(
        &self,
        id: impl Into<ElementId>,
        texto: impl Into<SharedString>,
        principal: bool,
        cx: &mut Context<Self>,
        pulsar: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        self.boton_si(!self.handlers.ocupado, id, texto, principal, cx, pulsar)
    }

    pub(super) fn boton_si(
        &self,
        listo: bool,
        id: impl Into<ElementId>,
        texto: impl Into<SharedString>,
        principal: bool,
        cx: &mut Context<Self>,
        pulsar: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let texto = texto.into();
        self.action(id, texto.clone(), principal)
            .role(Role::Button)
            .aria_label(texto)
            .when(!listo, |el| el.opacity(0.45).cursor_not_allowed())
            .when(listo, |el| el.on_click(cx.listener(move |this, _, _, cx| pulsar(this, cx))))
    }

    pub(super) fn texto(&self, texto: impl Into<SharedString>, color: u32) -> Div {
        div()
            .min_w(px(0.))
            .text_size(px(12.5))
            .line_height(px(18.))
            .text_color(rgb(color))
            .child(texto.into())
    }

    pub(super) fn titulo(&self, texto: impl Into<SharedString>, lado: f32) -> Div {
        div()
            .min_w(px(0.))
            .text_size(px(lado))
            .line_height(px(lado + 5.))
            .font_weight(FontWeight::BOLD)
            .child(texto.into())
    }

    pub(super) fn tarjeta(&self) -> Div {
        self.panel().relative().flex().flex_col().w_full().p(px(16.)).gap(px(10.))
    }

    pub(super) fn render_own_handlers(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.idioma;
        let p = self.palette;
        let disponible = self.handlers.carpetas.is_some();
        if disponible && !self.handlers.leido && !self.handlers.ocupado {
            self.handlers.leido = true;
            self.leer_handlers(cx);
        }
        let cabecera = div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(self.heading(
                crate::idioma::secciones::HANDLERS_TITULO.get(idioma),
                i18n::SUBTITULO.get(idioma),
            ))
            .when(disponible, |el| {
                let crear = crate::idioma::crear::BOTON.get(idioma);
                let crear = self.boton("handlers-create", crear, false, cx, Self::abrir_asistente);
                let agregar = self.boton("handlers-add", i18n::AGREGAR.get(idioma), true, cx, |this, cx| {
                    let texto = i18n::SELECTOR.get(this.idioma);
                    this.preguntar(false, texto, cx, Self::agregar_handler);
                });
                el.child(div().flex().gap(px(10.)).child(crear).child(agregar))
            });
        let page = div().flex().flex_col().w_full().max_w(px(900.)).gap(px(14.)).child(cabecera);
        if !disponible {
            let aviso = self.tarjeta().child(self.texto(i18n::SIN_CARPETA.get(idioma), p.ink));
            return self.page("handlers-page").child(page.child(aviso));
        }

        let asistente = self.handlers.asistente.as_ref().map(|asistente| self.render_asistente(asistente, cx));
        let catalogo = self.render_catalogo(cx);
        let teclados = self.render_teclados(cx);
        let abierto = self.handlers.abierto();
        let nota = self.render_nota().filter(|_| !abierto).map(|nota| self.tarjeta().child(nota));
        let aplicados: Vec<_> = (self.handlers.lista.aplicados.iter().enumerate())
            .map(|(i, (dir, aplicado))| self.render_aplicado(i, dir, aplicado, cx))
            .collect();
        let lejos: Vec<_> = (self.handlers.lista.lejos.iter().enumerate())
            .map(|(i, lejos)| self.render_lejos(i, lejos, cx))
            .collect();
        let rotos: Vec<_> = (self.handlers.lista.rotos.iter())
            .map(|(file, fallo)| {
                self.tarjeta()
                    .child(self.titulo(file.clone(), 14.))
                    .child(self.texto(i18n::fallo(idioma, fallo), p.danger))
            })
            .collect();
        let handlers: Vec<_> =
            self.handlers.lista.handlers.iter().map(|handler| self.render_handler(handler, cx)).collect();
        let vacio = handlers.is_empty().then(|| {
            let texto = if self.handlers.ocupado { i18n::LEYENDO } else { i18n::VACIO };
            self.tarjeta().child(self.texto(texto.get(idioma), p.ink_muted))
        });
        self.page("handlers-page").track_scroll(&self.handlers.scroll).child(
            page.children(nota)
                .children(asistente)
                .when(!aplicados.is_empty(), |el| {
                    el.child(self.titulo(i18n::APLICADOS.get(idioma), 17.)).children(aplicados)
                })
                .when(!lejos.is_empty(), |el| {
                    el.child(self.titulo(i18n::LEJOS.get(idioma), 17.)).children(lejos)
                })
                .child(self.titulo(i18n::TUS_HANDLERS.get(idioma), 17.))
                .children(vacio)
                .children(handlers)
                .children(catalogo)
                .child(teclados)
                .children(rotos),
        )
    }

    fn render_nota(&self) -> Option<Div> {
        let p = self.palette;
        let nota = self.handlers.nota.as_ref().map(|nota| {
            let color = match nota {
                Nota::Fallo(_) => p.danger,
                Nota::SinCambios => p.ink,
                _ => p.ok,
            };
            self.texto(nota.texto(self.idioma), color)
        });
        let sin_leer = self.handlers.sin_leer.as_ref().map(|error| self.texto(i18n::fallo(self.idioma, error), p.danger));
        let hay = nota.is_some() || sin_leer.is_some();
        hay.then(|| div().flex().flex_col().gap(px(6.)).children(nota).children(sin_leer))
    }

    /// El nombre y la versión de lo aplicado. Si ese handler ya se quitó, solo queda su id.
    fn nombre_aplicado(&self, aplicado: &Applied) -> String {
        let suyo = self.handlers.lista.handlers.iter().find(|handler| handler.id() == aplicado.handler);
        let nombre = suyo.map_or(aplicado.handler.as_str(), |handler| nombre(handler, self.idioma));
        format!("{nombre} · v{}", aplicado.version)
    }

    fn render_aplicado(&self, i: usize, dir: &Path, aplicado: &Applied, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let pendientes = (self.handlers.cambiados.as_ref()).filter(|(root, ..)| root == dir);
        let todo = pendientes.is_some();
        let texto = match (todo, aplicado.undoing) {
            (true, _) => i18n::DESHACER_TODO,
            (_, true) => i18n::TERMINAR_DE_DESHACER,
            _ => i18n::DESHACER,
        };
        let root = dir.to_path_buf();
        self.tarjeta()
            .child(self.titulo(self.nombre_aplicado(aplicado), 15.))
            .child(self.texto(legible(dir), p.ink_muted))
            .when(!aplicado.paths.is_empty(), |el| el.child(self.texto(aplicado.paths.join(" · "), p.ink)))
            .when(aplicado.incomplete, |el| el.child(self.texto(i18n::INCOMPLETO.get(idioma), p.warn)))
            .when(aplicado.undoing, |el| el.child(self.texto(i18n::DESHACER_A_MEDIAS.get(idioma), p.warn)))
            // Mientras esté a medias no se pasan.
            .when_some(aplicado.launch.as_ref().filter(|_| !aplicado.incomplete), |el, launch| {
                el.child(self.texto(i18n::opciones_aplicadas(idioma, launch.players, &launch.options), p.ink))
            })
            .when(aplicado.replaced, |el| el.child(self.texto(i18n::OTRA_INSTALACION.get(idioma), p.warn)))
            .when_some(pendientes.filter(|_| !aplicado.replaced), |el, (_, paths, _)| {
                el.child(self.texto(i18n::cambiaron_despues(idioma, paths), p.warn))
            })
            .child(div().flex().child(self.boton(
                ("handlers-undo", i),
                texto.get(idioma),
                false,
                cx,
                move |this, cx| this.deshacer_handler(root.clone(), todo, cx),
            )))
    }

    /// Un respaldo sin su juego y las carpetas donde puede estar. No se une nada sin pulsarlo.
    fn render_lejos(&self, i: usize, lejos: &Lejos, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let respaldo = &lejos.respaldo;
        let paths = &respaldo.applied.paths;
        let a_mano = (self.handlers.a_mano.as_ref())
            .filter(|(backup, candidata)| {
                *backup == respaldo.backup && !lejos.candidatas.iter().any(|otra| otra.root == candidata.root)
            })
            .map(|(_, candidata)| candidata);
        let todas: Vec<_> = lejos.candidatas.iter().chain(a_mano).collect();
        let cuantas = match todas.len() {
            0 => Some(i18n::NINGUNA_CARPETA),
            1 => None,
            _ => Some(i18n::VARIAS_CARPETAS),
        };
        let sin_carpeta = todas.is_empty();
        let candidatas: Vec<_> = (todas.into_iter().enumerate())
            .map(|(j, candidata)| self.render_candidata((i, j), respaldo, candidata, cx))
            .collect();
        let elegir = {
            let respaldo = respaldo.clone();
            self.boton(("handlers-moved", i), i18n::OTRA_CARPETA.get(idioma), false, cx, move |this, cx| {
                let (texto, respaldo) = (i18n::SELECTOR_JUEGO.get(this.idioma), respaldo.clone());
                this.preguntar(true, texto, cx, move |this, dir, cx| this.mirar_carpeta(respaldo, dir, cx));
            })
        };
        self.tarjeta()
            .child(self.titulo(self.nombre_aplicado(&respaldo.applied), 15.))
            .child(self.texto(i18n::lejos(idioma, &legible(&respaldo.root), &legible(&respaldo.backup)), p.warn))
            .when(!paths.is_empty(), |el| el.child(self.texto(paths.join(" · "), p.ink)))
            .when_some(cuantas, |el, texto| el.child(self.texto(texto.get(idioma), p.ink)))
            .children(candidatas)
            .child(div().flex().child(elegir))
            .when(sin_carpeta, |el| el.children(self.render_quitar_respaldo(i, lejos, cx)))
    }

    /// Quitar el respaldo de un juego desinstalado: primero se pide y después se confirma. Mientras se
    /// lee la biblioteca no se ofrece, porque el juego puede salir en ella.
    fn render_quitar_respaldo(&self, i: usize, lejos: &Lejos, cx: &mut Context<Self>) -> Option<Div> {
        let (idioma, p) = (self.idioma, self.palette);
        if self.handlers.catalogo.as_ref().is_some_and(|catalogo| catalogo.read(cx).is_scanning) {
            return None;
        }
        let Some(sobrante) = lejos.sobrante else {
            return Some(self.texto(i18n::NO_SE_PUEDE_QUITAR.get(idioma), p.ink_muted));
        };
        let respaldo = lejos.respaldo.clone();
        let pedido = (respaldo.clone(), sobrante);
        if self.handlers.por_borrar.as_ref() != Some(&pedido) {
            let pedir = self.boton(
                ("handlers-forget", i),
                i18n::QUITAR_RESPALDO.get(idioma),
                false,
                cx,
                move |this, cx| {
                    this.handlers.por_borrar = Some(pedido.clone());
                    cx.notify();
                },
            );
            return Some(div().flex().child(pedir));
        }
        let juego = nombre_de_carpeta(&respaldo.root);
        let pregunta = i18n::borrar_respaldo(idioma, &juego, sobrante.files, &tamano(sobrante.bytes));
        let borrar = self.boton(
            ("handlers-forget-yes", i),
            i18n::BORRAR.get(idioma),
            false,
            cx,
            move |this, cx| this.borrar_respaldo(respaldo.clone(), cx),
        );
        let cancelar =
            self.boton(("handlers-forget-no", i), i18n::CANCELAR.get(idioma), true, cx, |this, cx| {
                this.handlers.por_borrar = None;
                cx.notify();
            });
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(9.))
                .p(px(11.))
                .rounded(px(p.radio(shape::CONTROL)))
                .bg(rgb(p.surface_2))
                .child(self.texto(pregunta, p.danger))
                .child(div().flex().flex_wrap().gap(px(9.)).child(cancelar).child(borrar)),
        )
    }

    /// Las dos carpetas y cómo está cada archivo, antes de unir nada.
    fn render_candidata(
        &self,
        (i, j): (usize, usize),
        respaldo: &Away,
        candidata: &Candidate,
        cx: &mut Context<Self>,
    ) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let motivo = if candidata.by_folder {
            i18n::POR_CARPETA
        } else if candidata.by_store {
            i18n::POR_TIENDA
        } else if candidata.files.is_empty() {
            i18n::POR_PROGRAMA
        } else {
            i18n::POR_ARCHIVOS
        };
        let archivos: Vec<_> = (candidata.files.iter())
            .map(|(path, state)| {
                let color = match state {
                    FileState::AsLeft | FileState::Original => p.ok,
                    FileState::Changed | FileState::Missing => p.warn,
                };
                self.texto(i18n::estado(idioma, path, *state), color)
            })
            .collect();
        let unir = {
            let (respaldo, candidata) = (respaldo.clone(), candidata.clone());
            let id = SharedString::from(format!("handlers-reconnect-{i}-{j}"));
            self.boton(id, i18n::RECONECTAR.get(idioma), true, cx, move |this, cx| {
                this.reconectar(respaldo.clone(), candidata.clone(), cx)
            })
        };
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(11.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(p.surface_2))
            .child(self.titulo(motivo.get(idioma), 13.))
            .children(
                i18n::de_una_a_otra(idioma, &legible(&respaldo.root), &legible(&candidata.root))
                    .lines()
                    .map(|linea| self.texto(linea.to_owned(), p.ink))
                    .collect::<Vec<_>>(),
            )
            .children(archivos)
            .child(self.texto(i18n::RECONECTAR_QUE.get(idioma), p.ink_muted))
            .child(div().flex().child(unir))
    }

    fn render_handler(&self, handler: &Handler, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let id = handler.id().to_owned();
        let abierto = self.handlers.elegido.as_ref().filter(|elegido| elegido.handler.id() == id);
        let permisos = handler.permissions();
        let filas = permisos.iter().map(|&permiso| {
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .child(div().flex_shrink_0().mt(px(6.)).size(px(6.)).rounded_full().bg(rgb(p.warn)))
                .child(self.texto(i18n::permiso(idioma, permiso), p.ink))
        });
        let usar = {
            let (handler, abierto) = (handler.clone(), abierto.is_some());
            let texto = if abierto { i18n::CERRAR } else { i18n::USAR };
            let id = SharedString::from(format!("handlers-use-{id}"));
            self.boton(id, texto.get(idioma), !abierto, cx, move |this, cx| {
                if abierto {
                    this.handlers.elegido = None;
                    cx.notify();
                } else {
                    this.elegir_handler(handler.clone(), cx);
                }
            })
        };
        let quitar = {
            let boton = SharedString::from(format!("handlers-remove-{id}"));
            self.boton(boton, i18n::QUITAR.get(idioma), false, cx, move |this, cx| {
                this.quitar_handler(id.clone(), cx)
            })
        };
        let datos = i18n::ficha(
            idioma,
            handler.version(),
            handler.author(),
            handler.license(),
            handler.players(),
        );
        self.tarjeta()
            .child(self.titulo(nombre(handler, idioma).to_owned(), 17.))
            .child(self.texto(datos, p.ink_muted))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(self.texto(i18n::PIDE.get(idioma), p.ink_muted))
                    .children(filas),
            )
            .child(div().flex().flex_wrap().gap(px(9.)).child(usar).child(quitar))
            .when_some(abierto, |el, elegido| el.child(self.render_elegido(elegido, cx)))
    }

    fn render_elegido(&self, elegido: &Elegido, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let listo = !self.handlers.ocupado;
        let de_la_lista = |dir: &PathBuf| elegido.juegos.iter().any(|(_, known)| known == dir);
        let juegos: Vec<_> = elegido
            .juegos
            .iter()
            .enumerate()
            .map(|(i, (title, dir))| {
                let (este, dir) = (elegido.juego.as_ref() == Some(dir), dir.clone());
                self.boton(("handlers-game", i), title.clone(), este, cx, move |this, cx| {
                    this.elegir_juego(dir.clone(), cx)
                })
            })
            .collect();
        let carpeta = self.boton("handlers-folder", i18n::OTRA_CARPETA.get(idioma), false, cx, |this, cx| {
            let texto = i18n::SELECTOR_JUEGO.get(this.idioma);
            this.preguntar(true, texto, cx, Self::elegir_juego);
        });
        let n = elegido.jugadores;
        let [least, most] = elegido.handler.players();
        let menos = self
            .boton_si(listo && n > least, "handlers-fewer", "−", false, cx, |this, cx| {
                this.cambiar_jugadores(false, cx)
            })
            .aria_label(i18n::MENOS.get(idioma));
        let mas = self
            .boton_si(listo && n < most, "handlers-more", "+", false, cx, |this, cx| {
                this.cambiar_jugadores(true, cx)
            })
            .aria_label(i18n::MAS.get(idioma));
        let ver = self.boton_si(
            listo && elegido.juego.is_some(),
            "handlers-plan",
            i18n::VER_CAMBIOS.get(idioma),
            elegido.plan.is_none(),
            cx,
            |this, cx| this.ver_cambios(cx),
        );
        let fila = || div().flex().flex_wrap().items_center().gap(px(9.));
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .pt(px(12.))
            .border_t_1()
            .border_color(rgb(p.border))
            .child(self.titulo(i18n::ELIGE_JUEGO.get(idioma), 14.))
            .when(elegido.juegos.is_empty(), |el| {
                el.child(self.texto(i18n::ningun_juego(idioma, elegido.handler.program()), p.ink_muted))
            })
            .child(fila().children(juegos).child(carpeta))
            .when_some(elegido.juego.as_ref().filter(|dir| !de_la_lista(dir)), |el, dir| {
                el.child(self.texto(legible(dir), p.ink))
            })
            .child(
                fila()
                    .child(self.titulo(i18n::JUGADORES.get(idioma), 14.))
                    .child(menos)
                    .child(self.titulo(n.to_string(), 16.))
                    .child(mas),
            )
            .child(div().flex().child(ver))
            .children(self.render_nota())
            .when_some(elegido.plan.as_ref(), |el, (plan, cambios)| {
                let aplicar = self.boton("handlers-apply", i18n::APLICAR.get(idioma), true, cx, |this, cx| {
                    this.aplicar_handler(cx)
                });
                el.child(self.titulo(i18n::CAMBIOS.get(idioma), 14.))
                    .children(cambios.iter().map(|cambio| self.render_cambio(cambio)))
                    .when(!plan.options().is_empty(), |el| el.child(self.render_opciones(plan.options())))
                    .child(div().flex().child(aplicar))
            })
    }

    /// Las opciones que recibirá cada copia, tal como están escritas.
    fn render_opciones(&self, opciones: &[String]) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(11.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(p.surface_2))
            .child(self.titulo(i18n::OPCIONES.get(idioma), 13.))
            .children(opciones.iter().map(|opcion| self.texto(opcion.clone(), p.ok)))
            .child(self.texto(i18n::OPCIONES_CUANDO.get(idioma), p.ink_muted))
    }

    fn render_cambio(&self, cambio: &Cambio) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let tipo = if cambio.nuevo { i18n::ARCHIVO_NUEVO } else { i18n::ARCHIVO_CAMBIA };
        let lineas = |signo: &'static str, lineas: &[String], color: u32| {
            lineas.iter().map(|linea| self.texto(format!("{signo} {linea}"), color)).collect::<Vec<_>>()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(11.))
            .rounded(px(p.radio(shape::CONTROL)))
            .bg(rgb(p.surface_2))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(self.pill(tipo.get(idioma), if cambio.nuevo { p.ok } else { p.warn }))
                    .child(self.titulo(cambio.path.clone(), 13.)),
            )
            .children(lineas("−", &cambio.lineas.antes, p.danger))
            .children(lineas("+", &cambio.lineas.despues, p.ok))
            .when(cambio.lineas.mas > 0, |el| {
                el.child(self.texto(i18n::mas_lineas(idioma, cambio.lineas.mas), p.ink_muted))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::Palette;
    use ::core::prelude::v1::test;
    use std::fs;

    #[test]
    fn a_saved_handler_missing_from_the_list_leaves_the_notice_at_the_top() {
        let raw = include_str!("../../../../tessel-handlers/ejemplos/configuracion-local.toml");
        let handler = Handler::parse(raw).unwrap();
        let mut handlers = Handlers::default();
        handlers.elegido = Some(Elegido {
            handler: handler.clone(), juegos: Vec::new(), juego: None, jugadores: 2, plan: None,
        });
        handlers.poner(Err(Fallo::Disco("falló".into())));
        assert!(handlers.sin_leer.is_some() && !handlers.abierto());
        handlers.lista.handlers.push(handler);
        assert!(handlers.abierto());
    }

    /// De principio a fin con un juego propio en una carpeta temporal.
    #[gpui_kit::test]
    async fn a_handler_is_reviewed_applied_and_undone_from_the_screen(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let juego = dir.path().join("Mi juego");
        for folder in ["bin", "config"] {
            fs::create_dir_all(juego.join(folder)).unwrap();
        }
        let (video, red) = (juego.join("config/video.ini"), juego.join("config/red.cfg"));
        fs::write(juego.join("bin/juego.exe"), "").unwrap();
        fs::write(&video, "[Video]\nPantallaCompleta=1\n").unwrap();
        fs::write(&red, "max_jugadores 1\n").unwrap();
        let file = dir.path().join("nuevo.toml");
        fs::write(&file, include_str!("../../../../tessel-handlers/ejemplos/configuracion-local.toml")).unwrap();

        let datos = dir.path().join("datos");
        let catalogo = cx.new(|_| CatalogStore::default());
        let view = cx.new(|_| {
            let mut view = SectionsView::new(super::super::Section::Handlers, Palette::for_preset(&Default::default(), true));
            view.handlers = Handlers::new(Some(&datos), catalogo);
            view
        });
        let paso = |cx: &mut TestAppContext, f: &dyn Fn(&mut SectionsView, &mut Context<SectionsView>)| {
            view.update(cx, |view, cx| f(view, cx));
            cx.run_until_parked();
            view.read_with(cx, |view, _| assert!(!view.handlers.ocupado));
        };

        paso(cx, &|view, cx| view.agregar_handler(file.clone(), cx));
        let handler = view.read_with(cx, |view, _| view.handlers.lista.handlers[0].clone());
        paso(cx, &|view, cx| view.elegir_handler(handler.clone(), cx));
        // Sin haber visto los cambios no se aplica nada.
        paso(cx, &|view, cx| view.elegir_juego(juego.clone(), cx));
        paso(cx, &|view, cx| view.aplicar_handler(cx));
        assert_eq!(fs::read_to_string(&red).unwrap(), "max_jugadores 1\n");
        paso(cx, &|view, cx| view.ver_cambios(cx));
        view.read_with(cx, |view, _| {
            let (_, cambios) = view.handlers.elegido.as_ref().unwrap().plan.as_ref().unwrap();
            assert_eq!(cambios.len(), 3);
            assert!(cambios[2].nuevo);
            let (plan, _) = view.handlers.elegido.as_ref().unwrap().plan.as_ref().unwrap();
            assert_eq!(plan.options(), ["-player={jugador}"]);
        });
        // Con otro número de jugadores hay que volver a verlos.
        paso(cx, &|view, cx| view.cambiar_jugadores(true, cx));
        view.read_with(cx, |view, _| assert!(view.handlers.elegido.as_ref().unwrap().plan.is_none()));
        paso(cx, &|view, cx| view.ver_cambios(cx));
        paso(cx, &|view, cx| view.aplicar_handler(cx));
        assert_eq!(fs::read_to_string(&red).unwrap(), "max_jugadores 3\n");

        // El juego cambia uno después: no se pisa hasta que se pide.
        let root = view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::Aplicado)));
            let (root, aplicado) = &view.handlers.lista.aplicados[0];
            assert_eq!(aplicado.launch.as_ref().unwrap().players, 3);
            let nombre = nombre(&handler, view.idioma);
            assert_eq!(view.nombre_aplicado(aplicado), format!("{nombre} · v1.0.0"));
            let otro = Applied { handler: "ya-quitado".into(), ..aplicado.clone() };
            assert_eq!(view.nombre_aplicado(&otro), "ya-quitado · v1.0.0");
            root.clone()
        });
        fs::write(&red, "del juego").unwrap();
        paso(cx, &|view, cx| view.deshacer_handler(root.clone(), false, cx));
        assert_eq!(fs::read_to_string(&red).unwrap(), "del juego");
        assert_eq!(fs::read_to_string(&video).unwrap(), "[Video]\nPantallaCompleta=1\n");
        view.read_with(cx, |view, _| assert!(view.handlers.cambiados.is_some()));
        paso(cx, &|view, cx| view.deshacer_handler(root.clone(), true, cx));
        assert_eq!(fs::read_to_string(&red).unwrap(), "max_jugadores 1\n");
        view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::Deshecho)));
            assert!(view.handlers.cambiados.is_none() && view.handlers.lista.aplicados.is_empty());
        });
    }

    /// Un juego que cambió de carpeta: se enseña dónde está y solo se une al pedirlo.
    #[gpui_kit::test]
    async fn a_moved_game_is_reconnected_from_the_screen(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (juego, movido) = (dir.path().join("Mi juego"), dir.path().join("Otro nombre"));
        for folder in ["bin", "config"] {
            fs::create_dir_all(juego.join(folder)).unwrap();
        }
        fs::write(juego.join("bin/juego.exe"), "").unwrap();
        fs::write(juego.join("config/video.ini"), "[Video]\nPantallaCompleta=1\n").unwrap();
        fs::write(juego.join("config/red.cfg"), "max_jugadores 1\n").unwrap();
        let datos = dir.path().join("datos");
        let raw = include_str!("../../../../tessel-handlers/ejemplos/configuracion-local.toml");
        let listo = plan(&Handler::parse(raw).unwrap(), &juego, 2).unwrap();
        apply(&listo, &Carpetas::en(&datos).respaldos).unwrap();
        fs::rename(&juego, &movido).unwrap();

        let catalogo = cx.new(|_| CatalogStore::default());
        let view = cx.new(|_| {
            let mut view = SectionsView::new(super::super::Section::Handlers, Palette::for_preset(&Default::default(), true));
            view.handlers = Handlers::new(Some(&datos), catalogo.clone());
            view
        });
        let paso = |cx: &mut TestAppContext, f: &dyn Fn(&mut SectionsView, &mut Context<SectionsView>)| {
            view.update(cx, |view, cx| f(view, cx));
            cx.run_until_parked();
            view.read_with(cx, |view, _| assert!(!view.handlers.ocupado));
        };
        paso(cx, &|view, cx| view.leer_handlers(cx));
        // La biblioteca todavía no lo tiene: solo queda elegir la carpeta.
        let respaldo = view.read_with(cx, |view, _| {
            assert!(view.handlers.lista.lejos[0].candidatas.is_empty());
            view.handlers.lista.lejos[0].respaldo.clone()
        });
        paso(cx, &|view, cx| view.mirar_carpeta(respaldo.clone(), datos.clone(), cx));
        view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::Fallo(_))) && view.handlers.a_mano.is_none());
        });
        paso(cx, &|view, cx| view.mirar_carpeta(respaldo.clone(), movido.clone(), cx));
        let a_mano = view.read_with(cx, |view, _| {
            assert!(view.handlers.nota.is_none() && view.handlers.lista.aplicados.is_empty());
            view.handlers.a_mano.clone().unwrap().1
        });

        // Cuando la biblioteca lo encuentra, se vuelve a leer sola.
        let edition = tessel_core::scanners::DiscoveredGame {
            id: "local-otro nombre".into(),
            title: "Otro nombre".into(),
            source: GameSource::LocalCustom,
            install_dir: movido.clone(),
            exe_path: None,
            steam_app_id: None,
            cover_path: None,
            cover_url: None,
        };
        catalogo.update(cx, |catalogo, _| {
            catalogo.games = vec![std::rc::Rc::new(crate::state::GameCardModel {
                canonical_id: "otronombre".into(),
                title: "Otro nombre".into(),
                source: GameSource::LocalCustom,
                editions: vec![edition],
                preferred_cover: None,
                thumbnail_path: None,
                hours_played: None,
                last_played: None,
                installed: true,
                multiplayer: None,
            })];
        });
        paso(cx, &|view, cx| {
            view.handlers.leido = true;
            view.biblioteca_cambio(cx);
            assert!(!view.handlers.leido);
            view.leer_handlers(cx);
        });
        view.read_with(cx, |view, _| {
            assert_eq!(view.handlers.lista.lejos[0].candidatas, [a_mano.clone()]);
            assert!(view.handlers.lista.aplicados.is_empty());
        });
        paso(cx, &|view, cx| view.reconectar(respaldo.clone(), a_mano.clone(), cx));
        let root = view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::Reconectado)));
            assert!(view.handlers.lista.lejos.is_empty() && view.handlers.a_mano.is_none());
            view.handlers.lista.aplicados[0].0.clone()
        });
        assert_eq!(fs::read_to_string(movido.join("config/red.cfg")).unwrap(), "max_jugadores 2\n");
        paso(cx, &|view, cx| view.deshacer_handler(root.clone(), false, cx));
        assert_eq!(fs::read_to_string(movido.join("config/red.cfg")).unwrap(), "max_jugadores 1\n");
    }

    /// El respaldo de un juego desinstalado: hay que pedirlo y confirmarlo.
    #[gpui_kit::test]
    async fn the_backup_of_an_uninstalled_game_needs_a_confirmation(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let juego = dir.path().join("juegos/Uno");
        for folder in ["bin", "config"] {
            fs::create_dir_all(juego.join(folder)).unwrap();
        }
        fs::write(juego.join("bin/juego.exe"), "").unwrap();
        fs::write(juego.join("config/video.ini"), "[Video]\nPantallaCompleta=1\n").unwrap();
        fs::write(juego.join("config/red.cfg"), "max_jugadores 1\n").unwrap();
        let datos = dir.path().join("datos");
        let raw = include_str!("../../../../tessel-handlers/ejemplos/configuracion-local.toml");
        let listo = plan(&Handler::parse(raw).unwrap(), &juego, 2).unwrap();
        apply(&listo, &Carpetas::en(&datos).respaldos).unwrap();
        fs::remove_dir_all(&juego).unwrap();

        let catalogo = cx.new(|_| CatalogStore::default());
        let view = cx.new(|_| {
            let mut view = SectionsView::new(super::super::Section::Handlers, Palette::for_preset(&Default::default(), true));
            view.handlers = Handlers::new(Some(&datos), catalogo);
            view
        });
        let paso = |cx: &mut TestAppContext, f: &dyn Fn(&mut SectionsView, &mut Context<SectionsView>)| {
            view.update(cx, |view, cx| f(view, cx));
            cx.run_until_parked();
            view.read_with(cx, |view, _| assert!(!view.handlers.ocupado));
        };
        paso(cx, &|view, cx| view.leer_handlers(cx));
        let (respaldo, sobrante) = view.read_with(cx, |view, _| {
            let lejos = &view.handlers.lista.lejos[0];
            (lejos.respaldo.clone(), lejos.sobrante.unwrap())
        });
        assert_eq!(sobrante.files, 2);
        // Sin haberlo pedido no se borra nada.
        paso(cx, &|view, cx| view.borrar_respaldo(respaldo.clone(), cx));
        assert!(respaldo.backup.is_dir());
        // El juego vuelve entre la pregunta y la respuesta: tampoco.
        view.update(cx, |view, _| view.handlers.por_borrar = Some((respaldo.clone(), sobrante)));
        fs::create_dir(&juego).unwrap();
        paso(cx, &|view, cx| view.borrar_respaldo(respaldo.clone(), cx));
        assert!(respaldo.backup.is_dir());
        view.read_with(cx, |view, _| assert!(matches!(view.handlers.nota, Some(Nota::Fallo(_)))));

        fs::remove_dir(&juego).unwrap();
        view.update(cx, |view, _| view.handlers.por_borrar = Some((respaldo.clone(), sobrante)));
        paso(cx, &|view, cx| view.borrar_respaldo(respaldo.clone(), cx));
        assert!(!respaldo.backup.exists());
        view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::RespaldoBorrado)));
            assert!(view.handlers.lista.lejos.is_empty());
        });
    }
}
