//! Escribir un handler desde la pantalla, bajar uno del catálogo y dar un teclado a cada jugador.

use std::sync::Arc;

use tessel_handlers::{
    catalog::{self, CatalogError, Fetch, Listed},
    draft::{Draft, Suggestion, program_in, suggest},
};
use tessel_win32_ffi::keyboards::{Keyboards, Words};

use super::*;
use crate::idioma::crear as i18n;

const CADA: std::time::Duration = std::time::Duration::from_secs(1);

#[derive(Clone)]
pub(super) struct Juego {
    titulo: String,
    dir: PathBuf,
    programa: String,
}

/// Lo que se fue eligiendo para el juego.
pub(super) struct Visto {
    juego: Juego,
    sugerencia: Suggestion,
    jugadores: u8,
    ventana: bool,
    /// Una por ajuste sugerido.
    ajustes: Vec<bool>,
    separar: bool,
}

pub(super) enum Asistente {
    Eligiendo(Vec<Juego>),
    Mirado(Visto),
}

struct Web(&'static str);

impl Fetch for Web {
    fn get(&self, name: &str, max: usize) -> Result<Vec<u8>, String> {
        tessel_core::web::small_file(&format!("{}/{name}", self.0.trim_end_matches('/')), max)
    }
}

/// De dónde se baja. Ausente si esta versión no tiene catálogo.
pub(super) fn web() -> Option<Arc<dyn Fetch + Send + Sync>> {
    catalog::ADDRESS.map(|address| Arc::new(Web(address)) as _)
}

fn fallo(error: CatalogError) -> Nota {
    Nota::Fallo(match error {
        CatalogError::Rejected(rejected) => Fallo::Rechazado(rejected),
        error => Fallo::Catalogo(error),
    })
}

impl SectionsView {
    fn ediciones(&self, cx: &Context<Self>) -> Vec<(String, PathBuf, Option<PathBuf>)> {
        let Some(catalogo) = &self.handlers.catalogo else { return Vec::new() };
        let games = &catalogo.read(cx).games;
        let editions = games.iter().flat_map(|game| game.editions.iter().map(move |edition| (game, edition)));
        editions.map(|(game, edition)| (game.title.clone(), edition.install_dir.clone(), edition.exe_path.clone())).collect()
    }

    // ---- El asistente

    pub(super) fn abrir_asistente(&mut self, cx: &mut Context<Self>) {
        self.handlers.elegido = None;
        self.handlers.nota = None;
        let ediciones = self.ediciones(cx);
        let tarea = move || {
            let juegos = ediciones.into_iter().filter_map(|(titulo, dir, exe)| {
                let exe = exe.filter(|exe| exe.is_file())?;
                Some(Juego { titulo, programa: program_in(&dir, &exe)?, dir })
            });
            juegos.collect::<Vec<_>>()
        };
        self.en_fondo(cx, tarea, |this, juegos, _| this.handlers.asistente = Some(Asistente::Eligiendo(juegos)));
    }

    pub(super) fn mirar_juego(&mut self, juego: Juego, cx: &mut Context<Self>) {
        let (dir, programa) = (juego.dir.clone(), juego.programa.clone());
        self.en_fondo(cx, move || suggest(&dir, &programa), move |this, sugerencia, _| {
            this.handlers.asistente = Some(Asistente::Mirado(Visto {
                juego,
                jugadores: 4,
                ventana: sugerencia.engine.is_some(),
                ajustes: vec![true; sugerencia.settings.len()],
                separar: true,
                sugerencia,
            }));
        });
    }

    fn con_visto(&mut self, cx: &mut Context<Self>, cambiar: impl FnOnce(&mut Visto)) {
        if let Some(Asistente::Mirado(visto)) = &mut self.handlers.asistente {
            cambiar(visto);
            cx.notify();
        }
    }

    /// Lo escribe, lo guarda con los demás y lo abre para usarlo. Todavía no cambia el juego.
    pub(super) fn crear_handler(&mut self, cx: &mut Context<Self>) {
        let Some(Asistente::Mirado(visto)) = &self.handlers.asistente else { return };
        let engine = visto.sugerencia.engine.filter(|_| visto.ventana);
        let elegidos = visto.sugerencia.settings.iter().zip(&visto.ajustes).filter(|(_, si)| **si);
        let draft = Draft {
            game: visto.juego.titulo.clone(),
            program: visto.juego.programa.clone(),
            players: visto.jugadores,
            options: engine.map(|engine| engine.window_options()).unwrap_or_default(),
            settings: elegidos.map(|(setting, _)| setting.clone()).collect(),
            separate_saves: visto.separar,
        };
        let hecho = draft.write().map_err(Fallo::Rechazado);
        self.guardar_nuevo(cx, move || hecho.map(|(text, handler)| (text.into_bytes(), handler)).map_err(Nota::Fallo));
    }

    /// Guarda uno que se acaba de escribir o de bajar.
    fn guardar_nuevo(
        &mut self,
        cx: &mut Context<Self>,
        nuevo: impl FnOnce() -> Result<(Vec<u8>, Handler), Nota> + Send + 'static,
    ) {
        let Some(carpetas) = self.carpetas(cx) else { return };
        let tarea = move || {
            let (raw, handler) = nuevo()?;
            let handler = carpetas.guardar(&raw, handler).map_err(Nota::Fallo)?;
            Ok((handler, carpetas.leer()))
        };
        self.en_fondo(cx, tarea, |this, hecho, cx| match hecho {
            Ok((handler, lista)) => {
                this.handlers.asistente = None;
                this.handlers.poner(lista);
                this.elegir_handler(handler.clone(), cx);
                this.handlers.nota = Some(Nota::Agregado(handler));
            }
            Err(nota) => this.handlers.nota = Some(nota),
        });
    }

    pub(super) fn render_asistente(&self, asistente: &Asistente, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let fila = || div().flex().flex_wrap().items_center().gap(px(9.));
        let cancelar = self.boton("crear-cancelar", super::i18n::CANCELAR.get(idioma), false, cx, |this, cx| {
            this.handlers.asistente = None;
            this.handlers.nota = None;
            cx.notify();
        });
        let tarjeta = self.tarjeta().child(self.titulo(i18n::TITULO.get(idioma), 17.));
        let visto = match asistente {
            Asistente::Eligiendo(juegos) => {
                let guia = if juegos.is_empty() { i18n::SIN_JUEGOS } else { i18n::CUAL };
                let botones: Vec<_> = (juegos.iter().enumerate())
                    .map(|(i, juego)| {
                        let elegido = juego.clone();
                        self.boton(("crear-juego", i), juego.titulo.clone(), false, cx, move |this, cx| {
                            this.mirar_juego(elegido.clone(), cx)
                        })
                    })
                    .collect();
                return tarjeta
                    .child(self.texto(guia.get(idioma), p.ink_muted))
                    .child(fila().children(botones))
                    .child(fila().child(cancelar));
            }
            Asistente::Mirado(visto) => visto,
        };
        // Un botón que dice si está puesto: marcado o sin marcar.
        let marca = |id: SharedString, si: bool, texto: String, cx: &mut Context<Self>, cambiar: fn(&mut Visto, usize), n: usize| {
            let texto = format!("{} {texto}", if si { "✓" } else { "○" });
            fila().child(self.boton(id, texto, si, cx, move |this, cx| this.con_visto(cx, |visto| cambiar(visto, n))))
        };
        let motor = match visto.sugerencia.engine {
            Some(engine) => i18n::motor(idioma, engine.name()),
            None => i18n::SIN_MOTOR.get(idioma).to_owned(),
        };
        let ventana = visto.sugerencia.engine.map(|_| {
            marca("crear-ventana".into(), visto.ventana, i18n::VENTANA.get(idioma).to_owned(), cx, |visto, _| visto.ventana ^= true, 0)
        });
        let ajustes: Vec<_> = (visto.sugerencia.settings.iter().zip(&visto.ajustes).enumerate())
            .map(|(n, (setting, si))| {
                let texto = i18n::ajuste(idioma, &setting.path, &setting.key, &setting.now, &setting.value);
                marca(format!("crear-ajuste-{n}").into(), *si, texto, cx, |visto, n| visto.ajustes[n] ^= true, n)
            })
            .collect();
        let separar = marca("crear-separar".into(), visto.separar, i18n::SEPARAR.get(idioma).to_owned(), cx, |visto, _| visto.separar ^= true, 0);
        let n = visto.jugadores;
        let menos = self
            .boton_si(!self.handlers.ocupado && n > 2, "crear-menos", "−", false, cx, |this, cx| this.con_visto(cx, |visto| visto.jugadores -= 1))
            .aria_label(super::i18n::MENOS.get(idioma));
        let mas = self
            .boton_si(!self.handlers.ocupado && n < 8, "crear-mas", "+", false, cx, |this, cx| this.con_visto(cx, |visto| visto.jugadores += 1))
            .aria_label(super::i18n::MAS.get(idioma));
        let crear = self.boton("crear-listo", i18n::CREAR.get(idioma), true, cx, Self::crear_handler);
        tarjeta
            .child(self.titulo(visto.juego.titulo.clone(), 15.))
            .child(self.texto(visto.juego.programa.clone(), p.ink_muted))
            .child(self.texto(motor, p.ink))
            .children(ventana)
            .children(ajustes)
            .child(separar)
            .child(self.texto(i18n::SEPARAR_QUE.get(idioma), p.ink_muted))
            .child(
                fila()
                    .child(self.titulo(i18n::HASTA.get(idioma), 14.))
                    .child(menos)
                    .child(self.titulo(n.to_string(), 16.))
                    .child(mas),
            )
            .children(self.render_nota())
            .child(fila().child(crear).child(cancelar))
    }

    // ---- El catálogo

    /// Pide la lista. Nada se baja sin pulsar este botón.
    pub(super) fn leer_catalogo(&mut self, cx: &mut Context<Self>) {
        let Some(web) = self.handlers.web.clone() else { return };
        self.handlers.nota = None;
        let ediciones = self.ediciones(cx);
        let tarea = move || {
            let mut todos = catalog::list(&*web)?;
            // Primero los de los juegos que tiene.
            let suyo = |uno: &Listed| ediciones.iter().any(|(_, dir, _)| dir.join(&uno.program).is_file());
            todos.sort_by_cached_key(|uno| (!suyo(uno), uno.name.es.to_lowercase()));
            let suyos = todos.iter().take_while(|uno| suyo(uno)).count();
            Ok((todos, suyos))
        };
        self.en_fondo(cx, tarea, |this, hecho, _| match hecho {
            Ok(lista) => this.handlers.del_catalogo = Some(lista),
            Err(error) => this.handlers.nota = Some(fallo(error)),
        });
    }

    pub(super) fn bajar_handler(&mut self, uno: Listed, cx: &mut Context<Self>) {
        let Some(web) = self.handlers.web.clone() else { return };
        self.guardar_nuevo(cx, move || catalog::download(&*web, &uno).map_err(fallo));
    }

    pub(super) fn render_catalogo(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.handlers.web.as_ref()?;
        let (idioma, p) = (self.idioma, self.palette);
        let tarjeta = self
            .tarjeta()
            .child(self.titulo(i18n::CATALOGO.get(idioma), 17.))
            .child(self.texto(i18n::CATALOGO_QUE.get(idioma), p.ink_muted));
        let ver = self.boton("catalogo-ver", i18n::VER_CATALOGO.get(idioma), true, cx, Self::leer_catalogo);
        let Some((todos, suyos)) = &self.handlers.del_catalogo else {
            return Some(tarjeta.child(div().flex().child(ver)));
        };
        // Los que no son de sus juegos solo se cuentan: la lista puede ser muy larga.
        let filas: Vec<_> = (todos.iter().take(*suyos).enumerate())
            .map(|(n, uno)| {
                let elegido = uno.clone();
                let nombre = if idioma == Idioma::En { &uno.name.en } else { &uno.name.es };
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(9.))
                    .child(self.texto(i18n::del_catalogo(idioma, nombre, &uno.version, &uno.author), p.ink))
                    .child(self.boton(("catalogo-bajar", n), i18n::BAJAR.get(idioma), false, cx, move |this, cx| {
                        this.bajar_handler(elegido.clone(), cx)
                    }))
            })
            .collect();
        Some(tarjeta.child(self.texto(i18n::cuantos(idioma, *suyos, todos.len()), p.ink)).children(filas).child(div().flex().child(ver)))
    }

    // ---- Un teclado por jugador

    pub(super) fn abrir_teclados(&mut self, cx: &mut Context<Self>) {
        let idioma = self.idioma;
        let words = Words {
            title: i18n::TECLADOS.get(idioma).to_owned(),
            guide: i18n::TECLADOS_GUIA.get(idioma).to_owned(),
            player: i18n::JUGADOR.get(idioma).to_owned(),
            with_mouse: i18n::CON_RATON.get(idioma).to_owned(),
        };
        self.handlers.sin_teclados = None;
        self.en_fondo(cx, move || Keyboards::open(words), move |this, hecho, cx| match hecho {
            Ok(teclados) => {
                this.handlers.teclados = Some(teclados);
                this.seguir_teclados(cx);
            }
            Err(error) => this.handlers.sin_teclados = Some(match error.kind() {
                std::io::ErrorKind::NotFound => crate::idioma::partida::SIN_CONTROLADOR.get(idioma).to_owned(),
                _ => i18n::sin_teclados(idioma, &error.to_string()),
            }),
        });
    }

    /// Nota cuándo se cierra su ventana.
    fn seguir_teclados(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(CADA).await;
            let sigue = this.update(cx, |this, cx| {
                let Some(teclados) = &this.handlers.teclados else { return false };
                if teclados.closed() {
                    this.cerrar_teclados(cx);
                    return false;
                }
                let error = teclados.status().error.map(|error| i18n::sin_teclados(this.idioma, &error));
                if error.is_some() && this.handlers.sin_teclados != error {
                    this.handlers.sin_teclados = error;
                    cx.notify();
                }
                true
            });
            if !sigue.unwrap_or(false) {
                return;
            }
        })
        .detach();
    }

    fn cerrar_teclados(&mut self, cx: &mut Context<Self>) {
        // Soltarlos espera a su hilo.
        let teclados = self.handlers.teclados.take();
        cx.background_executor().spawn(async move { drop(teclados) }).detach();
        cx.notify();
    }

    pub(super) fn render_teclados(&self, cx: &mut Context<Self>) -> Div {
        let (idioma, p) = (self.idioma, self.palette);
        let boton = if self.handlers.teclados.is_some() {
            self.boton("teclados-cerrar", i18n::TECLADOS_CERRAR.get(idioma), false, cx, Self::cerrar_teclados)
        } else {
            self.boton("teclados-abrir", i18n::TECLADOS_ABRIR.get(idioma), false, cx, Self::abrir_teclados)
        };
        self.tarjeta()
            .child(self.titulo(i18n::TECLADOS.get(idioma), 17.))
            .child(self.texto(i18n::TECLADOS_QUE.get(idioma), p.ink_muted))
            .children(self.handlers.sin_teclados.clone().map(|texto| self.texto(texto, p.danger)))
            .child(div().flex().child(boton))
    }
}

#[cfg(test)]
mod tests {
    use super::{super::super::Palette, *};
    use ::core::prelude::v1::test;
    use std::{collections::BTreeMap, fs};
    use tessel_handlers::format::Permission;

    struct Carpeta(BTreeMap<String, Vec<u8>>);

    impl Fetch for Carpeta {
        fn get(&self, name: &str, _max: usize) -> Result<Vec<u8>, String> {
            self.0.get(name).cloned().ok_or_else(|| "sin red".to_owned())
        }
    }

    fn vista(cx: &mut TestAppContext, datos: &Path, web: Option<Arc<dyn Fetch + Send + Sync>>) -> Entity<SectionsView> {
        let catalogo = cx.new(|_| CatalogStore::default());
        cx.new(|_| {
            let mut view = SectionsView::new(super::super::super::Section::Handlers, Palette::for_preset(&Default::default(), true));
            view.handlers = Handlers { web, ..Handlers::new(Some(datos), catalogo) };
            view
        })
    }

    #[gpui_kit::test]
    async fn a_handler_made_here_is_saved_and_ready_to_use(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let juego = dir.path().join("Mi juego");
        fs::create_dir_all(&juego).unwrap();
        for (file, text) in [("juego.exe", ""), ("UnityPlayer.dll", ""), ("a.ini", "Fullscreen=1\n"), ("b.ini", "fullscreen=true\n")] {
            fs::write(juego.join(file), text).unwrap();
        }
        let view = vista(cx, &dir.path().join("datos"), None);
        let elegido = Juego { titulo: "Mi juego".into(), dir: juego.clone(), programa: "juego.exe".into() };
        view.update(cx, |view, cx| view.mirar_juego(elegido, cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.con_visto(cx, |visto| {
                assert_eq!((visto.ventana, visto.ajustes.len(), visto.separar), (true, 2, true));
                visto.ajustes[1] = false;
                visto.separar = false;
                visto.jugadores = 3;
            });
            let _ = view.render_asistente(view.handlers.asistente.as_ref().unwrap(), cx);
            view.crear_handler(cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.handlers.asistente.is_none());
            let handler = &view.handlers.lista.handlers[0];
            assert_eq!(view.handlers.elegido.as_ref().unwrap().handler, *handler);
            assert_eq!((handler.players(), handler.changes().len()), ([2, 3], 1));
            assert!(!handler.permissions().contains(&Permission::SeparateSaves));
        });
        // Crear no toca el juego.
        assert_eq!(fs::read_to_string(juego.join("a.ini")).unwrap(), "Fullscreen=1\n");
    }

    #[gpui_kit::test]
    async fn the_catalog_is_only_asked_on_request_and_what_it_lies_about_is_not_saved(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let raw = include_bytes!("../../../../../tessel-handlers/ejemplos/configuracion-local.toml").to_vec();
        let (names, index) = catalog::publish(std::slice::from_ref(&raw)).unwrap();
        let web = Carpeta(BTreeMap::from([(catalog::INDEX.to_owned(), index.into_bytes()), (names[0].clone(), raw)]));
        let view = vista(cx, dir.path(), Some(Arc::new(web)));
        view.update(cx, |view, cx| {
            view.leer_handlers(cx);
            assert!(view.render_catalogo(cx).is_some());
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.handlers.del_catalogo.is_none()));
        view.update(cx, |view, cx| view.leer_catalogo(cx));
        cx.run_until_parked();
        let uno = view.read_with(cx, |view, _| {
            let (todos, suyos) = view.handlers.del_catalogo.as_ref().unwrap();
            assert_eq!((todos.len(), *suyos), (1, 0));
            todos[0].clone()
        });
        let falso = Listed { sha256: "0".repeat(64), ..uno.clone() };
        view.update(cx, |view, cx| view.bajar_handler(falso, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(matches!(view.handlers.nota, Some(Nota::Fallo(Fallo::Catalogo(CatalogError::Changed)))));
            assert!(view.handlers.lista.handlers.is_empty());
        });
        view.update(cx, |view, cx| view.bajar_handler(uno, cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert_eq!(view.handlers.lista.handlers.len(), 1));
        // Sin dirección no hay botón que no haga nada.
        let sin = vista(cx, dir.path(), None);
        sin.update(cx, |view, cx| assert!(view.render_catalogo(cx).is_none()));
    }
}
