//! Pestaña «Perfiles» de «Tu Teso»: la lista, los datos de cada uno y sus diálogos.

use std::path::{Path, PathBuf};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::profiles::{ImportChoice, PlayerProfile};

use super::{Modo, TesoView, boton, caja, columna, marcado, rejilla, retrato, rotulo, titulo, ventana};
use crate::{
    perfiles::{
        Cambio, Carga, Dialogo, PerfilesStore, contar, disco::EXTENSION, mapeo_en_texto, ruta_simple, teso_de,
    },
    teso::{Teso, Vista},
    views::{
        artwork::line_icon, color_alpha, sections::scroll_indicator, sofa, sofa::SofaTarget,
        theme::ThemePalette,
    },
};

/// Cómo se llama cada diálogo en `--vista=perfiles-…`; el primero es la pantalla sola.
pub(crate) const DIALOGOS: [&str; 7] =
    ["", "importar", "conflicto", "quitar", "respaldos", "restaurar", "limpiar"];

const MANDOS: [&str; 5] = ["Xbox", "PlayStation", "Nintendo", "Teclado y ratón", "Genérico"];
/// En bytes, como lo mide el motor.
const MAX_NOMBRE: usize = 96;
const ROJO: u32 = 0xC62839;

/// Lo que cabe de `texto` al final de `nombre`, sin saltos de línea ni teclas de control.
fn escribir(nombre: &mut String, texto: &str) {
    for letra in texto.chars().filter(|c| !c.is_control()) {
        if nombre.len() + letra.len_utf8() > MAX_NOMBRE {
            break;
        }
        nombre.push(letra);
    }
}

/// Un nombre de archivo que acepta cualquier sistema.
fn nombre_de_archivo(nombre: &str) -> String {
    let limpio: String = nombre
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' })
        .collect();
    let limpio = limpio.trim_matches([' ', '-']);
    format!("{}.{EXTENSION}", if limpio.is_empty() { "perfil" } else { limpio })
}

/// Lo que se sabe de las partidas antes de quitar un perfil.
fn texto_de_partidas(cuenta: &Result<(usize, usize), String>, carpeta: &str) -> String {
    let queda = format!("No se borra nada: su carpeta queda en {carpeta}.");
    match cuenta {
        Ok((0, 0)) => "No tiene partidas guardadas.".to_owned(),
        Ok((partidas, respaldos)) => format!(
            "Tiene {} y {}. {queda}",
            contar(*partidas, "archivo de partida", "archivos de partida"),
            contar(*respaldos, "respaldo", "respaldos"),
        ),
        Err(error) => format!("No se pudo comprobar si tiene partidas: {error}. {queda}"),
    }
}

fn parrafo(p: ThemePalette, texto: impl Into<SharedString>) -> Div {
    div().text_size(px(13.)).line_height(px(18.)).text_color(rgb(p.ink_muted)).child(texto.into())
}

fn destacado(el: Stateful<Div>, color: u32) -> Stateful<Div> {
    el.bg(rgb(color)).border_color(color_alpha(0xFFFFFF, 215)).text_color(rgb(0xFFFFFF))
}

fn retrato_de(perfil: Option<&PlayerProfile>, size: f32) -> Div {
    retrato(&perfil.and_then(teso_de).unwrap_or_default(), Vista::Busto, size, None)
}

impl TesoView {
    /// Las dos pestañas de la ventana.
    pub(super) fn secciones(&self, p: ThemePalette, cx: &mut Context<Self>) -> Div {
        let pestana = |id: &'static str, texto: &'static str, modo: Modo, cx: &mut Context<Self>| {
            boton(p, id).when(self.modo == modo, |el| marcado(el, p)).child(texto).on_click(
                cx.listener(move |este, _, _, cx| {
                    este.modo = modo;
                    este.nombre = None;
                    cx.notify();
                }),
            )
        };
        let activo = self.stores.perfiles.read(cx).activo().map(|perfil| perfil.nickname.clone());
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            // La esquina derecha es de los botones de la ventana.
            .pr(px(120.))
            .child(titulo(super::TITULO))
            .child(div().w(px(8.)))
            .child(pestana("teso-seccion-teso", "Teso", Modo::Editor, cx))
            .child(pestana("teso-seccion-perfiles", "Perfiles", Modo::Perfiles, cx))
            .children(activo.map(|nombre| {
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_color(rgb(p.ink_muted))
                    .child(format!("Perfil activo: {nombre}"))
            }))
    }

    fn con_perfiles<T>(
        &self,
        cx: &mut Context<Self>,
        cambio: impl FnOnce(&mut PerfilesStore) -> T,
    ) -> T {
        self.stores.perfiles.update(cx, |store, cx| {
            cx.notify();
            cambio(store)
        })
    }

    fn avisar(&self, texto: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        let mensaje = Some((texto.into(), error));
        self.con_perfiles(cx, |store| store.mensaje = mensaje);
    }

    /// El que se está mirando o, si ya no está, el del usuario.
    fn mirado<'a>(&self, store: &'a PerfilesStore) -> Option<&'a PlayerProfile> {
        self.mirado.as_deref().and_then(|id| store.perfil(id)).or_else(|| store.activo())
    }

    // ---- Teclado ----

    pub(super) fn tecla_perfiles(
        &mut self,
        tecla: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if tecla.key == "escape" {
            self.volver_perfiles(window, cx);
            return;
        }
        let Some((_, nombre)) = &mut self.nombre else {
            return;
        };
        // AltGr llega como Control y Alt a la vez, y también escribe.
        let altgr = tecla.modifiers.control && tecla.modifiers.alt;
        let atajo = (tecla.modifiers.secondary(cx) || tecla.modifiers.alt) && !altgr;
        if tecla.modifiers.secondary(cx) && !altgr && tecla.key == "v" {
            let pegado = cx.read_from_clipboard().and_then(|item| item.text());
            escribir(nombre, &pegado.unwrap_or_default());
        } else if atajo {
            return;
        } else if tecla.key == "backspace" {
            nombre.pop();
        } else if tecla.key == "enter" {
            self.renombrar(cx);
        } else if tecla.key != "tab"
            && let Some(texto) = &tecla.key_char
        {
            escribir(nombre, texto);
        }
        cx.notify();
    }

    /// Cierra lo de encima: el nombre a medias, el diálogo o la ventana.
    pub(super) fn volver_perfiles(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let habia = self.nombre.take().is_some() || self.con_perfiles(cx, PerfilesStore::cancelar);
        if !habia {
            self.cerrar(window, cx);
        }
        cx.notify();
    }

    // ---- Acciones ----

    fn renombrar(&mut self, cx: &mut Context<Self>) {
        let Some((id, nombre)) = self.nombre.clone() else {
            return;
        };
        if nombre.trim().is_empty() {
            return self.avisar("Escribe un nombre.", true, cx);
        }
        self.nombre = None;
        self.con_perfiles(cx, |store| {
            // Sin cambios no hay nada que guardar.
            if store.perfil(&id).is_some_and(|perfil| perfil.nickname != nombre.trim()) {
                store.cambiar(Cambio::Renombrar(id, nombre));
            }
        });
    }

    fn crear(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.con_perfiles(cx, PerfilesStore::crear) else {
            return;
        };
        let nombre = self.stores.perfiles.read(cx).perfil(&id).map(|p| p.nickname.clone());
        self.mirado = Some(id.clone());
        self.nombre = nombre.map(|nombre| (id, nombre));
    }

    fn usar(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.editor.cambiado() {
            let aviso = "Tu Teso tiene cambios sin guardar. Guárdalos o deshazlos en la pestaña Teso.";
            return self.avisar(aviso, true, cx);
        }
        self.con_perfiles(cx, |store| store.elegir(id));
    }

    fn abrir_carpeta(&self, carpeta: &Path, cx: &mut Context<Self>) {
        if self.stores.perfiles.read(cx).es_muestra() {
            return self.avisar("Es una muestra: no hay ninguna carpeta que abrir.", false, cx);
        }
        let carpeta = PathBuf::from(ruta_simple(&carpeta.display().to_string()));
        if carpeta.is_dir() {
            cx.open_with_system(&carpeta);
        } else {
            self.avisar(format!("No se encuentra {}", carpeta.display()), true, cx);
        }
    }

    fn elegir_paquete(&self, cx: &mut Context<Self>) {
        let elegido = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Importar perfil".into()),
        });
        cx.spawn(async move |este, cx| {
            let elegido = elegido.await;
            let _ = este.update(cx, |este, cx| match elegido {
                Ok(Ok(Some(rutas))) => {
                    if let Some(paquete) = rutas.into_iter().next() {
                        este.con_perfiles(cx, |store| store.importar(paquete));
                    }
                }
                Ok(Err(error)) => {
                    este.avisar(format!("No se pudo abrir el selector de archivos: {error}"), true, cx);
                }
                _ => {}
            });
        })
        .detach();
    }

    fn exportar(&self, id: String, nombre: &str, cx: &mut Context<Self>) {
        let inicio = std::env::home_dir().filter(|dir| dir.is_dir()).unwrap_or_else(std::env::temp_dir);
        let elegido = cx.prompt_for_new_path(&inicio, Some(&nombre_de_archivo(nombre)));
        cx.spawn(async move |este, cx| {
            let elegido = elegido.await;
            let _ = este.update(cx, |este, cx| match elegido {
                Ok(Ok(Some(destino))) => este.con_perfiles(cx, |store| store.exportar(id, destino)),
                Ok(Err(error)) => {
                    este.avisar(format!("No se pudo abrir el selector de archivos: {error}"), true, cx);
                }
                _ => {}
            });
        })
        .detach();
    }

    // ---- Dibujo ----

    fn hacer(
        &self,
        p: ThemePalette,
        id: impl Into<ElementId>,
        texto: impl Into<SharedString>,
        activa: bool,
        cx: &mut Context<Self>,
        accion: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        boton(p, id)
            .child(texto.into())
            .when(!activa, |el| el.opacity(0.4).cursor_not_allowed())
            .when(activa, |el| {
                el.on_click(cx.listener(move |este, _, _, cx| {
                    accion(este, cx);
                    cx.notify();
                }))
            })
    }

    pub(super) fn perfiles(
        &self,
        p: ThemePalette,
        area: Size<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ancho = f32::from(area.width).min(984.) - 24.;
        let alto = f32::from(area.height).min(784.) - 24.;
        let entidad = self.stores.perfiles.clone();
        let store = entidad.read(cx);
        let (carga, dialogo) = (store.carga.clone(), store.dialogo.clone());
        let ocupado = store.ocupado();
        let estado = match (ocupado, &store.mensaje) {
            (Some(que), _) => Some((que.to_owned(), p.ink)),
            (None, Some((texto, true))) => Some((format!("Error: {texto}"), p.danger)),
            (None, Some((texto, false))) => Some((texto.clone(), p.ok)),
            (None, None) => None,
        };
        let cuerpo = match (&carga, dialogo) {
            (Carga::Lista, Some(dialogo)) => self.dialogo(p, dialogo, cx),
            (Carga::Lista, None) => self.lista(p, ancho < 660., window, cx),
            (Carga::Cargando, _) => parrafo(p, "Abriendo tus perfiles…"),
            (Carga::SinCarpeta, _) => {
                parrafo(p, "Esta sesión no guarda nada en tu PC, así que no hay perfiles.")
            }
            (Carga::Fallo(error), _) => columna()
                .gap(px(10.))
                .child(div().font_weight(FontWeight::BOLD).child("Tus perfiles no se pudieron abrir"))
                .child(parrafo(p, error.clone()))
                .child(parrafo(p, "No se cambió ni se reemplazó nada."))
                .child(div().flex().child(self.hacer(
                    p,
                    "perfiles-reintentar",
                    "Volver a intentar",
                    true,
                    cx,
                    |este, cx| este.con_perfiles(cx, PerfilesStore::reintentar),
                ))),
        };
        let pie = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w(px(0.)).children(estado.map(|(texto, color)| {
                div().text_color(rgb(color)).font_weight(FontWeight::SEMIBOLD).child(texto)
            })))
            .child(
                boton(p, "perfiles-cerrar")
                    .px(px(16.))
                    .child("Cerrar")
                    .on_click(cx.listener(|este, _, window, cx| este.cerrar(window, cx))),
            );
        ventana(p, ancho, alto)
            .child(self.secciones(p, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("perfiles-cuerpo")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_perfiles)
                            .pr(px(14.))
                            .child(sofa::scroll_area(Some((self.scroll_perfiles.clone(), px(0.)))))
                            .child(cuerpo)
                            .child(sofa::scroll_area(None)),
                    )
                    .child(scroll_indicator(&self.scroll_perfiles, p.border)),
            )
            .child(pie)
    }

    /// Partidas recuperadas y copias conservadas.
    fn pendientes(&self, p: ThemePalette, cx: &mut Context<Self>) -> Vec<Div> {
        let store = self.stores.perfiles.read(cx);
        let libre = store.ocupado().is_none();
        let (recuperadas, copias) = (store.recuperadas.clone(), store.copias.clone());
        let fila = || div().flex().flex_wrap().gap(px(6.));
        let mut avisos = Vec::new();
        for (i, partida) in recuperadas.into_iter().enumerate() {
            let ruta = ruta_simple(&partida.display().to_string());
            let revisada = partida.clone();
            avisos.push(
                caja(p)
                    .border_color(rgb(p.warn))
                    .bg(rgb(p.surface_2))
                    .child(div().font_weight(FontWeight::BOLD).child("Partida recuperada"))
                    .child(parrafo(
                        p,
                        format!(
                            "Una importación no terminó y volvió el perfil anterior. El juego guardó \
                             mientras tanto, y esa partida está en {ruta}. Copia lo que necesites."
                        ),
                    ))
                    .child(
                        fila()
                            .child(self.hacer(
                                p,
                                ("recuperada-abrir", i),
                                "Abrir carpeta",
                                true,
                                cx,
                                move |este, cx| este.abrir_carpeta(&partida, cx),
                            ))
                            .child(self.hacer(
                                p,
                                ("recuperada-lista", i),
                                "Ya la revisé",
                                libre,
                                cx,
                                move |este, cx| {
                                    let revisada = revisada.clone();
                                    este.con_perfiles(cx, |store| store.ya_la_revise(revisada));
                                },
                            )),
                    ),
            );
        }
        if !copias.is_empty() {
            let cuantas = contar(copias.len(), "copia conservada", "copias conservadas");
            avisos.push(
                caja(p)
                    .child(div().font_weight(FontWeight::BOLD).child(cuantas))
                    .child(parrafo(
                        p,
                        "Son las partidas que había antes de importar o restaurar. Se guardan por si \
                         un juego seguía escribiendo en ellas.",
                    ))
                    .child(fila().child(self.hacer(
                        p,
                        "copias-limpiar",
                        "Limpiar",
                        libre,
                        cx,
                        move |este, cx| {
                            let copias = copias.clone();
                            este.con_perfiles(cx, |store| store.dialogo = Some(Dialogo::Limpiar(copias)));
                        },
                    ))),
            );
        }
        avisos
    }

    fn lista(&self, p: ThemePalette, angosto: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let entidad = self.stores.perfiles.clone();
        let mirado = self.mirado(entidad.read(cx)).map(|perfil| perfil.id.clone());
        let filas: Vec<_> = entidad
            .read(cx)
            .perfiles()
            .iter()
            .map(|perfil| (perfil.clone(), entidad.read(cx).asiento_de(&perfil.id)))
            .collect();
        let activo = entidad.read(cx).activo().map(|perfil| perfil.id.clone());
        let tarjetas = filas.into_iter().enumerate().map(|(i, (perfil, asiento))| {
            let elegida = mirado.as_ref() == Some(&perfil.id);
            let nota = match (activo.as_ref() == Some(&perfil.id), asiento) {
                (true, Some(asiento)) => format!("Perfil activo · P{}", asiento + 1),
                (true, None) => "Perfil activo".to_owned(),
                (false, Some(asiento)) => format!("En P{}", asiento + 1),
                (false, None) => perfil.preferred_controller.clone(),
            };
            div()
                .id(("perfil", i))
                .sofa()
                .role(Role::Button)
                .aria_label(format!("{}, {nota}", perfil.nickname))
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(8.))
                .rounded(px(p.radio(10.)))
                .border_2()
                .border_color(rgb(if elegida { p.accent } else { p.border }))
                .bg(rgb(p.surface_2))
                .cursor_pointer()
                .tab_index(0)
                .hover(move |s| s.border_color(rgb(p.ink_muted)))
                .focus_visible(move |s| s.border_color(rgb(p.warn)))
                .child(retrato_de(Some(&perfil), 44.))
                .child(
                    columna()
                        .flex_1()
                        .child(div().truncate().font_weight(FontWeight::BOLD).child(perfil.nickname))
                        .child(
                            div().truncate().text_size(px(12.)).text_color(rgb(p.ink_muted)).child(nota),
                        ),
                )
                .on_click(cx.listener(move |este, _, _, cx| {
                    este.mirado = Some(perfil.id.clone());
                    este.nombre = None;
                    cx.notify();
                }))
        });
        let tarjetas: Vec<_> = tarjetas.collect();
        let libre = entidad.read(cx).ocupado().is_none();
        let izquierda = columna()
            .flex_shrink_0()
            .w(px(if angosto { 210. } else { 290. }))
            .gap(px(8.))
            .children(tarjetas)
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(self.hacer(p, "perfil-crear", "Crear perfil", true, cx, Self::crear).flex_1())
                    .child(
                        self.hacer(p, "perfil-importar", "Importar", libre, cx, |este, cx| {
                            este.con_perfiles(cx, |store| store.dialogo = Some(Dialogo::Importar));
                        })
                        .flex_1(),
                    ),
            );
        let derecha = columna()
            .flex_1()
            .gap(px(12.))
            .children(self.pendientes(p, cx))
            .children(self.detalle(p, window, cx));
        div().flex().items_start().gap(px(16.)).child(izquierda).child(derecha)
    }

    /// Los datos del perfil que se está mirando.
    fn detalle(&self, p: ThemePalette, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let store = self.stores.perfiles.read(cx);
        let perfil = self.mirado(store)?.clone();
        let activo = store.activo().is_some_and(|activo| activo.id == perfil.id);
        let unico = store.perfiles().len() < 2;
        let libre = store.ocupado().is_none();
        let id = perfil.id.clone();
        let nombre = match self.nombre.as_ref().filter(|(suyo, _)| *suyo == id) {
            Some((_, escrito)) => self.campo_nombre(p, escrito, window, cx),
            None => {
                let (id, actual) = (id.clone(), perfil.nickname.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child(perfil.nickname.clone()),
                    )
                    .child(self.hacer(p, "perfil-renombrar", "Renombrar", true, cx, move |este, _| {
                        este.nombre = Some((id.clone(), actual.clone()));
                    }))
            }
        };
        let suyo = &perfil.preferred_controller;
        // Un paquete puede traer un mando que esta versión no ofrece: se enseña igual.
        let otro = (!MANDOS.contains(&suyo.as_str())).then(|| suyo.clone());
        let mandos = MANDOS.iter().map(|m| (*m).to_owned()).chain(otro).enumerate();
        let mandos: Vec<_> = mandos
            .map(|(i, mando)| {
                let elegido = *suyo == mando;
                let (id, texto) = (id.clone(), mando.clone());
                self.hacer(p, ("perfil-mando", i), texto, true, cx, move |este, cx| {
                    let cambio = Cambio::Mando(id.clone(), mando.clone());
                    este.con_perfiles(cx, |store| store.cambiar(cambio));
                })
                .when(elegido, |el| marcado(el, p))
            })
            .collect();
        let usar = {
            let id = id.clone();
            self.hacer(p, "perfil-usar", if activo { "En uso" } else { "Usar" }, !activo, cx, move |este, cx| {
                este.usar(&id, cx)
            })
        };
        let exportar = {
            let (id, nombre) = (id.clone(), perfil.nickname.clone());
            self.hacer(p, "perfil-exportar", "Exportar", libre, cx, move |este, cx| {
                este.exportar(id.clone(), &nombre, cx)
            })
        };
        let respaldos = {
            let id = id.clone();
            self.hacer(p, "perfil-respaldos", "Restaurar respaldo", libre, cx, move |este, cx| {
                este.con_perfiles(cx, |store| store.ver_respaldos(&id));
            })
        };
        let quitar = self
            .hacer(p, "perfil-quitar", "Quitar", libre && !unico, cx, move |este, cx| {
                este.con_perfiles(cx, |store| store.preguntar_quitar(&id));
            })
            .when(unico, |el| {
                el.tooltip(|_, cx| crate::views::theme::hint("Tiene que quedar al menos un perfil", cx))
            });
        Some(
            caja(p)
                .gap(px(12.))
                .p(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(retrato_de(Some(&perfil), 88.))
                        .child(columna().flex_1().gap(px(6.)).child(nombre).child(parrafo(
                            p,
                            if activo {
                                "Es tu perfil: su Teso se cambia en la pestaña Teso."
                            } else {
                                "Para cambiar su Teso, úsalo primero."
                            },
                        ))),
                )
                .child(rotulo(p, "Mando preferido"))
                .child(rejilla().children(mandos))
                .child(rotulo(p, "Mapeo"))
                .child(parrafo(
                    p,
                    format!("{}. Se cambia en Mandos, en el asiento que lo use.", mapeo_en_texto(&perfil)),
                ))
                .child(parrafo(
                    p,
                    "TesselGG aún no separa las partidas por perfil al abrir un juego: cada juego usa \
                     las de siempre. El mando preferido solo queda anotado.",
                ))
                .child(
                    rejilla()
                        .child(usar)
                        .child(exportar)
                        .child(respaldos)
                        .child(quitar.text_color(rgb(p.danger))),
                ),
        )
    }

    fn campo_nombre(&self, p: ThemePalette, escrito: &str, window: &Window, cx: &mut Context<Self>) -> Div {
        let con_foco = self.foco_nombre.is_focused(window);
        let campo = div()
            .id("perfil-nombre")
            .role(Role::TextInput)
            .aria_label("Nombre del perfil")
            .track_focus(&self.foco_nombre)
            .flex()
            .flex_1()
            .min_w(px(120.))
            .items_center()
            .overflow_hidden()
            .h(px(34.))
            .px(px(10.))
            .rounded(px(p.radio(6.)))
            .border_2()
            .border_color(rgb(if con_foco { p.accent } else { p.border }))
            .bg(rgb(p.surface_2))
            .cursor_text()
            .text_size(px(15.))
            .child(escrito.to_owned())
            .when(con_foco, |el| {
                el.child(div().ml(px(1.)).w(px(2.)).h(px(18.)).flex_shrink_0().bg(rgb(p.accent_text)))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|este, _, window, cx| este.foco_nombre.focus(window, cx)),
            );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(campo)
            .child(self.hacer(p, "perfil-nombre-guardar", "Guardar", true, cx, Self::renombrar))
            .child(self.hacer(p, "perfil-nombre-cancelar", "Cancelar", true, cx, |este, _| este.nombre = None))
    }

    // ---- Diálogos ----

    fn dialogo(&self, p: ThemePalette, dialogo: Dialogo, cx: &mut Context<Self>) -> Div {
        let entidad = self.stores.perfiles.clone();
        let store = entidad.read(cx);
        let libre = store.ocupado().is_none();
        let de_quien = match &dialogo {
            Dialogo::Quitar { id, .. } | Dialogo::Respaldos { id, .. } | Dialogo::Restaurar { id, .. } => {
                store.perfil(id).cloned()
            }
            _ => None,
        };
        let nombre = de_quien.as_ref().map_or("este perfil".to_owned(), |perfil| perfil.nickname.clone());
        let carpeta = store.carpeta.clone().unwrap_or_else(|| PathBuf::from("muestra"));
        let cancelar = |texto: &'static str, cx: &mut Context<Self>| {
            self.hacer(p, "dialogo-cancelar", texto, true, cx, |este, cx| {
                este.con_perfiles(cx, PerfilesStore::cancelar);
            })
        };
        let aceptar = |texto: String, activa: bool, eleccion: Option<ImportChoice>, cx: &mut Context<Self>| {
            let id = match eleccion {
                Some(ImportChoice::AddAsNew) => "dialogo-agregar",
                _ => "dialogo-aceptar",
            };
            self.hacer(p, id, texto, activa && libre, cx, move |este, cx| {
                este.con_perfiles(cx, |store| store.confirmar(eleccion));
            })
        };
        let botones = || div().flex().flex_wrap().gap(px(8.)).mt(px(6.));
        let base = |texto: String| {
            caja(p)
                .p(px(18.))
                .gap(px(12.))
                .child(div().text_size(px(18.)).line_height(px(23.)).font_weight(FontWeight::BOLD).child(texto))
        };
        match dialogo {
            Dialogo::Quitar { id, cuenta } => {
                let suya = carpeta.join(&id);
                let texto = match &cuenta {
                    None => "Comprobando si tiene partidas…".to_owned(),
                    Some(cuenta) => {
                        texto_de_partidas(cuenta, &ruta_simple(&suya.display().to_string()))
                    }
                };
                let con_carpeta = !matches!(cuenta, None | Some(Ok((0, 0))));
                base(format!("¿Quitar a {nombre}?"))
                    .child(parrafo(p, texto))
                    .child(parrafo(
                        p,
                        "Se quitan de la lista su nombre, su Teso y su mapeo. Si quieres conservarlos, \
                         expórtalo antes.",
                    ))
                    .child(
                        botones()
                            .child(cancelar("Cancelar", cx))
                            .when(con_carpeta, |el| {
                                el.child(self.hacer(
                                    p,
                                    "dialogo-carpeta",
                                    "Abrir carpeta",
                                    true,
                                    cx,
                                    move |este, cx| este.abrir_carpeta(&suya, cx),
                                ))
                            })
                            .child(destacado(
                                aceptar("Quitar perfil".to_owned(), cuenta.is_some(), None, cx),
                                ROJO,
                            )),
                    )
            }
            Dialogo::Importar => base("Antes de importar".to_owned())
                .child(parrafo(
                    p,
                    "Cierra el juego que usa ese perfil. Si sigue abierto podría guardar mientras se \
                     importa, y la importación se detendría.",
                ))
                .child(parrafo(p, "Si el perfil ya existe, antes de cambiar nada te preguntaremos."))
                .child(botones().child(cancelar("Cancelar", cx)).child(self.hacer(
                    p,
                    "dialogo-elegir",
                    "Ya lo cerré: elegir archivo",
                    libre,
                    cx,
                    |este, cx| {
                        este.con_perfiles(cx, |store| store.dialogo = None);
                        if este.stores.perfiles.read(cx).es_muestra() {
                            este.avisar("Es una muestra: no se importa nada.", false, cx);
                        } else {
                            este.elegir_paquete(cx);
                        }
                    },
                ))),
            Dialogo::Conflicto { conflicto, locales, .. } => {
                let version = |titulo: &'static str, perfil: Option<&PlayerProfile>, partidas: String| {
                    let linea = |texto: String| div().text_color(rgb(p.ink_muted)).child(texto);
                    caja(p)
                        .flex_1()
                        .min_w(px(200.))
                        .bg(rgb(p.surface_2))
                        .child(rotulo(p, titulo))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(12.))
                                .child(retrato_de(perfil, 72.))
                                .child(
                                    columna()
                                        .flex_1()
                                        .gap(px(3.))
                                        .child(div().font_weight(FontWeight::BOLD).child(
                                            perfil.map_or("Fuera de la lista".to_owned(), |x| x.nickname.clone()),
                                        ))
                                        .children(perfil.map(|x| linea(x.preferred_controller.clone())))
                                        .children(perfil.map(|x| {
                                            linea(if x.has_remaps() {
                                                mapeo_en_texto(x)
                                            } else {
                                                "Sin mapeo guardado".to_owned()
                                            })
                                        }))
                                        .child(linea(partidas)),
                                ),
                        )
                };
                let partidas = |n| contar(n, "archivo de partida", "archivos de partida");
                let aqui = locales
                    .map_or_else(|error| format!("No se pudieron contar sus partidas: {error}"), partidas);
                let nombre = conflicto.local_nickname.clone().unwrap_or_else(|| "lo de esta PC".to_owned());
                base("Ese perfil ya está en esta PC".to_owned())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .child(version("En esta PC", conflicto.local_profile.as_ref(), aqui))
                            .child(version(
                                "En el archivo",
                                Some(&conflicto.bundle_profile),
                                partidas(conflicto.bundle_saves),
                            )),
                    )
                    .child(parrafo(
                        p,
                        "«Reemplazar» pone la versión del archivo y antes guarda un respaldo de las \
                         partidas de esta PC. Lo que el archivo no traiga se conserva. «Agregar como \
                         nuevo» deja las dos.",
                    ))
                    .child(parrafo(p, "El juego que usa este perfil tiene que estar cerrado."))
                    .child(
                        botones()
                            .child(cancelar("Cancelar", cx))
                            .child(aceptar(
                                "Agregar como nuevo".to_owned(),
                                true,
                                Some(ImportChoice::AddAsNew),
                                cx,
                            ))
                            .child(destacado(
                                aceptar(
                                    format!("Reemplazar {nombre}"),
                                    true,
                                    Some(ImportChoice::Replace),
                                    cx,
                                ),
                                ROJO,
                            )),
                    )
            }
            Dialogo::Respaldos { id, lista } => {
                let cuerpo = match lista {
                    None => parrafo(p, "Buscando respaldos…"),
                    Some(lista) if lista.is_empty() => parrafo(
                        p,
                        "Todavía no hay respaldos. TesselGG hace uno cada vez que reemplazas o restauras \
                         las partidas de un perfil.",
                    ),
                    Some(lista) => columna()
                        .gap(px(6.))
                        .child(parrafo(p, "Elige a qué momento quieres volver. El más reciente va primero."))
                        .children(lista.into_iter().enumerate().map(|(i, respaldo)| {
                            let (id, fecha) = (id.clone(), respaldo.fecha.clone());
                            self.hacer(p, ("respaldo", i), fecha, libre, cx, move |este, cx| {
                                let dialogo = Dialogo::Restaurar { id: id.clone(), respaldo: respaldo.clone() };
                                este.con_perfiles(cx, |store| store.dialogo = Some(dialogo));
                            })
                            .justify_start()
                            .child(line_icon(r#"<path d="M9 5l7 7-7 7"/>"#, p.ink_muted, 12))
                        })),
                };
                base(format!("Respaldos de {nombre}"))
                    .child(cuerpo)
                    .child(botones().child(cancelar("Volver", cx)))
            }
            Dialogo::Restaurar { respaldo, .. } => {
                base(format!("¿Volver al respaldo del {}?", respaldo.fecha))
                    .child(parrafo(
                        p,
                        format!(
                            "Las partidas de {nombre} quedarán como estaban ese día. Las de ahora se guardan \
                             antes en un respaldo nuevo, así que podrás deshacerlo. Su nombre, su Teso y \
                             su mapeo no cambian."
                        ),
                    ))
                    .child(parrafo(p, "Cierra antes el juego que usa este perfil."))
                    .child(
                        botones()
                            .child(cancelar("Volver", cx))
                            .child(destacado(aceptar("Restaurar".to_owned(), true, None, cx), ROJO)),
                    )
            }
            Dialogo::Limpiar(copias) => {
                let cuantas = contar(copias.len(), "copia conservada", "copias conservadas");
                base(format!("¿Borrar {cuantas}?"))
                    .child(parrafo(
                        p,
                        "Se borran para siempre. Los respaldos con fecha y las partidas actuales no se \
                         tocan. Cierra antes todos los juegos.",
                    ))
                    .children(copias.iter().map(|copia| {
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.ink_muted))
                            .child(ruta_simple(&copia.display().to_string()))
                    }))
                    .child(
                        botones()
                            .child(cancelar("Cancelar", cx))
                            .child(destacado(aceptar("Borrar copias".to_owned(), true, None, cx), ROJO)),
                    )
            }
        }
    }
}

/// El Teso del perfil elegido cambió por fuera del editor.
pub(super) fn otro_teso(actual: &Teso, guardado: &Teso, mismo_perfil: bool) -> bool {
    !mismo_perfil || actual != guardado
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_name_takes_only_what_fits() {
        let mut nombre = "Ana".to_owned();
        escribir(&mut nombre, " María\n\t2");
        assert_eq!(nombre, "Ana María2");
        nombre.clear();
        // Ni un byte de más, ni una letra cortada.
        escribir(&mut nombre, &"ñ".repeat(60));
        assert_eq!(nombre, "ñ".repeat(48));
        escribir(&mut nombre, "a");
        assert_eq!(nombre.len(), MAX_NOMBRE);
    }

    #[::core::prelude::v1::test]
    fn exported_names_work_on_every_system() {
        for (nombre, archivo) in [
            ("Ana", "Ana.tesselprofile"),
            ("Host (P1)", "Host -P1.tesselprofile"),
            ("../../fuera", "fuera.tesselprofile"),
            ("C:\\x|y?", "C--x-y.tesselprofile"),
            ("José ñ", "José ñ.tesselprofile"),
            ("???", "perfil.tesselprofile"),
        ] {
            assert_eq!(nombre_de_archivo(nombre), archivo);
        }
    }

    #[::core::prelude::v1::test]
    fn removing_says_what_happens_with_the_saves() {
        let texto = |cuenta| texto_de_partidas(&cuenta, "X");
        assert_eq!(texto(Ok((0, 0))), "No tiene partidas guardadas.");
        assert!(texto(Ok((1, 0))).starts_with("Tiene 1 archivo de partida y 0 respaldos. No se borra nada"));
        // Solo respaldos también cuenta.
        assert!(texto(Ok((0, 2))).contains("2 respaldos"));
        let fallo = texto(Err("sin permiso".to_owned()));
        assert!(fallo.contains("No se pudo comprobar") && fallo.contains("sin permiso"));
    }
}
