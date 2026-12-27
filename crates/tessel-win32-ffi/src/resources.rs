//! Consultas puntuales, sin crear procesos ni dispositivos gráficos.

#[cfg(windows)]
pub fn physical_memory() -> Option<(u64, u64)> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: la estructura tiene el tamaño indicado y vive durante la llamada.
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some((status.ullTotalPhys, status.ullAvailPhys))
}

/// La de la tarjeta con más memoria: en una portátil, la primera suele ser la integrada y los juegos
/// usan la otra. El presupuesto de
/// QueryVideoMemoryInfo es del proceso, no la memoria libre del equipo.
#[cfg(windows)]
pub fn dedicated_video_memory() -> Option<u64> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };

    // SAFETY: se pide la interfaz de la fábrica fuera de DllMain y se usa en este hilo.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    // SAFETY: la fábrica sigue viva y DXGI devuelve un error al terminar la lista.
    (0..)
        .map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok())
        // SAFETY: la interfaz sigue viva y la descripción se devuelve por valor.
        .filter_map(|adapter| unsafe { adapter.GetDesc1() }.ok())
        .filter(|desc| {
            desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32 == 0
        })
        .map(|desc| desc.DedicatedVideoMemory as u64)
        .max()
        .filter(|bytes| *bytes > 0)
}

#[cfg(not(windows))]
pub fn dedicated_video_memory() -> Option<u64> {
    None
}

#[cfg(windows)]
pub fn free_bytes(dir: &std::path::Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};

    let mut path: Vec<_> = dir.as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return None;
    }
    path.push(0);
    let mut free = 0;
    // SAFETY: la ruta termina en cero y tanto ella como la salida viven durante la llamada.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(path.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}
