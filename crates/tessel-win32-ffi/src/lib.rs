//! Frontera FFI nativa de Windows (`tessel-win32-ffi`) — v0.9.1.
pub mod audio_mixer;
pub mod background_window;
pub mod capture;
#[cfg(windows)]
mod com;
pub mod cpu_sets;
pub mod dpi_geometry;
pub mod exe_icon;
pub mod game_sound;
pub mod game_window;
pub mod hotkeys;
pub mod job_guard;
pub mod keyboards;
#[cfg(windows)]
pub mod open_dir;
pub mod process_list;
pub mod registry;
mod rename;
pub use rename::rename_new;
pub mod resources;
pub mod selected_file;
pub mod single_window;
pub mod tray;
pub mod video;
pub mod viewer;
pub mod virtual_pad;
pub mod window_ops;
pub mod xinput;

/// Quién está delante es uno solo para todo el escritorio: las pruebas que lo cambian o lo miran van por turnos.
#[cfg(all(test, windows))]
pub(crate) fn foreground_turn() -> Option<std::sync::MutexGuard<'static, ()>> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    std::env::var_os("TURNOS").map(|_| TURN.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}
