//! Qué procesos hay abiertos. Solo mira: nunca abre un proceso con permiso para cambiarlo.

use std::{collections::HashMap, path::PathBuf, time::SystemTime};

/// Momento en unidades de Windows: centenas de nanosegundos desde 1601.
pub type FileTime = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent: u32,
    /// Nombre del programa, sin carpeta.
    pub name: String,
    /// Cuándo se abrió. `None` si Windows no deja verlo.
    pub started: Option<FileTime>,
    /// Ruta del programa. `None` si Windows no deja verla.
    pub path: Option<PathBuf>,
}

pub fn now() -> FileTime {
    const UNIX_EPOCH: u64 = 116_444_736_000_000_000;
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    UNIX_EPOCH + (since.as_nanos() / 100) as u64
}

/// Devuelve a Windows la memoria física que este programa no está usando. Lo que haga falta después
/// vuelve solo.
#[cfg(windows)]
pub fn release_memory() -> bool {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    // SAFETY: el identificador del propio proceso no se cierra; con esos dos valores solo se recorta.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) }.is_ok()
}

#[cfg(not(windows))]
pub fn release_memory() -> bool {
    false
}

/// Lista de procesos que recuerda los ya vistos: al renovarla, de esos solo se comprueba que sigan
/// siendo los mismos.
#[derive(Debug, Default)]
pub struct ProcessTable {
    known: HashMap<u32, ProcessInfo>,
}

impl ProcessTable {
    /// Los procesos abiertos ahora, por identificador. `None` si este sistema no los da.
    pub fn refresh(&mut self) -> Option<&HashMap<u32, ProcessInfo>> {
        let mut before = std::mem::take(&mut self.known);
        for (pid, parent, name) in snapshot()? {
            let info = match before.remove(&pid) {
                // Otro igual pudo heredar el número: solo la hora en que se abrió lo distingue.
                Some(info)
                    if info.parent == parent && info.name == name && info.started == started(pid) =>
                {
                    info
                }
                _ => {
                    let (started, path) = details(pid);
                    ProcessInfo { pid, parent, name, started, path }
                }
            };
            self.known.insert(pid, info);
        }
        Some(&self.known)
    }
}

/// Si ese proceso está abierto. `None` si no se puede saber.
#[cfg(windows)]
pub fn is_running(pid: u32) -> Option<bool> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return Some(false);
    }
    // SAFETY: el identificador que devuelve se cierra aquí mismo, después de leerlo.
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(process) => {
            let ended = times(process).map(|(_, ended)| ended != 0);
            unsafe {
                let _ = CloseHandle(process);
            }
            ended.map(|ended| !ended)
        }
        Err(error) if error.code() == ERROR_INVALID_PARAMETER.to_hresult() => Some(false),
        Err(_) => None,
    }
}

#[cfg(not(windows))]
pub fn is_running(_pid: u32) -> Option<bool> {
    None
}

/// El programa de ese proceso. `None` si no se puede saber.
#[cfg(windows)]
pub fn path(pid: u32) -> Option<std::path::PathBuf> {
    details(pid).1
}

/// Si ese proceso es otra copia de este programa, aunque esté en otra carpeta o tenga otro nombre. Dice quién dice ser
/// el archivo, no quién lo hizo: sirve para no confundirse, no para confiarle nada.
#[cfg(windows)]
pub fn is_same_program(pid: u32) -> bool {
    let (Some(own), Some(other)) = (path(std::process::id()), path(pid)) else { return false };
    own == other || product_name(&own).is_some_and(|own| product_name(&other) == Some(own))
}

/// El nombre del producto que lleva escrito un programa.
#[cfg(windows)]
fn product_name(file: &std::path::Path) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows::core::HSTRING;
    let file = HSTRING::from(file);
    // SAFETY: `info` mide lo que Windows pidió. Lo que da `VerQueryValueW` apunta dentro de `info`, que vive hasta el
    // final, y nunca se lee más de lo que dice medir.
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        // De dos en dos bytes: dentro van textos de 16 bits.
        let mut info = vec![0_u16; size.div_ceil(2) as usize];
        GetFileVersionInfoW(&file, None, size, info.as_mut_ptr().cast()).ok()?;
        let read = |block: &str| {
            let (mut start, mut len) = (std::ptr::null_mut(), 0);
            let found = VerQueryValueW(info.as_ptr().cast(), &HSTRING::from(block), &mut start, &mut len).as_bool();
            (found && !start.is_null() && len > 0).then_some((start.cast::<u16>().cast_const(), len as usize))
        };
        // El idioma se mide en bytes; el texto, en letras.
        let (language, bytes) = read(r"\VarFileInfo\Translation")?;
        if bytes < 4 {
            return None;
        }
        let (language, page) = (language.read_unaligned(), language.add(1).read_unaligned());
        let (name, letters) = read(&format!(r"\StringFileInfo\{language:04x}{page:04x}\ProductName"))?;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(name, letters));
        let name = name.trim_end_matches('\0');
        (!name.is_empty()).then(|| name.to_owned())
    }
}

/// Cuándo se abrió ese proceso. `None` si no se puede saber.
#[cfg(windows)]
pub fn started(pid: u32) -> Option<FileTime> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: el identificador que devuelve se cierra aquí mismo, después de leerlo.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let started = times(process).map(|(started, _)| started);
        let _ = CloseHandle(process);
        started
    }
}

#[cfg(not(windows))]
pub fn started(_pid: u32) -> Option<FileTime> {
    None
}

/// Cuándo se abrió y cuándo terminó, o 0 si sigue.
#[cfg(windows)]
fn times(process: windows::Win32::Foundation::HANDLE) -> Option<(FileTime, FileTime)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::GetProcessTimes;
    let [mut started, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: las cuatro salidas son locales.
    unsafe { GetProcessTimes(process, &mut started, &mut ended, &mut kernel, &mut user) }.ok()?;
    let join = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some((join(started), join(ended)))
}

#[cfg(windows)]
fn details(pid: u32) -> (Option<FileTime>, Option<PathBuf>) {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    // SAFETY: `path` mide `len` caracteres y el proceso se cierra al terminar de leerlo.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, None);
        };
        let started = times(process).map(|(started, _)| started);
        let mut path = vec![0u16; 32 * 1024];
        let mut len = path.len() as u32;
        let read =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        let path = read.is_ok().then(|| std::ffi::OsString::from_wide(&path[..len as usize]).into());
        (started, path)
    }
}

#[cfg(not(windows))]
fn details(_pid: u32) -> (Option<FileTime>, Option<PathBuf>) {
    (None, None)
}

/// El archivo del programa. `None` si terminó o el sistema no deja saberlo.
pub fn program_path(pid: u32) -> Option<PathBuf> {
    details(pid).1
}

/// Identificador, padre y nombre de cada proceso.
#[cfg(windows)]
fn snapshot() -> Option<Vec<(u32, u32, String)>> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    let mut found = Vec::new();
    // SAFETY: `entry` declara su tamaño y la foto se cierra al terminar.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            // Sin hilos ya terminó: solo queda porque alguien lo sigue mirando.
            if entry.cntThreads > 0 {
                let name = &entry.szExeFile;
                let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                let name = String::from_utf16_lossy(&name[..end]);
                found.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            }
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    (!found.is_empty()).then_some(found)
}

#[cfg(not(windows))]
fn snapshot() -> Option<Vec<(u32, u32, String)>> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn unused_memory_can_be_given_back() {
        let data = vec![7_u8; 1 << 20];
        assert!(release_memory());
        assert!(data.iter().all(|&byte| byte == 7));
    }

    /// Dos copias de este programa se reconocen por el nombre del producto; un programa cualquiera no.
    #[test]
    fn a_program_is_told_apart_by_its_product() {
        assert!(is_same_program(std::process::id()));
        assert!(!is_same_program(0));
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let product = |name: &str| product_name(&system.join(name));
        assert!(product("cmd.exe").is_some_and(|name| name.contains("Windows")), "{:?}", product("cmd.exe"));
        assert_eq!(product("cmd.exe"), product("where.exe"));
        assert_eq!(product("no-existe.exe"), None);
        let text = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(product_name(text.path()), None);
    }

    #[test]
    fn a_child_is_seen_with_its_parent_and_path_until_it_ends() {
        let me = std::process::id();
        let mut table = ProcessTable::default();
        let own = table.refresh().unwrap()[&me].clone();
        assert_eq!(own.path.unwrap().canonicalize().unwrap(), std::env::current_exe().unwrap().canonicalize().unwrap());
        assert!(own.started.unwrap() < now());

        // Espera a que se cierre su entrada.
        let mut child = Command::new("cmd").arg("/K").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let pid = child.id();
        let seen = table.refresh().unwrap()[&pid].clone();
        assert_eq!((seen.parent, seen.name.to_lowercase().as_str()), (me, "cmd.exe"));
        assert!(seen.started.unwrap() >= own.started.unwrap());
        assert_eq!(started(pid), seen.started);
        // Lo recordado de otro con el mismo número, padre y nombre no se aprovecha.
        table.known.insert(pid, ProcessInfo { started: Some(1), path: None, ..seen.clone() });
        assert_eq!(table.refresh().unwrap()[&pid], seen);
        assert_eq!(is_running(pid), Some(true));
        drop(child.stdin.take());
        child.wait().unwrap();
        // `child` sigue sujetándolo, pero ya terminó.
        assert_eq!(is_running(pid), Some(false));
        // La lista de Windows puede tardar un momento en quitarlo.
        let ended = std::time::Instant::now();
        while table.refresh().unwrap().contains_key(&pid) {
            assert!(ended.elapsed().as_secs() < 5, "sigue en la lista");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(is_running(0), Some(false));
    }
}
