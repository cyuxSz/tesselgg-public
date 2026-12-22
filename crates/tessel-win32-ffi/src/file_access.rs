//! Quién puede cambiar un archivo o una carpeta, según su propietario y sus permisos.
use std::path::Path;

/// Indica si solo la cuenta actual, los administradores y el sistema pueden cambiar `path`.
/// Ante cualquier duda (permisos ilegibles o de un tipo desconocido) responde que no.
#[cfg(windows)]
pub fn only_we_can_write(path: &Path) -> bool {
    use windows::Win32::Storage::FileSystem::{
        DELETE, FILE_APPEND_DATA, FILE_DELETE_CHILD, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA,
        FILE_WRITE_EA, WRITE_DAC, WRITE_OWNER,
    };
    let rights = DELETE.0
        | FILE_APPEND_DATA.0
        | FILE_DELETE_CHILD.0
        | FILE_WRITE_ATTRIBUTES.0
        | FILE_WRITE_DATA.0
        | FILE_WRITE_EA.0
        | WRITE_DAC.0
        | WRITE_OWNER.0;
    imp::check(path, rights, true).unwrap_or(false)
}

/// Indica si ninguna otra cuenta puede borrar o renombrar lo que contiene la carpeta `dir`.
#[cfg(windows)]
pub fn only_we_can_replace_children(dir: &Path) -> bool {
    use windows::Win32::Storage::FileSystem::{FILE_DELETE_CHILD, WRITE_DAC, WRITE_OWNER};
    imp::check(dir, FILE_DELETE_CHILD.0 | WRITE_DAC.0 | WRITE_OWNER.0, false).unwrap_or(false)
}

#[cfg(not(windows))]
pub fn only_we_can_write(_path: &Path) -> bool {
    false
}

#[cfg(not(windows))]
pub fn only_we_can_replace_children(_dir: &Path) -> bool {
    false
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, GENERIC_WRITE, HANDLE};
    use windows::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetFileSecurityW,
        GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation,
        IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, TOKEN_QUERY,
        TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{BOOL, PCWSTR};

    const ACCESS_ALLOWED: u8 = 0;
    const ACCESS_DENIED: u8 = 1;
    const INHERIT_ONLY: u8 = 8;

    // Los búferes son de `u64` para que las estructuras de Windows queden alineadas.
    fn token_user() -> Option<Vec<u64>> {
        let mut token = HANDLE::default();
        // SAFETY: `token` recibe un identificador válido que se cierra más abajo.
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
        let mut size = 0u32;
        // SAFETY: la primera llamada solo pide el tamaño; la segunda recibe un búfer de ese tamaño.
        let result = unsafe {
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut size);
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            GetTokenInformation(token, TokenUser, Some(buffer.as_mut_ptr().cast()), size, &mut size)
                .ok()
                .filter(|()| !buffer.is_empty())
                .map(|()| buffer)
        };
        // SAFETY: el identificador se abrió en esta función y no se vuelve a usar.
        let _ = unsafe { CloseHandle(token) };
        result
    }

    pub(super) fn check(path: &Path, rights: u32, check_owner: bool) -> Option<bool> {
        let user = token_user()?;
        // SAFETY: `token_user` devuelve un TOKEN_USER completo y alineado que vive en `user`.
        let user_sid = unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        // SAFETY: solo se llama con SID de búferes que siguen vivos.
        let ours = |sid: PSID| unsafe {
            EqualSid(sid, user_sid).is_ok()
                || IsWellKnownSid(sid, WinLocalSystemSid).as_bool()
                || IsWellKnownSid(sid, WinBuiltinAdministratorsSid).as_bool()
        };

        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let name = PCWSTR(wide.as_ptr());
        let info = (OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION).0;
        let mut size = 0u32;
        // SAFETY: `name` termina en NUL; la primera llamada solo pide el tamaño.
        let _ = unsafe { GetFileSecurityW(name, info, None, 0, &mut size) };
        if size == 0 {
            return None;
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
        let descriptor = PSECURITY_DESCRIPTOR(buffer.as_mut_ptr().cast());
        // SAFETY: `buffer` tiene al menos `size` bytes.
        unsafe { GetFileSecurityW(name, info, Some(descriptor), size, &mut size) }.ok().ok()?;

        let (mut owner, mut defaulted) = (PSID::default(), BOOL::default());
        // SAFETY: `descriptor` es válido y los punteros obtenidos apuntan dentro de `buffer`.
        unsafe { GetSecurityDescriptorOwner(descriptor, &mut owner, &mut defaulted) }.ok()?;
        if check_owner && (owner.is_invalid() || !ours(owner)) {
            return Some(false);
        }

        let (mut present, mut acl) = (BOOL::default(), std::ptr::null_mut::<ACL>());
        // SAFETY: igual que arriba.
        unsafe { GetSecurityDescriptorDacl(descriptor, &mut present, &mut acl, &mut defaulted) }
            .ok()?;
        // Sin lista de permisos, Windows deja entrar a cualquiera.
        if !present.as_bool() || acl.is_null() {
            return Some(false);
        }
        let forbidden = rights | GENERIC_ALL.0 | GENERIC_WRITE.0;
        // SAFETY: `acl` apunta a una lista válida dentro de `buffer`.
        for index in 0..u32::from(unsafe { (*acl).AceCount }) {
            let mut ace: *mut c_void = std::ptr::null_mut();
            // SAFETY: `index` es menor que AceCount.
            unsafe { GetAce(acl, index, &mut ace) }.ok()?;
            // SAFETY: toda entrada empieza por ACE_HEADER, y las de tipo «permitir» son ACCESS_ALLOWED_ACE.
            let allowed = unsafe {
                let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                if u32::from((*ace).Header.AceFlags) & u32::from(INHERIT_ONLY) != 0
                    || (*ace).Header.AceType == ACCESS_DENIED
                {
                    continue;
                }
                if (*ace).Header.AceType != ACCESS_ALLOWED {
                    return Some(false);
                }
                (*ace).Mask & forbidden == 0
                    || ours(PSID(std::ptr::addr_of_mut!((*ace).SidStart).cast()))
            };
            if !allowed {
                return Some(false);
            }
        }
        Some(true)
    }
}
