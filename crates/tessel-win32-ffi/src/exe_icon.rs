//! Ícono principal de un programa, en el tamaño más grande que traiga. Solo lee el archivo:
//! nunca lo ejecuta.
use std::path::Path;

/// Píxeles RGBA sin premultiplicar, de arriba abajo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[cfg(any(windows, test))]
const MAX_ICON_SIZE: u32 = 256;

/// Lado del dibujo más grande de un grupo de íconos (`GRPICONDIR`).
#[cfg(any(windows, test))]
fn largest_size(group: &[u8]) -> Option<u32> {
    const HEADER: usize = 6;
    const ENTRY: usize = 14;
    let count = usize::from(u16::from_le_bytes([*group.get(4)?, *group.get(5)?]));
    group
        .get(HEADER..)?
        .chunks_exact(ENTRY)
        .take(count)
        // Un byte no alcanza para 256: el formato lo escribe como 0.
        .map(|entry| if entry[0] == 0 { MAX_ICON_SIZE } else { u32::from(entry[0]) })
        .max()
}

/// `None` si el archivo no se puede leer, no trae ícono o el ícono no se vería.
#[cfg(not(windows))]
pub fn largest_icon(_exe: &Path) -> Option<IconPixels> {
    None
}

/// `None` si el archivo no se puede leer, no trae ícono o el ícono no se vería.
#[cfg(windows)]
pub fn largest_icon(exe: &Path) -> Option<IconPixels> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, PrivateExtractIconsW};

    struct Icon(HICON);
    impl Drop for Icon {
        fn drop(&mut self) {
            // SAFETY: lo creó `PrivateExtractIconsW` y solo se destruye aquí.
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }

    let mut path = [0u16; 260];
    let wide: Vec<u16> = exe.as_os_str().encode_wide().collect();
    // Siempre queda al menos un cero al final.
    if wide.len() >= path.len() || wide.contains(&0) {
        return None;
    }
    path[..wide.len()].copy_from_slice(&wide);

    let size = first_group_size(&path)?;
    let mut icons = [HICON::default()];
    // SAFETY: `path` termina en cero e `icons` tiene sitio para el único ícono pedido.
    let found = unsafe {
        PrivateExtractIconsW(&path, 0, size as i32, size as i32, Some(&mut icons), None, 0)
    };
    // 0xFFFFFFFF: no se encontró el archivo.
    if found != 1 || icons[0].is_invalid() {
        return None;
    }
    let icon = Icon(icons[0]);
    icon_pixels(icon.0)
}

/// Tamaño del primer grupo de íconos del programa: el mismo que se extrae con el índice 0.
#[cfg(windows)]
fn first_group_size(path: &[u16; 260]) -> Option<u32> {
    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::System::LibraryLoader::{
        EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        LoadLibraryExW, LoadResource, LockResource, SizeofResource,
    };
    use windows::Win32::UI::WindowsAndMessaging::RT_GROUP_ICON;
    use windows::core::{BOOL, PCWSTR};

    struct Module(HMODULE);
    impl Drop for Module {
        fn drop(&mut self) {
            // SAFETY: lo abrió `LoadLibraryExW` y solo se libera aquí.
            let _ = unsafe { FreeLibrary(self.0) };
        }
    }

    unsafe extern "system" fn first(module: HMODULE, kind: PCWSTR, name: PCWSTR, out: isize) -> BOOL {
        // SAFETY: `out` es el `Option<u32>` de quien enumera, vivo durante la enumeración. Los
        // datos del recurso pertenecen al módulo abierto y miden lo que dice `SizeofResource`.
        unsafe {
            let resource = FindResourceW(Some(module), name, kind);
            if !resource.is_invalid()
                && let Ok(data) = LoadResource(Some(module), resource)
            {
                let bytes = LockResource(data).cast::<u8>();
                let len = SizeofResource(Some(module), resource) as usize;
                if !bytes.is_null() {
                    *(out as *mut Option<u32>) =
                        largest_size(std::slice::from_raw_parts(bytes, len));
                }
            }
        }
        BOOL(0)
    }

    let mut size: Option<u32> = None;
    // SAFETY: `path` termina en cero; el módulo se abre como datos, sin ejecutar su código, y
    // `size` vive más que la enumeración.
    unsafe {
        let flags = LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE;
        let module = Module(LoadLibraryExW(PCWSTR(path.as_ptr()), None, flags).ok()?);
        // Se detiene en el primero, y por eso devuelve «falso» aunque salga bien.
        let _ = EnumResourceNamesW(
            Some(module.0),
            RT_GROUP_ICON,
            Some(first),
            &mut size as *mut Option<u32> as isize,
        );
    }
    size
}

#[cfg(windows)]
fn icon_pixels(icon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<IconPixels> {
    use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP};
    use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    struct Bitmap(HBITMAP);
    impl Drop for Bitmap {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                // SAFETY: es una copia creada por `GetIconInfo` y solo se borra aquí.
                let _ = unsafe { DeleteObject(self.0.into()) };
            }
        }
    }

    let mut info = ICONINFO::default();
    // SAFETY: `icon` sigue vivo e `info` recibe dos copias que liberan los `Bitmap`.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let (color, mask) = (Bitmap(info.hbmColor), Bitmap(info.hbmMask));
    if color.0.is_invalid() {
        return None;
    }

    let mut shape = BITMAP::default();
    // SAFETY: `shape` mide lo que se indica.
    let copied = unsafe {
        GetObjectW(
            color.0.into(),
            size_of::<BITMAP>() as i32,
            Some((&mut shape as *mut BITMAP).cast()),
        )
    };
    let (width, height) = (u32::try_from(shape.bmWidth).ok()?, u32::try_from(shape.bmHeight).ok()?);
    let valid = 1..=MAX_ICON_SIZE;
    if copied == 0 || !valid.contains(&width) || !valid.contains(&height) {
        return None;
    }

    let mut rgba = bitmap_bgra(color.0, width, height)?;
    // Los íconos antiguos no traen transparencia propia: la dice la máscara.
    if rgba.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        let mask = bitmap_bgra(mask.0, width, height)?;
        for (pixel, hidden) in rgba.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
            pixel[3] = if hidden[0] == 0 { 255 } else { 0 };
        }
    }
    if rgba.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        return None;
    }
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(IconPixels { width, height, rgba })
}

#[cfg(windows)]
fn bitmap_bgra(
    bitmap: windows::Win32::Graphics::Gdi::HBITMAP,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, ReleaseDC,
    };

    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negativo: de arriba abajo.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `pixels` tiene ancho × alto × 4 bytes, justo lo que describe `info`, y el contexto
    // de pantalla se devuelve siempre.
    let lines = unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let lines = GetDIBits(
            screen,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    (lines == height as i32).then_some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(sizes: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        for (i, &size) in sizes.iter().enumerate() {
            bytes.extend([size, size, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0, i as u8 + 1, 0]);
        }
        bytes
    }

    #[test]
    fn picks_the_largest_icon_of_a_group() {
        assert_eq!(largest_size(&group(&[16, 48, 32])), Some(48));
        assert_eq!(largest_size(&group(&[16, 0, 32])), Some(256));
        assert_eq!(largest_size(&group(&[])), None);
        assert_eq!(largest_size(&[]), None);
        // Dice tener más íconos de los que trae.
        let mut cut = group(&[16, 48]);
        cut.truncate(6 + 14 + 3);
        assert_eq!(largest_size(&cut), Some(16));
    }

    #[test]
    fn files_without_an_icon_give_none() {
        let path = std::env::temp_dir().join(format!("tessel-sin-icono-{}.exe", std::process::id()));
        assert_eq!(largest_icon(&path), None);
        std::fs::write(&path, b"MZ esto no es un programa").unwrap();
        assert_eq!(largest_icon(&path), None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(largest_icon(&std::env::temp_dir()), None);
        assert_eq!(largest_icon(Path::new(&"a".repeat(400))), None);
    }

    /// Ícono inventado de un color, con la mitad de arriba transparente.
    #[cfg(windows)]
    fn drawing(size: u32, bgr: [u8; 3]) -> Vec<u8> {
        let mut dib = Vec::new();
        dib.extend(40u32.to_le_bytes());
        dib.extend(size.to_le_bytes());
        dib.extend((size * 2).to_le_bytes());
        dib.extend([1, 0, 32, 0]);
        dib.extend([0; 24]);
        // Las filas van de abajo arriba.
        for row in 0..size {
            for _ in 0..size {
                dib.extend(bgr);
                dib.push(if row < size / 2 { 255 } else { 0 });
            }
        }
        dib.extend(vec![0; (size.div_ceil(32) * 4 * size) as usize]);
        dib
    }

    #[cfg(windows)]
    #[test]
    fn reads_the_largest_icon_of_a_program_with_transparency() {
        use windows::Win32::System::LibraryLoader::{
            BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
        };
        use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
        use windows::core::{HSTRING, PCWSTR};

        let exe = std::env::temp_dir().join(format!("tessel-icono-{}.exe", std::process::id()));
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        let icons = [drawing(16, [0, 0, 255]), drawing(64, [10, 120, 200])];
        let mut group = group(&[16, 64]);
        for (i, icon) in icons.iter().enumerate() {
            group[6 + 14 * i + 8..][..4].copy_from_slice(&(icon.len() as u32).to_le_bytes());
        }
        // SAFETY: cada recurso se copia durante su llamada, con su tamaño real.
        unsafe {
            let update = BeginUpdateResourceW(&HSTRING::from(exe.as_path()), true).unwrap();
            for (i, icon) in icons.iter().enumerate() {
                let name = PCWSTR((i + 1) as *const u16);
                let data = Some(icon.as_ptr().cast());
                UpdateResourceW(update, RT_ICON, name, 0, data, icon.len() as u32).unwrap();
            }
            let name = PCWSTR(1 as *const u16);
            let data = Some(group.as_ptr().cast());
            UpdateResourceW(update, RT_GROUP_ICON, name, 0, data, group.len() as u32).unwrap();
            EndUpdateResourceW(update, false).unwrap();
        }
        let icon = largest_icon(&exe);
        std::fs::remove_file(&exe).unwrap();

        let icon = icon.unwrap();
        assert_eq!((icon.width, icon.height), (64, 64));
        assert_eq!(icon.rgba[3], 0);
        assert_eq!(icon.rgba[(60 * 64 + 30) * 4..][..4], [200, 120, 10, 255]);
    }
}
