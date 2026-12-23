//! Read-only drive check for one explicitly selected file on a local Windows drive.

/// What Windows says about a drive letter; 0 when it is not a letter or cannot be determined.
#[cfg(windows)]
fn drive_type(letter: u8) -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root_path: *const u16) -> u32;
    }
    if !letter.is_ascii_alphabetic() {
        return 0;
    }
    let root = [u16::from(letter), b':' as u16, b'\\' as u16, 0];
    // SAFETY: `root` is a NUL-terminated 4-UTF16-unit DOS drive root (`X:\`).
    unsafe { GetDriveTypeW(root.as_ptr()) }
}

#[cfg(windows)]
pub fn local_drive(letter: u8) -> bool {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    matches!(drive_type(letter), DRIVE_REMOVABLE | DRIVE_FIXED)
}

/// Whether the letter is a mapped network drive, or Windows cannot tell. It does not contact the server.
#[cfg(windows)]
pub fn remote_drive(letter: u8) -> bool {
    const DRIVE_UNKNOWN: u32 = 0;
    const DRIVE_REMOTE: u32 = 4;
    matches!(drive_type(letter), DRIVE_UNKNOWN | DRIVE_REMOTE)
}

#[cfg(not(windows))]
pub fn remote_drive(_letter: u8) -> bool {
    false
}

#[cfg(not(windows))]
pub fn local_drive(_letter: u8) -> bool {
    false
}
