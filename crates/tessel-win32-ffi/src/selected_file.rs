//! Read-only drive check for one explicitly selected file on a local Windows drive.

#[cfg(windows)]
pub fn local_drive(letter: u8) -> bool {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root_path: *const u16) -> u32;
    }
    if !letter.is_ascii_alphabetic() {
        return false;
    }
    let root = [u16::from(letter), b':' as u16, b'\\' as u16, 0];
    // SAFETY: `root` is a NUL-terminated 4-UTF16-unit DOS drive root (`X:\`).
    matches!(
        unsafe { GetDriveTypeW(root.as_ptr()) },
        DRIVE_REMOVABLE | DRIVE_FIXED
    )
}

#[cfg(not(windows))]
pub fn local_drive(_letter: u8) -> bool {
    false
}
