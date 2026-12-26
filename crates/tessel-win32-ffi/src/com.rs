//! El arranque de COM que comparten la captura, el sonido y el video.

use std::sync::OnceLock;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize};

/// COM en este hilo, mientras viva.
pub(crate) struct Com(());

impl Com {
    pub fn start() -> windows::core::Result<Self> {
        static KEPT: OnceLock<()> = OnceLock::new();
        // SAFETY: si se logra, se cierra en `drop`, en el mismo hilo.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        // Al cerrarse el último, Windows descarga lo que sus propios hilos todavía pueden estar usando para la
        // captura. Con esto hay siempre uno más, hasta que el programa termina.
        KEPT.get_or_init(|| {
            // SAFETY: no recibe nada; a propósito no se devuelve.
            let _ = unsafe { CoIncrementMTAUsage() };
        });
        Ok(Self(()))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: cierra lo que abrió `start`.
        unsafe { CoUninitialize() };
    }
}
