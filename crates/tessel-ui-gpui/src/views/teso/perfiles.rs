//! Pestaña «Perfiles» de «Tu Teso»: la lista, los datos de cada uno y sus diálogos.

use std::path::{Path, PathBuf};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_core::profiles::{ImportChoice, PlayerProfile};

use super::{Modo, TesoView, boton, caja, columna, marcado, rejilla, retrato, rotulo, titulo, ventana};
use crate::{
    idioma::{Idioma, tablero, teso as i18n},
    perfiles::{
        Cambio, Carga, Dialogo, PerfilesStore, disco::EXTENSION, mapeo_en_texto, ruta_simple, teso_de,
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
fn nombre_de_archivo(nombre: &str, idioma: Idioma) -> String {
    let limpio: String = nombre
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '-' })
        .collect();
    let limpio = limpio.trim_matches([' ', '-']);
    let base = if limpio.is_empty() {
        i18n::NOMBRE_PERFIL_DEFECTO_ARCHIVO.get(idioma)
    } else {
        limpio
    };
    format!("{base}.{EXTENSION}")
}

/// Lo que se sabe de las partidas antes de quitar un perfil.
fn texto_de_partidas(
    cuenta: &Result<(usize, usize), String>,
    carpeta: &str,
    idioma: Idioma,
) -> String {
    match cuenta {
        Ok((0, 0)) => i18n::SIN_PARTIDAS_GUARDADAS.get(idioma).to_owned(),
        Ok((partidas, respaldos)) => {
            i18n::tiene_partidas_y_respaldos(idioma, *partidas, *respaldos, carpeta)
        }
        Err(error) => i18n::no_comprobar_partidas(idioma, error, carpeta),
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
        let idioma = self.stores.idioma(cx);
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
            .child(titulo(i18n::TU_TESO.get(idioma)))
            .child(div().w(px(8.)))
            .child(pestana("teso-seccion-teso", i18n::TAB_TESO.get(idioma), Modo::Editor, cx))
            .child(pestana(
                "teso-seccion-perfiles",
                i18n::TAB_PERFILES.get(idioma),
                Modo::Perfiles,
                cx,
            ))
            .children(activo.map(|nombre| {
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_color(rgb(p.ink_muted))
                    .child(tablero::perfil_activo(idioma, &nombre))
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
            let idioma = self.stores.idioma(cx);
            return self.avisar(i18n::ESCRIBE_UN_NOMBRE.get(idioma), true, cx);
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
            let idioma = self.stores.idioma(cx);
            return self.avisar(i18n::TESO_SIN_GUARDAR.get(idioma), true, cx);
        }
        self.con_perfiles(cx, |store| store.elegir(id));
    }

    fn abrir_carpeta(&self, carpeta: &Path, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        if self.stores.perfiles.read(cx).es_muestra() {
            return self.avisar(i18n::MUESTRA_SIN_CARPETA.get(idioma), false, cx);
        }
        let carpeta = PathBuf::from(ruta_simple(&carpeta.display().to_string()));
        if carpeta.is_dir() {
            cx.open_with_system(&carpeta);
        } else {
            self.avisar(
                i18n::no_se_encuentra_ruta(idioma, &carpeta.display().to_string()),
                true,
                cx,
            );
        }
    }

    fn elegir_paquete(&self, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let elegido = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(i18n::IMPORTAR_PERFIL.get(idioma).into()),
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
                    let idioma = este.stores.idioma(cx);
                    este.avisar(
                        tablero::selector_archivos_error(idioma, &error.to_string()),
                        true,
                        cx,
                    );
                }
                _ => {}
            });
        })
        .detach();
    }

    fn exportar(&self, id: String, nombre: &str, cx: &mut Context<Self>) {
        let idioma = self.stores.idioma(cx);
        let inicio = std::env::home_dir().filter(|dir| dir.is_dir()).unwrap_or_else(std::env::temp_dir);
        let elegido = cx.prompt_for_new_path(&inicio, Some(&nombre_de_archivo(nombre, idioma)));
        cx.spawn(async move |este, cx| {
            let elegido = elegido.await;
            let _ = este.update(cx, |este, cx| match elegido {
                Ok(Ok(Some(destino))) => este.con_perfiles(cx, |store| store.exportar(id, destino)),
                Ok(Err(error)) => {
                    let idioma = este.stores.idioma(cx);
                    este.avisar(
                        tablero::selector_archivos_error(idioma, &error.to_string()),
                        true,
                        cx,
                    );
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
        let idioma = self.stores.idioma(cx);
        let ancho = f32::from(area.width).min(984.) - 24.;
        let alto = f32::from(area.height).min(784.) - 24.;
        let entidad = self.stores.perfiles.clone();
        let store = entidad.read(cx);
        let (carga, dialogo) = (store.carga.clone(), store.dialogo.clone());
        let ocupado = store.ocupado(idioma);
        let estado = match (ocupado, &store.mensaje) {
            (Some(que), _) => Some((que.to_owned(), p.ink)),
            (None, Some((texto, true))) => Some((tablero::error_con_mensaje(idioma, texto), p.danger)),
            (None, Some((texto, false))) => Some((texto.clone(), p.ok)),
            (None, None) => None,
        };
        let cuerpo = match (&carga, dialogo) {
            (Carga::Lista, Some(dialogo)) => self.dialogo(p, dialogo, cx),
            (Carga::Lista, None) => self.lista(p, ancho < 660., window, cx),
            (Carga::Cargando, _) => parrafo(p, i18n::ABRIENDO_PERFILES.get(idioma)),
            (Carga::SinCarpeta, _) => parrafo(p, i18n::SESION_SIN_PERFILES.get(idioma)),
            (Carga::Fallo(error), _) => columna()
                .gap(px(10.))
                .child(div().font_weight(FontWeight::BOLD).child(i18n::PERFILES_NO_ABRIERON.get(idioma)))
                .child(parrafo(p, error.clone()))
                .child(parrafo(p, i18n::NO_SE_CAMBIO_NADA.get(idioma)))
                .child(div().flex().child(self.hacer(
                    p,
                    "perfiles-reintentar",
                    i18n::VOLVER_A_INTENTAR.get(idioma),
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
                    .child(i18n::CERRAR.get(idioma))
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
        let idioma = self.stores.idioma(cx);
        let store = self.stores.perfiles.read(cx);
        let libre = store.ocupado(idioma).is_none();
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
                    .child(div().font_weight(FontWeight::BOLD).child(i18n::PARTIDA_RECUPERADA.get(idioma)))
                    .child(parrafo(p, i18n::partida_recuperada_desc(idioma, &ruta)))
                    .child(
                        fila()
                            .child(self.hacer(
                                p,
                                ("recuperada-abrir", i),
                                i18n::ABRIR_CARPETA.get(idioma),
                                true,
                                cx,
                                move |este, cx| este.abrir_carpeta(&partida, cx),
                            ))
                            .child(self.hacer(
                                p,
                                ("recuperada-lista", i),
                                i18n::YA_LA_REVISE.get(idioma),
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
            let cuantas = i18n::copias_conservadas(idioma, copias.len());
            avisos.push(
                caja(p)
                    .child(div().font_weight(FontWeight::BOLD).child(cuantas))
                    .child(parrafo(p, i18n::COPIAS_CONSERVADAS_DESC.get(idioma)))
                    .child(fila().child(self.hacer(
                        p,
                        "copias-limpiar",
                        i18n::LIMPIAR.get(idioma),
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
        let idioma = self.stores.idioma(cx);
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
                (true, Some(asiento)) => i18n::perfil_activo_y_asiento(idioma, asiento + 1),
                (true, None) => i18n::PERFIL_ACTIVO_ETIQUETA.get(idioma).to_owned(),
                (false, Some(asiento)) => i18n::perfil_en_p(idioma, asiento + 1),
                (false, None) => {
                    i18n::etiqueta_mando_preferido(idioma, &perfil.preferred_controller).to_owned()
                }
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
        let libre = entidad.read(cx).ocupado(idioma).is_none();
        let izquierda = columna()
            .flex_shrink_0()
            .w(px(if angosto { 210. } else { 290. }))
            .gap(px(8.))
            .children(tarjetas)
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(
                        self.hacer(
                            p,
                            "perfil-crear",
                            i18n::CREAR_PERFIL.get(idioma),
                            true,
                            cx,
                            Self::crear,
                        )
                        .flex_1(),
                    )
                    .child(
                        self.hacer(
                            p,
                            "perfil-importar",
                            i18n::IMPORTAR.get(idioma),
                            libre,
                            cx,
                            |este, cx| {
                                este.con_perfiles(cx, |store| store.dialogo = Some(Dialogo::Importar));
                            },
                        )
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
        let idioma = self.stores.idioma(cx);
        let store = self.stores.perfiles.read(cx);
        let perfil = self.mirado(store)?.clone();
        let activo = store.activo().is_some_and(|activo| activo.id == perfil.id);
        let unico = store.perfiles().len() < 2;
        let libre = store.ocupado(idioma).is_none();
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
                    .child(self.hacer(
                        p,
                        "perfil-renombrar",
                        i18n::RENOMBRAR.get(idioma),
                        true,
                        cx,
                        move |este, _| {
                            este.nombre = Some((id.clone(), actual.clone()));
                        },
                    ))
            }
        };
        let suyo = &perfil.preferred_controller;
        // Un paquete puede traer un mando que esta versión no ofrece: se enseña igual.
        let otro = (!MANDOS.contains(&suyo.as_str())).then(|| suyo.clone());
        let mandos = MANDOS.iter().map(|m| (*m).to_owned()).chain(otro).enumerate();
        let mandos: Vec<_> = mandos
            .map(|(i, mando)| {
                let elegido = *suyo == mando;
                let texto = i18n::etiqueta_mando_preferido(idioma, &mando).to_owned();
                let id = id.clone();
                self.hacer(p, ("perfil-mando", i), texto, true, cx, move |este, cx| {
                    let cambio = Cambio::Mando(id.clone(), mando.clone());
                    este.con_perfiles(cx, |store| store.cambiar(cambio));
                })
                .when(elegido, |el| marcado(el, p))
            })
            .collect();
        let usar = {
            let id = id.clone();
            self.hacer(
                p,
                "perfil-usar",
                if activo {
                    i18n::EN_USO.get(idioma)
                } else {
                    i18n::USAR.get(idioma)
                },
                !activo,
                cx,
                move |este, cx| este.usar(&id, cx),
            )
        };
        let exportar = {
            let (id, nombre) = (id.clone(), perfil.nickname.clone());
            self.hacer(p, "perfil-exportar", i18n::EXPORTAR.get(idioma), libre, cx, move |este, cx| {
                este.exportar(id.clone(), &nombre, cx)
            })
        };
        let respaldos = {
            let id = id.clone();
            self.hacer(
                p,
                "perfil-respaldos",
                i18n::RESTAURAR_RESPALDO.get(idioma),
                libre,
                cx,
                move |este, cx| {
                    este.con_perfiles(cx, |store| store.ver_respaldos(&id));
                },
            )
        };
        let min_perfil_tip = i18n::MINIMO_UN_PERFIL.get(idioma);
        let quitar = self
            .hacer(p, "perfil-quitar", i18n::QUITAR.get(idioma), libre && !unico, cx, move |este, cx| {
                este.con_perfiles(cx, |store| store.preguntar_quitar(&id));
            })
            .when(unico, |el| {
                el.tooltip(move |_, cx| crate::views::theme::hint(min_perfil_tip, cx))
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
                                i18n::ES_TU_PERFIL_TESO.get(idioma)
                            } else {
                                i18n::USALO_PRIMERO_TESO.get(idioma)
                            },
                        ))),
                )
                .child(rotulo(p, i18n::MANDO_PREFERIDO.get(idioma)))
                .child(rejilla().children(mandos))
                .child(rotulo(p, i18n::MAPEO.get(idioma)))
                .child(parrafo(
                    p,
                    i18n::mapeo_se_cambia_en_mandos(idioma, &mapeo_en_texto(&perfil, idioma)),
                ))
                .child(parrafo(p, i18n::NOTA_PERFILES_MANDO.get(idioma)))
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
        let idioma = self.stores.idioma(cx);
        let con_foco = self.foco_nombre.is_focused(window);
        let campo = div()
            .id("perfil-nombre")
            .role(Role::TextInput)
            .aria_label(i18n::NOMBRE_DEL_PERFIL.get(idioma))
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
            .child(self.hacer(
                p,
                "perfil-nombre-guardar",
                i18n::GUARDAR.get(idioma),
                true,
                cx,
                Self::renombrar,
            ))
            .child(self.hacer(
                p,
                "perfil-nombre-cancelar",
                i18n::CANCELAR.get(idioma),
                true,
                cx,
                |este, _| este.nombre = None,
            ))
    }

    // ---- Diálogos ----

    fn dialogo(&self, p: ThemePalette, dialogo: Dialogo, cx: &mut Context<Self>) -> Div {
        let idioma = self.stores.idioma(cx);
        let entidad = self.stores.perfiles.clone();
        let store = entidad.read(cx);
        let libre = store.ocupado(idioma).is_none();
        let de_quien = match &dialogo {
            Dialogo::Quitar { id, .. } | Dialogo::Respaldos { id, .. } | Dialogo::Restaurar { id, .. } => {
                store.perfil(id).cloned()
            }
            _ => None,
        };
        let nombre = de_quien
            .as_ref()
            .map_or(i18n::ESTE_PERFIL.get(idioma).to_owned(), |perfil| {
                perfil.nickname.clone()
            });
        let carpeta = store
            .carpeta
            .clone()
            .unwrap_or_else(|| PathBuf::from(i18n::PERFIL_MUESTRA_CARPETA.get(idioma)));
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
                    None => i18n::COMPROBANDO_PARTIDAS.get(idioma).to_owned(),
                    Some(cuenta) => texto_de_partidas(
                        cuenta,
                        &ruta_simple(&suya.display().to_string()),
                        idioma,
                    ),
                };
                let con_carpeta = !matches!(cuenta, None | Some(Ok((0, 0))));
                base(i18n::quitar_a_perfil(idioma, &nombre))
                    .child(parrafo(p, texto))
                    .child(parrafo(p, i18n::QUITAR_PERFIL_DESC.get(idioma)))
                    .child(
                        botones()
                            .child(cancelar(i18n::CANCELAR.get(idioma), cx))
                            .when(con_carpeta, |el| {
                                el.child(self.hacer(
                                    p,
                                    "dialogo-carpeta",
                                    i18n::ABRIR_CARPETA.get(idioma),
                                    true,
                                    cx,
                                    move |este, cx| este.abrir_carpeta(&suya, cx),
                                ))
                            })
                            .child(destacado(
                                aceptar(
                                    i18n::QUITAR_PERFIL_BTN.get(idioma).to_owned(),
                                    cuenta.is_some(),
                                    None,
                                    cx,
                                ),
                                ROJO,
                            )),
                    )
            }
            Dialogo::Importar => base(i18n::ANTES_DE_IMPORTAR.get(idioma).to_owned())
                .child(parrafo(p, i18n::ANTES_DE_IMPORTAR_DESC.get(idioma)))
                .child(parrafo(p, i18n::ANTES_DE_IMPORTAR_CONFLICTO.get(idioma)))
                .child(botones().child(cancelar(i18n::CANCELAR.get(idioma), cx)).child(self.hacer(
                    p,
                    "dialogo-elegir",
                    i18n::YA_LO_CERRE.get(idioma),
                    libre,
                    cx,
                    |este, cx| {
                        este.con_perfiles(cx, |store| store.dialogo = None);
                        if este.stores.perfiles.read(cx).es_muestra() {
                            let idioma = este.stores.idioma(cx);
                            este.avisar(i18n::MUESTRA_NO_IMPORTA.get(idioma), false, cx);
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
                                            perfil.map_or(
                                                i18n::FUERA_DE_LA_LISTA.get(idioma).to_owned(),
                                                |x| x.nickname.clone(),
                                            ),
                                        ))
                                        .children(perfil.map(|x| {
                                            linea(
                                                i18n::etiqueta_mando_preferido(
                                                    idioma,
                                                    &x.preferred_controller,
                                                )
                                                .to_owned(),
                                            )
                                        }))
                                        .children(perfil.map(|x| {
                                            linea(if x.has_remaps() {
                                                mapeo_en_texto(x, idioma)
                                            } else {
                                                i18n::SIN_MAPEO_GUARDADO.get(idioma).to_owned()
                                            })
                                        }))
                                        .child(linea(partidas)),
                                ),
                        )
                };
                let partidas = |n| i18n::archivos_de_partida(idioma, n);
                let aqui = locales.map_or_else(
                    |error| i18n::no_contar_partidas(idioma, &error),
                    partidas,
                );
                let nombre = conflicto
                    .local_nickname
                    .clone()
                    .unwrap_or_else(|| i18n::LO_DE_ESTA_PC.get(idioma).to_owned());
                base(i18n::PERFIL_YA_EN_PC.get(idioma).to_owned())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.))
                            .child(version(
                                i18n::EN_ESTA_PC.get(idioma),
                                conflicto.local_profile.as_ref(),
                                aqui,
                            ))
                            .child(version(
                                i18n::EN_EL_ARCHIVO.get(idioma),
                                Some(&conflicto.bundle_profile),
                                partidas(conflicto.bundle_saves),
                            )),
                    )
                    .child(parrafo(p, i18n::CONFLICTO_EXPLICACION.get(idioma)))
                    .child(parrafo(p, i18n::CONFLICTO_CERRAR_JUEGO.get(idioma)))
                    .child(
                        botones()
                            .child(cancelar(i18n::CANCELAR.get(idioma), cx))
                            .child(aceptar(
                                i18n::AGREGAR_COMO_NUEVO.get(idioma).to_owned(),
                                true,
                                Some(ImportChoice::AddAsNew),
                                cx,
                            ))
                            .child(destacado(
                                aceptar(
                                    i18n::reemplazar_perfil(idioma, &nombre),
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
                    None => parrafo(p, i18n::BUSCANDO_RESPALDOS.get(idioma)),
                    Some(lista) if lista.is_empty() => parrafo(p, i18n::SIN_RESPALDOS.get(idioma)),
                    Some(lista) => columna()
                        .gap(px(6.))
                        .child(parrafo(p, i18n::ELIGE_MOMENTO_VOLVER.get(idioma)))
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
                base(i18n::respaldos_de(idioma, &nombre))
                    .child(cuerpo)
                    .child(botones().child(cancelar(i18n::VOLVER.get(idioma), cx)))
            }
            Dialogo::Restaurar { respaldo, .. } => {
                base(i18n::volver_al_respaldo_del(idioma, &respaldo.fecha))
                    .child(parrafo(p, i18n::restaurar_respaldo_desc(idioma, &nombre)))
                    .child(parrafo(p, i18n::RESTAURAR_CERRAR_JUEGO.get(idioma)))
                    .child(
                        botones()
                            .child(cancelar(i18n::VOLVER.get(idioma), cx))
                            .child(destacado(
                                aceptar(i18n::RESTAURAR.get(idioma).to_owned(), true, None, cx),
                                ROJO,
                            )),
                    )
            }
            Dialogo::Limpiar(copias) => {
                base(i18n::borrar_n_copias(idioma, copias.len()))
                    .child(parrafo(p, i18n::BORRAR_COPIAS_DESC.get(idioma)))
                    .children(copias.iter().map(|copia| {
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(p.ink_muted))
                            .child(ruta_simple(&copia.display().to_string()))
                    }))
                    .child(
                        botones()
                            .child(cancelar(i18n::CANCELAR.get(idioma), cx))
                            .child(destacado(
                                aceptar(
                                    i18n::BORRAR_COPIAS_BTN.get(idioma).to_owned(),
                                    true,
                                    None,
                                    cx,
                                ),
                                ROJO,
                            )),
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
            assert_eq!(nombre_de_archivo(nombre, Idioma::Es), archivo);
        }
    }

    #[::core::prelude::v1::test]
    fn removing_says_what_happens_with_the_saves() {
        let texto = |cuenta| texto_de_partidas(&cuenta, "X", Idioma::Es);
        assert_eq!(texto(Ok((0, 0))), "No tiene partidas guardadas.");
        assert!(texto(Ok((1, 0))).starts_with("Tiene 1 archivo de partida y 0 respaldos. No se borra nada"));
        // Solo respaldos también cuenta.
        assert!(texto(Ok((0, 2))).contains("2 respaldos"));
        let fallo = texto(Err("sin permiso".to_owned()));
        assert!(fallo.contains("No se pudo comprobar") && fallo.contains("sin permiso"));
    }
}
