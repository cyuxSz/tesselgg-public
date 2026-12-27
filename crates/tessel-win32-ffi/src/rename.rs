use std::{io, path::Path};

/// Mueve un archivo o carpeta solo si el destino está libre.
#[cfg(windows)]
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use windows::{Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS}, core::HSTRING};
    use std::os::windows::ffi::OsStrExt;

    if [from, to].iter().any(|path| path.as_os_str().encode_wide().any(|c| c == 0)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // SAFETY: las dos rutas viven durante la llamada. Sin permiso para reemplazar.
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }?;
    Ok(())
}

#[cfg(any(target_os = "linux", target_vendor = "apple"))]
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::{CString, c_char}, os::unix::ffi::OsStrExt};

    unsafe extern "C" {
        #[cfg(target_vendor = "apple")]
        fn renamex_np(old: *const c_char, new: *const c_char, flags: u32) -> i32;
        #[cfg(target_os = "linux")]
        fn renameat2(old_dir: i32, old: *const c_char, new_dir: i32, new: *const c_char, flags: u32) -> i32;
    }
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: las rutas terminan en cero y viven durante la llamada.
    #[cfg(target_os = "linux")]
    let result = unsafe {
        const AT_FDCWD: i32 = -100;
        const RENAME_NOREPLACE: u32 = 1;
        renameat2(AT_FDCWD, from.as_ptr(), AT_FDCWD, to.as_ptr(), RENAME_NOREPLACE)
    };
    #[cfg(target_vendor = "apple")]
    let result = unsafe {
        const RENAME_EXCL: u32 = 4;
        renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL)
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(any(windows, target_os = "linux", target_vendor = "apple")))]
pub fn rename_new(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[test]
fn an_existing_destination_keeps_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("uno"), dir.path().join("dos"));
    std::fs::write(&from, "uno").unwrap();
    std::fs::write(&to, "dos").unwrap();
    assert!(rename_new(&from, &to).is_err());
    assert_eq!(std::fs::read_to_string(from).unwrap(), "uno");
    assert_eq!(std::fs::read_to_string(to).unwrap(), "dos");
}
