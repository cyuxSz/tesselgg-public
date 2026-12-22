//! Frontera FFI nativa de Windows (`tessel-win32-ffi`) — v0.9.1.
pub mod audio_mixer;
pub mod cpu_sets;
pub mod dpi_geometry;
pub mod exe_icon;
pub mod hotkeys;
pub mod job_guard;
#[cfg(windows)]
pub mod open_dir;
pub mod registry;
pub mod selected_file;
pub mod window_ops;
pub mod xinput;
