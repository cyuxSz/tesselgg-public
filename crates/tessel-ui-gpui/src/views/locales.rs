//! Los juegos locales en Ajustes: la lista de carpetas y el aviso que sale antes de la primera.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

use flume::Sender;
use gpui_kit::{base::FocusTrapElement, prelude::FluentBuilder, *};

use super::{
    artwork::line_icon,
    overlays::say,
    shell::MainWindow,
    sofa::{self, SofaTarget},
    theme::{ThemePalette, hint, shape},
};
use crate::{
    bridge::{self, BackendCommand},
    idioma::{self, Idioma},
    locales::{aceptar, agregar, quitar, responsabilidad, rutas},
    state::{AppStores, ThemeAtmosphereStore},
};

const PALOMA: &str = r#"<path d="m5 12 5 5 9-10"/>"#;
const CERRAR: &str = r#"<path d="M5 5l14 14M5 19L19 5"/>"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boton {
    Casilla,
    Cancelar,
    Aceptar,
}

/// El aviso de la primera carpeta. Cerrarlo de cualquier forma que no sea aceptar es cancelar.
#[derive(Clone, Default)]
pub(super) struct Aviso {
    abierto: Rc<Cell<bool>>,
    marcada: Rc<Cell<bool>>,
    foco: Rc<RefCell<Option<FocusHandle>>>,
}

impl Aviso {
    pub(super) fn abrir(&self) {
        self.marcada.set(false);
        self.abierto.set(true);
    }

    pub(super) fn abierto(&self) -> bool {
        self.abierto.get()
    }

    /// Dice si estaba abierto.
    pub(super) fn cerrar(&self) -> bool {
        self.marcada.set(false);
        self.foco.take();
        self.abierto.replace(false)
    }

    /// Verdadero si ya se puede elegir la carpeta.
    fn pulsar(&self, boton: Boton, ajustes: &mut ThemeAtmosphereStore) -> bool {
        match boton {
            Boton::Casilla => {
                self.marcada.set(!self.marcada.get());
                false
            }
            Boton::Cancelar => {
                self.cerrar();
                false
            }
            Boton::Aceptar => aceptar(ajustes, self.marcada.get()) && self.cerrar(),
        }
    }

    /// Las carpetas elegidas y el botón para agregar otra.
    pub(super) fn seccion(
        &self,
        p: ThemePalette,
        stores: &AppStores,
        command_tx: &Sender<BackendCommand>,
        cx: &mut Context<MainWindow>,
    ) -> Div {
        let idioma = stores.idioma(cx);
        let carpetas = stores.theme_atmosphere.read(cx).local_folders.clone();
        let filas = carpetas.into_iter().enumerate().map(|(i, carpeta)| {
            let (stores, command_tx) = (stores.clone(), command_tx.clone());
            let ayuda = SharedString::from(idioma::biblioteca::local_quitar_carpeta(idioma, &carpeta));
            let quitar_tip = idioma::biblioteca::LOCAL_QUITAR_LISTA.get(idioma);
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(10.))
                .rounded(px(p.radio(shape::CONTROL)))
                .bg(rgb(p.surface_2))
                .child(div().flex_1().min_w(px(0.)).truncate().child(carpeta.clone()))
                .child(
                    div()
                        .id(("local-folder-remove", i))
                        .sofa()
                        .role(Role::Button)
                        .aria_label(ayuda)
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_center()
                        .size(px(sofa::zona(36.)))
                        .rounded(px(p.radio(shape::CONTROL)))
                        .border_2()
                        .border_color(rgba(0))
                        .cursor_pointer()
                        .tab_index(0)
                        .hover(move |s| s.border_color(rgb(p.ink_muted)))
                        .focus_visible(move |s| s.border_color(rgb(p.warn)))
                        .tooltip(move |_, cx| hint(quitar_tip, cx))
                        .child(line_icon(CERRAR, p.ink_muted, 12))
                        .on_click(move |_, _, cx| {
                            cambiar(&stores, &command_tx, cx, |ajustes| {
                                quitar(ajustes, &carpeta);
                                Ok(())
                            });
                        }),
                )
        });
        let filas: Vec<_> = filas.collect();
        let (aviso, stores, command_tx) = (self.clone(), stores.clone(), command_tx.clone());
        div().flex().flex_col().gap(px(6.)).children(filas).child(
            boton(
                p,
                "local-folder-add",
                idioma::biblioteca::LOCAL_AGREGAR_CARPETA.get(idioma),
                false,
            )
            .on_click(cx.listener(move |_, _, _, cx| {
                if stores.catalog.read(cx).demo {
                    let idioma = stores.idioma(cx);
                    say(&stores, idioma::biblioteca::LOCAL_ES_MUESTRA.get(idioma).to_owned(), cx);
                } else if stores.theme_atmosphere.read(cx).local_notice_accepted {
                    elegir(&stores, &command_tx, cx);
                } else {
                    aviso.abrir();
                    cx.notify();
                }
            })),
        )
    }

    /// El aviso, encima de toda la ventana. Nada si está cerrado.
    pub(super) fn dibujar(
        &self,
        p: ThemePalette,
        stores: &AppStores,
        command_tx: &Sender<BackendCommand>,
        window: &mut Window,
        cx: &mut Context<MainWindow>,
    ) -> Option<Div> {
        if !self.abierto.get() {
            return None;
        }
        // Recién abierto toma el foco: desde aquí Tab recorre solo sus controles.
        let foco = self.foco.borrow().clone().unwrap_or_else(|| {
            let foco = cx.focus_handle();
            foco.focus(window, cx);
            foco
        });
        self.foco.replace(Some(foco.clone()));
        let idioma = stores.idioma(cx);
        let casilla_texto = idioma::biblioteca::LOCAL_ACEPTO.get(idioma);
        let marcada = self.marcada.get();
        let al_pulsar = |el: Stateful<Div>, cual: Boton, cx: &mut Context<MainWindow>| {
            let (aviso, stores, command_tx) = (self.clone(), stores.clone(), command_tx.clone());
            el.on_click(cx.listener(move |_, _, _, cx| {
                let listo = stores.theme_atmosphere.update(cx, |ajustes, cx| {
                    cx.notify();
                    aviso.pulsar(cual, ajustes)
                });
                if listo {
                    elegir(&stores, &command_tx, cx);
                }
                cx.notify();
            }))
        };
        let casilla = div()
            .id("local-notice-check")
            .sofa()
            .role(Role::CheckBox)
            .aria_label(if marcada {
                idioma::biblioteca::LOCAL_ACEPTO_MARCADA.get(idioma)
            } else {
                casilla_texto
            })
            .flex()
            .items_center()
            .gap(px(10.))
            .min_h(px(sofa::zona(36.)))
            .px(px(8.))
            .rounded(px(p.radio(shape::CONTROL)))
            .border_2()
            .border_color(rgba(0))
            .cursor_pointer()
            .tab_index(0)
            .hover(move |s| s.border_color(rgb(p.ink_muted)))
            .focus_visible(move |s| s.border_color(rgb(p.warn)))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size(px(22.))
                    .rounded(px(p.radio(6.)))
                    .border_2()
                    .border_color(rgb(if marcada { p.accent } else { p.border }))
                    .bg(rgb(if marcada { p.accent } else { p.surface_2 }))
                    .when(marcada, |el| el.child(line_icon(PALOMA, p.on_accent(), 16))),
            )
            .child(casilla_texto);
        let casilla = al_pulsar(casilla, Boton::Casilla, cx);
        let cancelar = boton(
            p,
            "local-notice-cancel",
            idioma::biblioteca::CANCELAR.get(idioma),
            false,
        );
        let cancelar = al_pulsar(cancelar, Boton::Cancelar, cx);
        let marca_tip = idioma::biblioteca::LOCAL_MARCA_CASILLA.get(idioma);
        let aceptar = boton(
            p,
            "local-notice-accept",
            idioma::biblioteca::LOCAL_ENTIENDO_AGREGAR.get(idioma),
            true,
        )
        .when(!marcada, |el| {
            el.opacity(0.45)
                .cursor_not_allowed()
                .tooltip(move |_, cx| hint(marca_tip, cx))
        });
        let aceptar = al_pulsar(aceptar, Boton::Aceptar, cx);
        let ancho = (f32::from(window.viewport_size().width) - 28.).clamp(1., 440.);
        let titulo = idioma::biblioteca::LOCAL_ANTES_DE_AGREGAR.get(idioma);
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(super::color_alpha(0x0A0716, 170))
                .occlude()
                .child(sofa::panel_start(true))
                .child(
                    div()
                        .id("local-notice")
                        .role(Role::Dialog)
                        .aria_label(titulo)
                        .tab_group()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .w(px(ancho))
                        .p(px(20.))
                        .rounded(px(p.radio(shape::PANEL)))
                        .border_2()
                        .border_color(rgb(p.border))
                        .bg(rgb(p.surface))
                        .shadow(p.drop_shadow(shape::DROP))
                        .text_color(rgb(p.ink))
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .child(
                            div()
                                .text_size(px(20.))
                                .line_height(px(24.))
                                .font_weight(FontWeight::BOLD)
                                .child(titulo),
                        )
                        .child(responsabilidad(idioma))
                        .child(casilla)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(8.))
                                .child(cancelar)
                                .child(aceptar),
                        )
                        .focus_trap("local-notice-trap", &foco),
                )
                .child(sofa::panel_end()),
        )
    }
}

/// Qué es TesselGG y quién responde por los juegos locales. Siempre a la vista.
pub(super) fn acerca_de(p: ThemePalette, idioma: Idioma) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .child(idioma::biblioteca::LOCAL_JUEGOS_LOCALES.get(idioma)),
        )
        .child(div().text_color(rgb(p.ink_muted)).child(responsabilidad(idioma)))
}

const VERSIONES: &str = "https://github.com/cyuxSz/tesselgg-public/releases";

/// Qué versión es esta y dónde ver las nuevas. La app no pregunta sola: solo abre la página si se pulsa.
pub(super) fn version(p: ThemePalette, idioma: Idioma) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(div().font_weight(FontWeight::BOLD).child(concat!("TesselGG ", env!("CARGO_PKG_VERSION"))))
        .child(
            boton(p, "ver-versiones", idioma::ajustes::VER_VERSIONES.get(idioma), false)
                .on_click(|_, _, cx| cx.open_url(VERSIONES)),
        )
        .child(div().text_color(rgb(p.ink_muted)).child(idioma::ajustes::VER_VERSIONES_NOTA.get(idioma)))
}

fn boton(p: ThemePalette, id: &'static str, texto: &'static str, lleno: bool) -> Stateful<Div> {
    div()
        .id(id)
        .sofa()
        .role(Role::Button)
        .aria_label(texto)
        .flex()
        .items_center()
        .justify_center()
        .h(px(sofa::zona(38.)))
        .px(px(14.))
        .rounded(px(p.radio(shape::CONTROL)))
        .border_2()
        .border_color(rgb(if lleno { p.accent } else { p.border }))
        .bg(rgb(if lleno { p.accent } else { p.surface }))
        .text_color(rgb(if lleno { p.on_accent() } else { p.ink }))
        .text_size(px(13.))
        .font_weight(FontWeight::BOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .hover(move |s| s.border_color(rgb(p.ink_muted)))
        .focus_visible(move |s| s.border_color(rgb(p.warn)))
        .child(texto)
}

/// Cambia la lista y vuelve a escanear, o dice por qué no.
fn cambiar(
    stores: &AppStores,
    command_tx: &Sender<BackendCommand>,
    cx: &mut App,
    cambio: impl FnOnce(&mut ThemeAtmosphereStore) -> Result<(), String>,
) -> bool {
    let cambiado = stores.theme_atmosphere.update(cx, |ajustes, cx| {
        cx.notify();
        cambio(ajustes).map(|()| rutas(ajustes))
    });
    match cambiado {
        Ok(carpetas) => {
            bridge::change_local_folders(carpetas, &stores.catalog, command_tx, cx);
            true
        }
        Err(error) => {
            say(stores, error, cx);
            false
        }
    }
}

/// Pregunta qué carpeta agregar.
fn elegir(stores: &AppStores, command_tx: &Sender<BackendCommand>, cx: &mut App) {
    let idioma = stores.idioma(cx);
    let elegida = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(idioma::biblioteca::LOCAL_TITULO_SELECTOR.get(idioma).into()),
    });
    let (stores, command_tx) = (stores.clone(), command_tx.clone());
    cx.spawn(async move |cx| {
        let carpeta = match elegida.await {
            Ok(Ok(Some(rutas))) => rutas.into_iter().next(),
            Ok(Err(error)) => {
                cx.update(|cx| {
                    let idioma = stores.idioma(cx);
                    say(
                        &stores,
                        idioma::biblioteca::local_selector_error(idioma, &error.to_string()),
                        cx,
                    );
                });
                None
            }
            _ => None,
        };
        let Some(carpeta) = carpeta else { return };
        let agregada = cx.update(|cx| {
            cambiar(&stores, &command_tx, cx, |ajustes| agregar(ajustes, &carpeta))
        });
        if !agregada {
            return;
        }
        let ruta: PathBuf = carpeta.clone();
        let juegos = cx
            .background_executor()
            .spawn(async move {
                tessel_core::scanners::try_scan_custom_folder(&ruta)
                    .map(|juegos| juegos.len())
                    .map_err(|error| error.to_string())
            })
            .await;
        cx.update(|cx| {
            let idioma = stores.idioma(cx);
            let texto = match juegos {
                Ok(juegos) => texto_agregada(&carpeta, juegos, idioma),
                Err(error) => texto_ilegible(&carpeta, &error, idioma),
            };
            say(&stores, texto, cx);
        });
    })
    .detach();
}

fn nombre(carpeta: &Path) -> std::borrow::Cow<'_, str> {
    carpeta.file_name().unwrap_or(carpeta.as_os_str()).to_string_lossy()
}

fn texto_agregada(carpeta: &Path, juegos: usize, idioma: Idioma) -> String {
    idioma::biblioteca::local_carpeta_agregada(idioma, &nombre(carpeta), juegos)
}

fn texto_ilegible(carpeta: &Path, error: &str, idioma: Idioma) -> String {
    idioma::biblioteca::local_carpeta_ilegible(idioma, &nombre(carpeta), error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn solo_aceptar_con_la_casilla_marcada_deja_agregar() {
        let (aviso, mut ajustes) = (Aviso::default(), ThemeAtmosphereStore::default());
        assert!(!aviso.cerrar());
        // Cancelar, con la casilla marcada o sin marcar.
        for marcar in [false, true] {
            aviso.abrir();
            if marcar {
                assert!(!aviso.pulsar(Boton::Casilla, &mut ajustes));
            }
            assert!(!aviso.pulsar(Boton::Cancelar, &mut ajustes));
            assert!(!aviso.abierto.get());
        }
        // Escape, «Volver» del mando y cerrar Ajustes.
        aviso.abrir();
        aviso.pulsar(Boton::Casilla, &mut ajustes);
        assert!(aviso.cerrar() && !aviso.cerrar());
        // Aceptar sin la casilla no hace nada, y al volver a abrirlo no sigue marcada.
        aviso.abrir();
        assert!(!aviso.pulsar(Boton::Aceptar, &mut ajustes) && aviso.abierto.get());
        assert_eq!(ajustes, ThemeAtmosphereStore::default());

        aviso.pulsar(Boton::Casilla, &mut ajustes);
        assert!(aviso.pulsar(Boton::Aceptar, &mut ajustes) && !aviso.abierto.get());
        assert!(ajustes.local_notice_accepted && ajustes.local_folders.is_empty());
    }

    #[::core::prelude::v1::test]
    fn al_agregar_se_dice_cuantos_juegos_hay() {
        let texto = |juegos| texto_agregada(Path::new("juegos"), juegos, Idioma::Es);
        assert!(texto(0).contains("ninguna de las carpetas"));
        assert!(texto(1).ends_with("1 juego.") && texto(12).ends_with("12 juegos."));
        // Un disco entero no tiene nombre de carpeta.
        assert!(texto_agregada(Path::new("/"), 1, Idioma::Es).contains('/'));
    }
}
