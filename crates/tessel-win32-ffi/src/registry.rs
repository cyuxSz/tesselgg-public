//! Lectura de textos del registro de Windows. En otros sistemas no hay nada que leer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
    ClassesRoot,
}

/// Longitud máxima de un nombre de clave, según Windows.
#[cfg(windows)]
const MAX_KEY_NAME: usize = 255;
/// Suficiente para cualquier ruta; un valor más largo se ignora.
#[cfg(windows)]
const MAX_VALUE_CHARS: usize = 8 * 1024;
#[cfg(windows)]
const MAX_SUBKEYS: u32 = 4096;

#[cfg(windows)]
fn root(hive: Hive) -> windows::Win32::System::Registry::HKEY {
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    match hive {
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::ClassesRoot => HKEY_CLASSES_ROOT,
    }
}

/// Texto de un valor, sin espacios alrededor. `None` si no existe, está vacío o no es texto.
/// Un `value` vacío lee el valor predeterminado de la clave.
#[cfg(windows)]
pub fn read_string(hive: Hive, subkey: &str, value: &str) -> Option<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;

    let mut buffer = vec![0u16; MAX_VALUE_CHARS];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` mide `bytes` y las cadenas viven durante toda la llamada.
    let status = unsafe {
        RegGetValueW(
            root(hive),
            &HSTRING::from(subkey),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let read = &buffer[..(bytes as usize / 2).min(buffer.len())];
    let end = read.iter().position(|&c| c == 0).unwrap_or(read.len());
    let text = String::from_utf16_lossy(&read[..end]).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(not(windows))]
pub fn read_string(_hive: Hive, _subkey: &str, _value: &str) -> Option<String> {
    None
}

/// Número de 32 bits de un valor. `None` si no existe o es de otro tipo.
#[cfg(windows)]
pub fn read_u32(hive: Hive, subkey: &str, value: &str) -> Option<u32> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::HSTRING;

    let mut number = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: `number` mide `bytes` y las cadenas viven durante toda la llamada.
    let status = unsafe {
        RegGetValueW(
            root(hive),
            &HSTRING::from(subkey),
            &HSTRING::from(value),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut number).cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS).then_some(number)
}

#[cfg(not(windows))]
pub fn read_u32(_hive: Hive, _subkey: &str, _value: &str) -> Option<u32> {
    None
}

/// Nombres de las claves que hay dentro de otra.
#[cfg(windows)]
pub fn subkeys(hive: Hive, subkey: &str) -> Vec<String> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW};
    use windows::core::{HSTRING, PWSTR};

    struct Key(HKEY);
    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: la abrió `RegOpenKeyExW` y solo se cierra aquí.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }

    let mut key = HKEY::default();
    // SAFETY: `key` recibe la clave abierta solo si la llamada tiene éxito.
    let status =
        unsafe { RegOpenKeyExW(root(hive), &HSTRING::from(subkey), None, KEY_READ, &mut key) };
    if status != ERROR_SUCCESS {
        return Vec::new();
    }
    let key = Key(key);
    let mut names = Vec::new();
    for index in 0..MAX_SUBKEYS {
        let mut name = [0u16; MAX_KEY_NAME + 1];
        let mut len = name.len() as u32;
        // SAFETY: `name` mide `len` caracteres y `key` sigue abierta.
        let status = unsafe {
            RegEnumKeyExW(key.0, index, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None)
        };
        if status != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&name[..(len as usize).min(name.len())]));
    }
    names
}

#[cfg(not(windows))]
pub fn subkeys(_hive: Hive, _subkey: &str) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_registry_keys_are_not_an_error() {
        let missing = r"Software\TesselGG-clave-que-no-existe";
        for hive in [Hive::CurrentUser, Hive::LocalMachine, Hive::ClassesRoot] {
            assert_eq!(read_string(hive, missing, "Valor"), None);
            assert!(subkeys(hive, missing).is_empty());
        }
    }

    #[cfg(windows)]
    #[test]
    fn reads_registry_texts_and_key_names() {
        let version = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let root = read_string(Hive::LocalMachine, version, "SystemRoot").unwrap();
        assert!(std::path::Path::new(&root).is_dir(), "{root}");
        // Un número no es un texto.
        assert_eq!(read_string(Hive::LocalMachine, version, "InstallDate"), None);
        assert!(read_u32(Hive::LocalMachine, version, "InstallDate").is_some());
        assert_eq!(read_u32(Hive::LocalMachine, version, "SystemRoot"), None);
        let names = subkeys(Hive::LocalMachine, r"SOFTWARE\Microsoft");
        assert!(names.iter().any(|name| name.eq_ignore_ascii_case("Windows NT")));
    }
}
