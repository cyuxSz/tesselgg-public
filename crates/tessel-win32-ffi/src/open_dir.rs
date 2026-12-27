//! Operaciones dentro de una carpeta ya abierta, a partir de su descriptor y nunca de su ruta:
//! cambiar por un enlace la carpeta, o cualquiera de más arriba, no las lleva a otro sitio.
//! Solo admite nombres sueltos y nunca sigue un enlace.

use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io,
    mem::offset_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle},
    },
};

use windows::{
    Wdk::{
        Foundation::OBJECT_ATTRIBUTES,
        Storage::FileSystem::{
            FILE_CREATE, FILE_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT,
            FILE_SYNCHRONOUS_IO_NONALERT, NTCREATEFILE_CREATE_DISPOSITION,
            NTCREATEFILE_CREATE_OPTIONS, NtCreateFile,
        },
    },
    Win32::{
        Foundation::{
            ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, OBJ_CASE_INSENSITIVE,
            RtlNtStatusToDosError, UNICODE_STRING,
        },
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ACCESS_RIGHTS, FILE_ATTRIBUTE_NORMAL, FILE_DISPOSITION_INFO,
            FILE_FULL_DIR_INFO, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_DELETE,
            FILE_READ_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo, FileFullDirectoryInfo,
            FileFullDirectoryRestartInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
            SetFileInformationByHandle,
        },
        System::IO::IO_STATUS_BLOCK,
    },
    core::PWSTR,
};

/// El disco y el número que tiene ahí lo que está abierto. Cambiar de nombre o de carpeta en el mismo disco
/// lo conserva; borrarlo y crearlo otra vez, no.
pub fn identity(file: &File) -> io::Result<(u32, u64)> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: el descriptor sigue abierto e `info` es escribible durante la llamada.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    Ok((info.dwVolumeSerialNumber, u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow)))
}

/// Nombres de la carpeta, sin `.` ni `..`. `dir` debe estar abierta para lectura. Deja de leer poco
/// después de pasar de `enough`.
pub fn names(dir: &File, enough: usize) -> io::Result<Vec<OsString>> {
    // Windows exige que la lista empiece alineada a 8 bytes.
    #[repr(align(8))]
    struct Buffer([u8; 16 * 1024]);
    let mut buffer = Buffer([0; 16 * 1024]);
    let mut names = Vec::new();
    let mut class = FileFullDirectoryRestartInfo;
    loop {
        // SAFETY: el descriptor sigue abierto y `buffer` está alineado y mide lo que se declara.
        let read = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(dir.as_raw_handle()),
                class,
                buffer.0.as_mut_ptr().cast(),
                buffer.0.len() as u32,
            )
        };
        if let Err(error) = read {
            // La raíz de una unidad vacía no tiene ni `.` ni `..`: responde que no encontró nada.
            let empty = class == FileFullDirectoryRestartInfo
                && error.code() == ERROR_FILE_NOT_FOUND.to_hresult();
            if empty || error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                return Ok(names);
            }
            return Err(error.into());
        }
        class = FileFullDirectoryInfo;
        read_entries(&buffer.0, &mut names)?;
        if names.len() > enough {
            return Ok(names);
        }
    }
}

/// Recorre las fichas `FILE_FULL_DIR_INFO` seguidas que deja Windows.
fn read_entries(mut entries: &[u8], names: &mut Vec<OsString>) -> io::Result<()> {
    let broken = || io::Error::from(io::ErrorKind::InvalidData);
    let number = |entry: &[u8], at: usize| {
        let bytes = entry.get(at..at + 4).ok_or_else(broken)?;
        Ok::<_, io::Error>(u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize)
    };
    loop {
        let start = offset_of!(FILE_FULL_DIR_INFO, FileName);
        let length = number(entries, offset_of!(FILE_FULL_DIR_INFO, FileNameLength))?;
        let name: Vec<u16> = entries
            .get(start..start + length)
            .ok_or_else(broken)?
            .as_chunks()
            .0
            .iter()
            .map(|pair| u16::from_ne_bytes(*pair))
            .collect();
        let name = OsString::from_wide(&name);
        if name != "." && name != ".." {
            names.push(name);
        }
        let next = number(entries, offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset))?;
        if next == 0 {
            return Ok(());
        }
        entries = entries.get(next..).ok_or_else(broken)?;
    }
}

/// Abre `name` para leerlo. Un enlace o una carpeta se abren tal cual: quien llama los descarta.
pub fn open(dir: &File, name: &OsStr) -> io::Result<File> {
    open_at(
        dir,
        name,
        FILE_GENERIC_READ,
        FILE_OPEN,
        FILE_OPEN_REPARSE_POINT,
    )
}

/// Abre o crea una carpeta. Quien llama descarta los puntos de reanálisis.
pub fn open_or_create_dir(dir: &File, name: &OsStr) -> io::Result<File> {
    open_at(dir, name, FILE_GENERIC_READ, FILE_OPEN_IF, FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT)
}

/// No trunca hasta que quien llama haya comprobado el archivo abierto.
pub fn open_for_write(dir: &File, name: &OsStr) -> io::Result<File> {
    let access = FILE_GENERIC_WRITE | FILE_READ_ATTRIBUTES;
    // Un archivo existente puede admitir escritura sin permitir borrado.
    open_at(dir, name, access | DELETE, FILE_OPEN_IF, FILE_OPEN_REPARSE_POINT)
        .or_else(|_| open_at(dir, name, access, FILE_OPEN, FILE_OPEN_REPARSE_POINT))
}

/// Crea `name` para escribirlo y poder descartarlo. Falla con `AlreadyExists` si ya hay algo con ese
/// nombre.
pub fn create(dir: &File, name: &OsStr) -> io::Result<File> {
    // Sin exigir que sea un archivo: si no, una carpeta con ese nombre daría «acceso denegado».
    open_at(
        dir,
        name,
        FILE_GENERIC_WRITE | DELETE,
        FILE_CREATE,
        FILE_OPEN_REPARSE_POINT,
    )
}

/// Borra al cerrarse un archivo hecho con [`create`]. Es ese archivo y no su nombre: si otro programa
/// puso el suyo en su lugar, ni lo toca.
pub fn discard(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: el descriptor sigue abierto e `info` es la estructura que pide esta clase.
    unsafe {
        SetFileInformationByHandle(
            HANDLE(file.as_raw_handle()),
            FileDispositionInfo,
            (&raw const info).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )?;
    }
    Ok(())
}

fn open_at(
    dir: &File,
    name: &OsStr,
    access: FILE_ACCESS_RIGHTS,
    disposition: NTCREATEFILE_CREATE_DISPOSITION,
    options: NTCREATEFILE_CREATE_OPTIONS,
) -> io::Result<File> {
    let mut wide: Vec<u16> = name.encode_wide().collect();
    // Ni rutas ni flujos alternativos (`archivo:flujo`): solo algo que esté justo en esta carpeta.
    let separator = |c: &u16| [0, u16::from(b'/'), u16::from(b'\\'), u16::from(b':')].contains(c);
    let bytes = u16::try_from(wide.len() * 2).ok();
    let (Some(bytes), false) = (
        bytes,
        wide.is_empty() || name == "." || name == ".." || wide.iter().any(separator),
    ) else {
        return Err(io::ErrorKind::InvalidInput.into());
    };
    let object_name = UNICODE_STRING {
        Length: bytes,
        MaximumLength: bytes,
        Buffer: PWSTR(wide.as_mut_ptr()),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: HANDLE(dir.as_raw_handle()),
        ObjectName: &object_name,
        Attributes: OBJ_CASE_INSENSITIVE,
        ..Default::default()
    };
    let mut handle = HANDLE::default();
    let mut status_block = IO_STATUS_BLOCK::default();
    // SAFETY: `dir` sigue abierto, y el nombre y las estructuras viven durante toda la llamada.
    let status = unsafe {
        NtCreateFile(
            &mut handle,
            access,
            &attributes,
            &mut status_block,
            None,
            FILE_ATTRIBUTE_NORMAL,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            disposition,
            options | FILE_SYNCHRONOUS_IO_NONALERT,
            None,
            0,
        )
    };
    if status.is_err() {
        // SAFETY: solo traduce un número.
        let code = unsafe { RtlNtStatusToDosError(status) };
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    // SAFETY: la llamada tuvo éxito: el descriptor es válido y nadie más lo cierra.
    Ok(unsafe { File::from_raw_handle(handle.0) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, fs::OpenOptions, os::windows::fs::OpenOptionsExt};

    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

    fn scratch(name: &str) -> (tempfile::TempDir, File) {
        let path = tempfile::Builder::new().prefix(name).tempdir().unwrap();
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(&path)
            .unwrap();
        (path, dir)
    }

    #[test]
    fn lists_everything_even_when_it_needs_several_reads() {
        let (temp, dir) = scratch("open-dir-list");
        let path = temp.path();
        assert!(names(&dir, 150).unwrap().is_empty());
        let mut expected = BTreeSet::new();
        for i in 0..150 {
            let name = OsString::from(format!("{i}-ñ山-{}", "x".repeat(i)));
            fs::write(path.join(&name), b"").unwrap();
            expected.insert(name);
        }
        // Leerla otra vez empieza desde el principio.
        for _ in 0..2 {
            let listed = names(&dir, 150).unwrap();
            assert_eq!(listed.len(), 150);
            assert_eq!(listed.into_iter().collect::<BTreeSet<_>>(), expected);
        }
        // Con un tope no se recorre entera.
        let some = names(&dir, 3).unwrap().len();
        assert!((4..150).contains(&some), "{some}");
    }

    #[test]
    fn only_plain_names_inside_the_folder_are_accepted() {
        let (temp, dir) = scratch("open-dir-names");
        let path = temp.path();
        fs::create_dir(path.join("sub")).unwrap();
        fs::write(path.join("sub").join("a"), b"a").unwrap();
        fs::write(path.join("a"), b"a").unwrap();
        let outside = path.join("a").into_os_string();
        let long = OsString::from("x".repeat(40_000));
        let invalid = ["", ".", "..", "sub\\a", "sub/a", "..\\a", "a:flujo", "a\0b"];
        for name in invalid
            .map(OsStr::new)
            .into_iter()
            .chain([&*outside, &*long])
        {
            for result in [
                open(&dir, name).map(drop),
                create(&dir, name).map(drop),
            ] {
                assert_eq!(
                    result.unwrap_err().kind(),
                    io::ErrorKind::InvalidInput,
                    "{name:?}"
                );
            }
        }
    }

    #[test]
    fn errors_keep_their_meaning_and_nothing_is_overwritten() {
        let (temp, dir) = scratch("open-dir-errors");
        let path = temp.path();
        fs::create_dir(path.join("sub")).unwrap();
        fs::write(path.join("a"), b"mio").unwrap();
        for taken in ["a", "A", "sub"] {
            let error = create(&dir, taken.as_ref()).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists, "{taken}");
        }
        assert_eq!(fs::read(path.join("a")).unwrap(), b"mio");
        let missing = OsStr::new("falta");
        assert_eq!(
            open(&dir, missing).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        let mine = create(&dir, "b".as_ref()).unwrap();
        discard(&mine).unwrap();
        drop(mine);
        assert!(!path.join("b").exists() && path.join("a").exists());
    }
}
