//! Chakra Petch, la tipografía de la app. Va dentro del ejecutable; licencia en `assets/fonts/ChakraPetch-OFL.txt`.

use std::borrow::Cow;
use std::sync::OnceLock;

const FAMILY: &str = "Chakra Petch";
static ACTIVE: OnceLock<&str> = OnceLock::new();

/// Solo los grosores que usa la interfaz.
pub const FILES: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/ChakraPetch-Regular.ttf"),
    include_bytes!("../assets/fonts/ChakraPetch-SemiBold.ttf"),
    include_bytes!("../assets/fonts/ChakraPetch-Bold.ttf"),
];

/// Se llama una vez al arrancar, antes de abrir ventanas.
pub fn register(cx: &gpui_kit::App) {
    match cx.text_system().add_fonts(FILES.map(Cow::Borrowed).to_vec()) {
        Ok(()) => _ = ACTIVE.set(FAMILY),
        Err(err) => eprintln!("No se pudo cargar {FAMILY}: {err}"),
    }
}

/// Tipografía de la interfaz; Segoe UI si la propia no se pudo cargar.
pub fn family() -> &'static str {
    ACTIVE.get().copied().unwrap_or("Segoe UI")
}
