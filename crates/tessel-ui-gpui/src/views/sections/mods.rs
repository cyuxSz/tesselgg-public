//! Los mods que hay en los juegos de la biblioteca, con un interruptor cada uno.

use std::path::{Path, PathBuf};

use gpui_kit::{prelude::FluentBuilder, *};
use tessel_handlers::{
    apply::ApplyError,
    mods::{Loader, Mod, detect, set_active},
};

use super::{SectionsView, shape, toggle};
use crate::{
    handlers::Fallo,
    idioma::{handlers::fallo, mods as i18n},
    state::CatalogStore,
    views::sofa::{self, SofaTarget},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Juego {
    titulo: String,
    dir: PathBuf,
    mods: Vec<Mod>,
}

#[derive(Default)]
pub(in crate::views) struct Mods {
    catalogo: Option<Entity<CatalogStore>>,
    juegos: Vec<Juego>,
    carpetas: Vec<PathBuf>,
    leido: bool,
    /// Se está leyendo o cambiando uno: mientras, no se pulsa nada.
    ocupado: bool,
    nota: Option<ApplyError>,
}

/// Los juegos que tienen alguno. Los que no se pueden leer no se nombran: casi siempre es una carpeta que ya
/// no está, y de eso avisa la biblioteca.
fn con_mods(juegos: Vec<(String, PathBuf)>) -> Vec<Juego> {
    let mut vistos: Vec<PathBuf> = Vec::new();
    let mut con_mods: Vec<Juego> = Vec::new();
    for (titulo, dir) in juegos {
        if dir.as_os_str().is_empty() || vistos.contains(&dir) {
            continue;
        }
        vistos.push(dir.clone());
        if let Ok(mods) = detect(&dir)
            && !mods.is_empty()
        {
            con_mods.push(Juego { titulo, dir, mods });
        }
    }
    con_mods.sort_by_cached_key(|juego| juego.titulo.to_lowercase());
    con_mods
}

fn cargador(loader: Loader) -> &'static str {
    match loader {
        Loader::BepInEx => "BepInEx",
        Loader::MelonLoader => "MelonLoader",
        Loader::Smapi => "SMAPI",
        Loader::Jar => "Java",
        Loader::Pak => "Unreal",
    }
}

impl Mods {
    pub(in crate::views) fn new(catalogo: Entity<CatalogStore>) -> Self {
        Self { catalogo: Some(catalogo), ..Self::default() }
    }

    /// Al volver a la pantalla se lee otra vez.
    pub(super) fn stale(&mut self) {
        self.leido = false;
        self.nota = None;
    }
}

impl SectionsView {
    pub(super) fn biblioteca_de_mods_cambio(&mut self, cx: &mut Context<Self>) {
        let Some(catalogo) = &self.mods.catalogo else { return };
        let carpetas = catalogo.read(cx).games.iter().flat_map(|juego| &juego.editions).map(|edicion| &edicion.install_dir);
        if self.mods.leido && carpetas.ne(&self.mods.carpetas) {
            self.mods.stale();
            cx.notify();
        }
    }

    fn leer_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.leido = true;
        self.mods.ocupado = true;
        let juegos: Vec<(String, PathBuf)> = self.mods.catalogo.as_ref().map_or_else(Vec::new, |catalogo| {
            let juegos = &catalogo.read(cx).games;
            let ediciones = juegos.iter().flat_map(|juego| juego.editions.iter().map(|edicion| (juego.title.clone(), edicion.install_dir.clone())));
            ediciones.collect()
        });
        self.mods.carpetas = juegos.iter().map(|(_, dir)| dir.clone()).collect();
        self.con_mods_en_fondo(cx, move || con_mods(juegos), |mods, juegos| mods.juegos = juegos);
    }

    fn con_mods_en_fondo<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        tarea: impl FnOnce() -> R + Send + 'static,
        luego: impl FnOnce(&mut Mods, R) + 'static,
    ) {
        let hecho = cx.background_executor().spawn(async move { tarea() });
        cx.spawn(async move |this, cx| {
            let hecho = hecho.await;
            let _ = this.update(cx, |this, cx| {
                this.mods.ocupado = false;
                luego(&mut this.mods, hecho);
                cx.notify();
            });
        })
        .detach();
    }

    fn cambiar_mod(&mut self, dir: &Path, item: Mod, cx: &mut Context<Self>) {
        if self.mods.ocupado {
            return;
        }
        self.mods.ocupado = true;
        self.mods.nota = None;
        let (carpeta, dir) = (dir.to_owned(), dir.to_owned());
        let tarea = move || {
            let hecho = set_active(&carpeta, &item, !item.active);
            (hecho.err(), detect(&carpeta).unwrap_or_default())
        };
        self.con_mods_en_fondo(cx, tarea, move |mods, (error, ahora)| {
            mods.nota = error;
            if let Some(juego) = mods.juegos.iter_mut().find(|juego| juego.dir == dir) {
                juego.mods = ahora;
            }
            mods.juegos.retain(|juego| !juego.mods.is_empty());
        });
        cx.notify();
    }

    pub(super) fn render_own_mods(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let idioma = self.idioma;
        let p = self.palette;
        if !self.mods.leido && !self.mods.ocupado {
            self.leer_mods(cx);
        }
        let cabecera = div()
            .flex()
            .flex_wrap()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(self.heading(crate::idioma::secciones::MODS_TITULO.get(idioma), i18n::SUBTITULO.get(idioma)))
            .child(self.boton_si(!self.mods.ocupado, "mods-buscar", i18n::BUSCAR.get(idioma), false, cx, |this, cx| {
                this.mods.stale();
                cx.notify();
            }));
        let nota = self.mods.nota.clone().map(|error| {
            self.tarjeta().child(self.texto(fallo(idioma, &Fallo::Juego(error)), p.danger))
        });
        let vacio = self.mods.juegos.is_empty().then(|| {
            let texto = if self.mods.ocupado { i18n::LEYENDO } else { i18n::VACIO };
            self.tarjeta().child(self.texto(texto.get(idioma), p.ink_muted))
        });
        let juegos: Vec<_> = self.mods.juegos.iter().enumerate().map(|(n, juego)| self.render_juego_con_mods(n, juego, cx)).collect();
        self.page("mods-page").child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(900.))
                .gap(px(14.))
                .child(cabecera)
                .children(nota)
                .children(vacio)
                .children(juegos),
        )
    }

    fn render_juego_con_mods(&self, n: usize, juego: &Juego, cx: &mut Context<Self>) -> Div {
        let idioma = self.idioma;
        let p = self.palette;
        let activos = juego.mods.iter().filter(|item| item.active).count();
        let filas = juego.mods.iter().enumerate().map(|(i, item)| {
            let (dir, elegido) = (juego.dir.clone(), item.clone());
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(p.radio(shape::CONTROL)))
                .bg(rgb(p.surface_2))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(0.))
                        .items_center()
                        .gap(px(9.))
                        .child(div().min_w(px(0.)).truncate().text_size(px(14.5)).font_weight(FontWeight::BOLD).child(item.name.clone()))
                        .child(self.pill(cargador(item.loader), p.ink_muted)),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("mod-{n}-{i}")))
                        .sofa()
                        .role(Role::Button)
                        .aria_label(i18n::cambiar(idioma, &item.name, item.active))
                        .flex_shrink_0()
                        .py(px(sofa::margen(24.)))
                        .when(self.mods.ocupado, |el| el.opacity(0.45))
                        .cursor_pointer()
                        .child(toggle(p, item.active, None))
                        .on_click(cx.listener(move |this, _, _, cx| this.cambiar_mod(&dir, elegido.clone(), cx))),
                )
        });
        let filas: Vec<_> = filas.collect();
        self.tarjeta()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(9.))
                    .child(self.titulo(juego.titulo.clone(), 17.))
                    .child(self.counter(crate::idioma::secciones::mods_resumen(idioma, juego.mods.len(), activos))),
            )
            .children(filas)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::{Palette, Section}, *};
    use ::core::prelude::v1::test;

    #[gpui_kit::test]
    fn mods_follow_folder_changes_even_during_a_read(cx: &mut TestAppContext) {
        use crate::state::{DiscoveredGame, GameSource};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("mods")).unwrap();
        std::fs::write(dir.path().join("mods/mapa.jar"), "x").unwrap();
        let catalogo = cx.new(|_| CatalogStore::demo_seed());
        let view = cx.new(|_| {
            let mut view = SectionsView::new(Section::Mods, Palette::for_preset(&Default::default(), true));
            view.mods = Mods::new(catalogo.clone());
            view
        });
        view.update(cx, |view, cx| view.leer_mods(cx));
        catalogo.update(cx, |catalogo, _| {
            std::rc::Rc::make_mut(&mut catalogo.games[0]).editions = vec![DiscoveredGame {
                id: "local-cubos".into(), title: "Cubos".into(), source: GameSource::LocalCustom,
                install_dir: dir.path().to_owned(), exe_path: None, steam_app_id: None, cover_path: None, cover_url: None,
            }];
        });
        view.update(cx, |view, cx| {
            view.biblioteca_cambio(cx);
            assert!(view.mods.ocupado && !view.mods.leido);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            assert!(!view.mods.leido && !view.mods.ocupado);
            let _ = view.render_own_mods(cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            view.biblioteca_cambio(cx);
            assert!(view.mods.leido && !view.mods.ocupado);
            assert_eq!(view.mods.juegos[0].dir, dir.path());
        });
        catalogo.update(cx, |catalogo, _| catalogo.games.clear());
        view.update(cx, |view, cx| {
            view.biblioteca_cambio(cx);
            assert!(!view.mods.leido);
        });
    }

    #[gpui_kit::test]
    fn a_mod_is_turned_off_and_on_from_its_switch(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("mods")).unwrap();
        std::fs::write(dir.path().join("mods/mapa.jar"), "x").unwrap();
        let sin = tempfile::tempdir().unwrap();
        let juego = |titulo: &str, dir: &Path| (titulo.to_owned(), dir.to_owned());
        // Dos ediciones en la misma carpeta son un solo juego; los que no tienen mods no salen.
        let juegos = con_mods(vec![
            juego("Cubos", dir.path()),
            juego("Cubos", dir.path()),
            juego("Otro", sin.path()),
            juego("Perdido", Path::new("")),
        ]);
        assert_eq!(juegos.len(), 1);
        let view = cx.new(|_| {
            let mut view = SectionsView::new(Section::Mods, Palette::for_preset(&Default::default(), true));
            view.mods.juegos = juegos;
            view.mods.leido = true;
            view
        });
        for activo in [false, true] {
            view.update(cx, |view, cx| {
                let item = view.mods.juegos[0].mods[0].clone();
                view.cambiar_mod(dir.path(), item, cx);
            });
            cx.run_until_parked();
            view.read_with(cx, |view, _| {
                assert_eq!((view.mods.juegos[0].mods[0].active, view.mods.ocupado, &view.mods.nota), (activo, false, &None));
            });
            assert_eq!(dir.path().join("mods/mapa.jar").exists(), activo);
        }
        // Si alguien lo quitó mientras tanto, se dice y deja de salir.
        std::fs::remove_file(dir.path().join("mods/mapa.jar")).unwrap();
        view.update(cx, |view, cx| {
            let item = view.mods.juegos[0].mods[0].clone();
            view.cambiar_mod(dir.path(), item, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert!(view.mods.nota.is_some() && view.mods.juegos.is_empty()));
    }
}
