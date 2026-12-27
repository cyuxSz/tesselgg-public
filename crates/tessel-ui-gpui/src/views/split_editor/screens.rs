//! De dónde salen las pantallas del editor y las muestras de las capturas.

use tessel_core::split_screen::{Layout, LayoutEditor, Monitor, MonitorSource, Template};
#[cfg(any(windows, test))]
use tessel_win32_ffi::window_ops::MonitorInfo;

/// Las de este equipo o, solo en las vistas de captura, unas de muestra.
pub(super) enum Screens {
    System,
    Sample(Option<Vec<Monitor>>),
}

impl MonitorSource for Screens {
    fn monitors(&self) -> Option<Vec<Monitor>> {
        match self {
            Self::System => system(),
            Self::Sample(monitors) => monitors.clone(),
        }
    }
}

/// Las pantallas de este equipo. `None` si no se pueden ver.
pub(crate) fn connected_screens() -> Option<Vec<Monitor>> {
    system()
}

#[cfg(windows)]
fn system() -> Option<Vec<Monitor>> {
    known(tessel_win32_ffi::window_ops::enumerate_monitors())
}

/// Aquí todavía no se pueden leer: la que da esa misma función es inventada.
#[cfg(not(windows))]
fn system() -> Option<Vec<Monitor>> {
    None
}

/// El nombre de la pantalla que se inventa cuando Windows no da ninguna. Las de verdad empiezan
/// por `\\.\`.
#[cfg(any(windows, test))]
const INVENTED: &str = "DISPLAY1";

#[cfg(any(windows, test))]
fn known(found: Vec<MonitorInfo>) -> Option<Vec<Monitor>> {
    let real = found.into_iter().filter(|info| info.name != INVENTED).map(|info| Monitor {
        id: info.name,
        x: info.x,
        y: info.y,
        w: info.w,
        h: info.h,
        primary: info.is_primary,
    });
    let usable: Vec<_> = real.filter(Monitor::is_usable).collect();
    (!usable.is_empty()).then_some(usable)
}

/// Las mismas pantallas en los mismos sitios, en cualquier orden.
pub(super) fn unchanged(layout: &Layout, now: &[Monitor]) -> bool {
    layout.monitors().len() == now.len() && layout.monitors().all(|own| now.contains(own))
}

/// La edición en curso, pasada a las pantallas de ahora, y si lo que queda ya está guardado. El
/// historial era de las otras pantallas y se pierde.
pub(super) fn refit(editor: &LayoutEditor, stored: bool, now: &[Monitor]) -> Option<(LayoutEditor, bool)> {
    let (layout, moved) = editor.layout().adapted_to(now)?;
    Some((LayoutEditor::new(layout), stored && !moved && !editor.changed()))
}

/// Nombre de cada muestra en `--vista=dividida-…` y sus jugadores.
pub(crate) const SAMPLES: [(&str, u8); 7] = [
    ("1p2", 2),
    ("2p4", 4),
    ("3p8", 8),
    ("tomado", 4),
    ("borde", 4),
    ("adaptada", 4),
    ("sin-monitores", 4),
];

/// Las pantallas de una muestra y su acomodo.
pub(super) fn sample(name: &str, players: u8) -> (Screens, Option<Layout>) {
    let monitor = |id: &str, x, y, w, h| Monitor { id: id.to_owned(), x, y, w, h, primary: x == 0 };
    let main = monitor("muestra-1", 0, 0, 2560, 1440);
    let tall = monitor("muestra-2", -1080, -240, 1080, 1920);
    let monitors = match name {
        "sin-monitores" => return (Screens::Sample(None), None),
        "1p2" | "adaptada" => vec![monitor("muestra-1", 0, 0, 1920, 1080)],
        "3p8" => vec![main, tall, monitor("muestra-3", 2560, 200, 1920, 1080)],
        _ => vec![main, tall],
    };
    let layout = Layout::equal(&monitors, players).map(|mut layout| {
        layout.apply(Template::PerMonitor, 0);
        layout
    });
    (Screens::Sample(Some(monitors)), layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, x: i32, w: i32, h: i32) -> MonitorInfo {
        MonitorInfo { index: 0, name: name.to_owned(), x, y: 0, w, h, is_primary: x == 0 }
    }

    #[::core::prelude::v1::test]
    fn only_real_screens_are_believed() {
        let found = known(vec![info(r"\\.\DISPLAY1", 0, 2560, 1440), info(r"\\.\DISPLAY2", -1080, 1080, 1920)]);
        let found = found.unwrap();
        assert_eq!((found[1].x, found[1].w, found[1].h, found[1].primary), (-1080, 1080, 1920, false));
        assert!(found[0].primary);
        // Vacía, inventada o con medidas imposibles: no se ve ninguna.
        assert_eq!(known(Vec::new()), None);
        assert_eq!(known(vec![info("DISPLAY1", 0, 1920, 1080)]), None);
        assert_eq!(known(vec![info(r"\\.\DISPLAY1", 0, 0, 1080), info(r"\\.\DISPLAY2", 0, 800, -600)]), None);
        // Una mala no estropea a la buena.
        let mixed = known(vec![info(r"\\.\DISPLAY1", 0, 0, 0), info(r"\\.\DISPLAY2", 0, 800, 600)]);
        assert_eq!(mixed.map(|list| list.len()), Some(1));
    }

    #[cfg(not(windows))]
    #[::core::prelude::v1::test]
    fn other_systems_say_they_cannot_see_the_screens() {
        assert_eq!(Screens::System.monitors(), None);
    }

    #[::core::prelude::v1::test]
    fn screens_that_change_while_editing_keep_the_work_unsaved() {
        let (screens, layout) = sample("2p4", 4);
        let both = screens.monitors().unwrap();
        let layout = layout.unwrap();
        let mut turned = both.clone();
        turned.reverse();
        assert!(unchanged(&layout, &both) && unchanged(&layout, &turned));
        assert!(!unchanged(&layout, &both[..1]));
        let mut moved = both.clone();
        moved[1].x = 2560;
        assert!(!unchanged(&layout, &moved));

        let mut editor = LayoutEditor::new(layout);
        // Solo cambió de sitio: lo guardado sigue valiendo.
        assert!(refit(&editor, true, &moved).unwrap().1);
        assert!(!refit(&editor, false, &moved).unwrap().1);
        // Se desconectó una: nadie se queda sin zona y hay que guardarlo.
        let (left, stored) = refit(&editor, true, &both[..1]).unwrap();
        assert_eq!((left.layout().players(), left.layout().monitors().len(), stored), (4, 1, false));
        // Un cambio sin guardar sigue sin guardar.
        assert!(editor.swap(0, 1));
        let (kept, stored) = refit(&editor, true, &moved).unwrap();
        assert!(!stored && kept.layout().zones() == editor.layout().zones());
        assert!(refit(&editor, true, &[]).is_none());
    }

    #[::core::prelude::v1::test]
    fn every_sample_has_its_players() {
        for (name, players) in SAMPLES {
            let (screens, layout) = sample(name, players);
            assert_eq!(screens.monitors().is_none(), name == "sin-monitores");
            assert_eq!(layout.map(|layout| layout.players()), screens.monitors().map(|_| players));
        }
        let (screens, _) = sample("2p4", 4);
        let monitors = screens.monitors().unwrap();
        assert_eq!((monitors[0].w, monitors[0].h, monitors[0].primary), (2560, 1440, true));
        assert!(monitors[1].x < 0 && (monitors[1].w, monitors[1].h) == (1080, 1920));
    }
}
