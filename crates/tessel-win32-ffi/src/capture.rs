//! La imagen de una sola ventana, aunque otra la tape. No entra en el programa que la dibuja: la pide a
//! Windows, que pone un borde alrededor mientras se comparte.

use std::io;

use crate::video::{Image, Pixels, fit, to_nv12};

/// Una ventana que se puede compartir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shareable {
    pub id: isize,
    pub pid: u32,
    pub title: String,
}

/// Si este sistema puede capturar una ventana.
pub fn available() -> bool {
    #[cfg(windows)]
    return windows::Graphics::Capture::GraphicsCaptureSession::IsSupported().unwrap_or(false);
    #[cfg(not(windows))]
    false
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::{
        Graphics::{
            Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
            DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
            SizeInt32,
        },
        Win32::{
            Foundation::{HMODULE, HWND, LPARAM},
            Graphics::{
                Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
                Direct3D11::*,
                Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
                Dxgi::IDXGIDevice,
            },
            System::{
                Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
                WinRT::{
                    Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                    Graphics::Capture::IGraphicsCaptureItemInterop,
                },
            },
            UI::WindowsAndMessaging::*,
        },
        core::{BOOL, Interface, factory},
    };

    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: cierra lo que abrió `Window::open`, en el mismo hilo.
            unsafe { CoUninitialize() };
        }
    }

    /// Se queda en el hilo que la abrió.
    pub struct Window {
        id: isize,
        context: ID3D11DeviceContext,
        device: ID3D11Device,
        shared: IDirect3DDevice,
        pool: Direct3D11CaptureFramePool,
        session: GraphicsCaptureSession,
        size: SizeInt32,
        copy: Option<(ID3D11Texture2D, u32, u32)>,
        _com: Com,
    }

    fn device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
        let mut last = None;
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let (mut device, mut context) = (None, None);
            // SAFETY: las dos salidas viven durante la llamada.
            let made = unsafe {
                D3D11CreateDevice(
                    None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION,
                    Some(&mut device), None, Some(&mut context),
                )
            };
            match (made, device, context) {
                (Ok(()), Some(device), Some(context)) => return Ok((device, context)),
                (Err(error), ..) => last = Some(error),
                _ => {}
            }
        }
        Err(last.unwrap_or_else(windows::core::Error::empty))
    }

    impl Window {
        pub fn open(id: isize) -> io::Result<Self> {
            Ok(Self::create(id)?)
        }

        fn create(id: isize) -> windows::core::Result<Self> {
            // SAFETY: cada arranque logrado se cierra al soltar `Com`; las interfaces se piden con su tipo.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                let com = Com;
                let (device, context) = device()?;
                let shared: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
                let item: GraphicsCaptureItem =
                    factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(id as _))?;
                let size = item.Size()?;
                let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&shared, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
                let session = pool.CreateCaptureSession(&item)?;
                // El cursor de quien invita estorba a quien mira. Windows 10 viejo no lo admite.
                let _ = session.SetIsCursorCaptureEnabled(false);
                session.StartCapture()?;
                Ok(Self { id, context, device, shared, pool, session, size, copy: None, _com: com })
            }
        }

        /// La última imagen, dentro de `max`. Falso si no hay ninguna nueva; error si la ventana ya no está.
        pub fn grab(&mut self, max: (u32, u32), out: &mut Image) -> io::Result<bool> {
            // SAFETY: solo pregunta si sigue siendo una ventana.
            if !unsafe { IsWindow(Some(HWND(self.id as _))) }.as_bool() {
                return Err(io::ErrorKind::NotFound.into());
            }
            Ok(self.take(max, out)?)
        }

        fn take(&mut self, max: (u32, u32), out: &mut Image) -> windows::core::Result<bool> {
            let mut newest = None;
            while let Ok(frame) = self.pool.TryGetNextFrame() {
                newest = Some(frame);
            }
            let Some(frame) = newest else { return Ok(false) };
            let size = frame.ContentSize()?;
            if size.Width <= 0 || size.Height <= 0 {
                return Ok(false);
            }
            // SAFETY: las texturas son de este mismo dispositivo, y la copia se lee mientras está sujeta.
            unsafe {
                let texture: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
                let mut kind = D3D11_TEXTURE2D_DESC::default();
                texture.GetDesc(&mut kind);
                let copy = self.copy_for(&kind)?;
                self.context.CopyResource(&copy, &texture);
                let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
                // Al cambiar de tamaño la ventana puede ser mayor que la imagen, o menor.
                let (width, height) = (kind.Width.min(size.Width as u32), kind.Height.min(size.Height as u32));
                let stride = mapped.RowPitch as usize;
                let data = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), stride * kind.Height as usize);
                let to = fit(width, height, max);
                to_nv12(Pixels { width, height, stride, data }, to.0, to.1, out);
                self.context.Unmap(&copy, 0);
            }
            drop(frame);
            if size != self.size {
                self.size = size;
                self.pool.Recreate(&self.shared, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
            }
            Ok(true)
        }

        fn copy_for(&mut self, kind: &D3D11_TEXTURE2D_DESC) -> windows::core::Result<ID3D11Texture2D> {
            if let Some((copy, width, height)) = &self.copy
                && (*width, *height) == (kind.Width, kind.Height)
            {
                return Ok(copy.clone());
            }
            let wanted = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..*kind
            };
            let mut copy = None;
            // SAFETY: la descripción y la salida viven durante la llamada.
            unsafe { self.device.CreateTexture2D(&wanted, None, Some(&mut copy)) }?;
            let copy = copy.ok_or_else(windows::core::Error::empty)?;
            self.copy = Some((copy.clone(), kind.Width, kind.Height));
            Ok(copy)
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            let _ = self.session.Close();
            let _ = self.pool.Close();
        }
    }

    /// Las que alguien reconocería: visibles, con título, y que no sean de este programa.
    pub fn windows() -> Vec<Shareable> {
        unsafe extern "system" fn consider(window: HWND, list: LPARAM) -> BOOL {
            // SAFETY: `list` es el vector de abajo, vivo durante toda la enumeración.
            unsafe {
                let list = &mut *(list.0 as *mut Vec<Shareable>);
                let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
                let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
                if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || owned || style & WS_EX_TOOLWINDOW.0 != 0 {
                    return true.into();
                }
                // Las aplicaciones de la Tienda dejan ventanas que nadie ve.
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
                let mut pid = 0;
                GetWindowThreadProcessId(window, Some(&mut pid));
                let mut title = [0u16; 256];
                let len = GetWindowTextW(window, &mut title).max(0) as usize;
                let title = String::from_utf16_lossy(&title[..len]).trim().to_owned();
                if cloaked == 0 && pid != std::process::id() && !title.is_empty() && title != "Program Manager" {
                    list.push(Shareable { id: window.0 as isize, pid, title });
                }
                true.into()
            }
        }
        let mut list: Vec<Shareable> = Vec::new();
        // SAFETY: `consider` solo usa el vector mientras dura la llamada.
        let _ = unsafe { EnumWindows(Some(consider), LPARAM(&raw mut list as isize)) };
        list
    }
}

#[cfg(windows)]
pub use native::{Window, windows};

#[cfg(not(windows))]
mod other {
    use super::*;

    pub struct Window(std::convert::Infallible);
    impl Window {
        pub fn open(_id: isize) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn grab(&mut self, _max: (u32, u32), _out: &mut Image) -> io::Result<bool> {
            match self.0 {}
        }
    }
    pub fn windows() -> Vec<Shareable> {
        Vec::new()
    }
}
#[cfg(not(windows))]
pub use other::{Window, windows};

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    use windows::core::w;

    #[test]
    fn a_window_is_seen_with_its_own_color_and_its_end_is_noticed() {
        assert!(available());
        // SAFETY: la ventana es de esta prueba y de este hilo.
        unsafe {
            unsafe extern "system" fn paint(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(window, message, w, l) }
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(paint),
                lpszClassName: w!("TesselCaptura"),
                hbrBackground: CreateSolidBrush(COLORREF(0x0028C850)),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let window = CreateWindowExW(
                WS_EX_APPWINDOW, w!("TesselCaptura"), w!("Captura"), WS_POPUP,
                60, 60, 320, 240, None, None, None, None,
            ).unwrap();
            // Sin quitarle el foco a otra prueba.
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            let mut capture = Window::open(window.0 as isize).unwrap();
            let mut image = Image::default();
            let end = Instant::now() + Duration::from_secs(10);
            let mut bgra = Vec::new();
            loop {
                assert!(Instant::now() < end, "no llegó la imagen: {:?}", &bgra.get(..4));
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
                let _ = InvalidateRect(Some(window), None, true);
                if capture.grab((1920, 1080), &mut image).unwrap() {
                    crate::video::to_bgra(&image, &mut bgra);
                    let middle = (image.height / 2 * image.width + image.width / 2) as usize * 4;
                    if bgra[middle..middle + 3].iter().zip([0x28, 0xC8, 0x50]).all(|(a, b)| a.abs_diff(b) < 8) {
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            assert_eq!((image.width, image.height), (320, 240));
            // La propia no se ofrece: sería un espejo sin fin.
            assert!(super::windows().iter().all(|other| other.id != window.0 as isize));
            DestroyWindow(window).unwrap();
            assert_eq!(capture.grab((1920, 1080), &mut image).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        }
        assert!(Window::open(0).is_err());
    }
}
