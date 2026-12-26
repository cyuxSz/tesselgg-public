use anyhow::{bail, Result};
use std::fs::File;
#[cfg(windows)]
pub fn harden_process_dll_search_order() -> bool {
    use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok() }
}
#[cfg(not(windows))]
pub fn harden_process_dll_search_order() -> bool { true }
#[cfg(windows)]
pub fn open_client_pipe_safe(pipe_path: &str) -> Result<File> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT};
    if !pipe_path.starts_with(r"\\.\pipe\") { bail!("Named Pipe inválido"); }
    Ok(OpenOptions::new().read(true).write(true).custom_flags(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0).open(pipe_path)?)
}
#[cfg(not(windows))]
pub fn open_client_pipe_safe(_pipe_path: &str) -> Result<File> { bail!("Solo Windows") }
