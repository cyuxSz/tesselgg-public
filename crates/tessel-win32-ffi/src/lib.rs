//! Frontera FFI nativa de Windows (`tessel-win32-ffi`) — v0.9.1.
pub mod audio_mixer;
pub mod background_window;
pub mod cpu_sets;
pub mod dpi_geometry;
pub mod exe_icon;
pub mod game_window;
pub mod hotkeys;
pub mod job_guard;
#[cfg(windows)]
pub mod open_dir;
pub mod process_list;
pub mod registry;
pub mod resources;
pub mod selected_file;
pub mod tray;
pub mod window_ops;
pub mod xinput;
