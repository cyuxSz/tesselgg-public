#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    tessel_ui_gpui::perf::init_process_start();
    // Vistas de captura: biblioteca, coleccion-steam, handlers, mods, amigos, doctor,
    // mandos, modos-sorpresa, modos-votacion, dock-vacio, dock-lleno, audio, ajustes, sofa.
    // También tablero-<mesa|bandeja|lateral|libro>-<pequeno|completo>-<1|4|8>.
    // Con `--demo` aparecen los juegos de muestra y las secciones sin datos reales.
    tessel_ui_gpui::run_app();
}
