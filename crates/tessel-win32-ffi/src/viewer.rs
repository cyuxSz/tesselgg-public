//! La ventana donde se ve la partida de otro equipo. Vive en su propio hilo.
//!
//! F11 la pone a pantalla completa y Esc la devuelve. El teclado cuenta como un mando mientras esta ventana
//! es la que tiene el foco; en las demás no se mira ni una tecla.

#[cfg(not(windows))]
use std::io;

use crate::xinput::XInputPad;

/// Tecla y botón. Las direcciones del mando izquierdo van aparte.
const KEYS: [(u16, u16); 14] = [
    (0x20, 0x1000), // Espacio: A
    (0x4C, 0x2000), // L: B
    (0x4A, 0x4000), // J: X
    (0x49, 0x8000), // I: Y
    (0x51, 0x0100), // Q: LB
    (0x45, 0x0200), // E: RB
    (0x0D, 0x0010), // Intro: Start
    (0x08, 0x0020), // Retroceso: Back
    (0x26, 0x0001), // Flechas: cruceta
    (0x28, 0x0002),
    (0x25, 0x0004),
    (0x27, 0x0008),
    (0x46, 0x0040), // F: mando izquierdo
    (0x47, 0x0080), // G: mando derecho
];

/// El teclado como mando: WASD mueve, Mayús y Control son los gatillos.
pub fn keys_as_pad(down: impl Fn(u16) -> bool) -> XInputPad {
    let axis = |less: u16, more: u16| match (down(less), down(more)) {
        (true, false) => -i16::MAX,
        (false, true) => i16::MAX,
        _ => 0,
    };
    let trigger = |key: u16| if down(key) { 255 } else { 0 };
    XInputPad {
        buttons: KEYS.iter().filter(|(key, _)| down(*key)).fold(0, |all, (_, button)| all | button),
        triggers: (trigger(0x11), trigger(0x10)),
        left: (axis(0x41, 0x44), axis(0x53, 0x57)),
        right: (0, 0),
    }
}

/// Dónde se dibuja para llenar la ventana sin deformar: izquierda, arriba, ancho, alto.
pub fn place(image: (u32, u32), window: (i32, i32)) -> (i32, i32, i32, i32) {
    let (w, h) = (i64::from(image.0.max(1)), i64::from(image.1.max(1)));
    let (to_w, to_h) = (i64::from(window.0.max(0)), i64::from(window.1.max(0)));
    let (width, height) = if to_w * h <= to_h * w { (to_w, to_w * h / w) } else { (to_h * w / h, to_h) };
    (((to_w - width) / 2) as i32, ((to_h - height) / 2) as i32, width as i32, height as i32)
}

#[cfg(windows)]
mod native {
    use std::{
        io,
        sync::{
            Arc, Mutex, PoisonError,
            atomic::{AtomicBool, Ordering},
            mpsc,
        },
        thread::JoinHandle,
    };

    use windows::{
        Win32::{
            Foundation::*,
            Graphics::Gdi::*,
            System::LibraryLoader::GetModuleHandleW,
            UI::{Input::KeyboardAndMouse::GetAsyncKeyState, WindowsAndMessaging::*},
        },
        core::{HSTRING, w},
    };

    use super::{XInputPad, keys_as_pad, place};
    use crate::{
        video::{Image, to_bgra},
        xinput::poll_xinput_slot,
    };

    #[derive(Default)]
    struct Picture {
        size: (u32, u32),
        data: Vec<u8>,
    }

    #[derive(Default)]
    struct State {
        picture: Mutex<Picture>,
        closed: AtomicBool,
    }

    pub struct Viewer {
        window: isize,
        state: Arc<State>,
        /// Para convertir fuera del dibujo y cambiarla de golpe.
        spare: Vec<u8>,
        thread: Option<JoinHandle<()>>,
    }

    impl Viewer {
        pub fn open(title: &str) -> io::Result<Self> {
            let state = Arc::new(State::default());
            let (tx, opened) = mpsc::channel();
            let (title, shared) = (HSTRING::from(title), state.clone());
            let thread = std::thread::Builder::new().name("tessel-visor".into()).spawn(move || run(&title, &shared, &tx))?;
            let window = opened.recv().map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))??;
            Ok(Self { window, state, spare: Vec::new(), thread: Some(thread) })
        }

        pub fn show(&mut self, image: &Image) {
            to_bgra(image, &mut self.spare);
            {
                let mut picture = self.state.picture.lock().unwrap_or_else(PoisonError::into_inner);
                picture.size = (image.width, image.height);
                std::mem::swap(&mut picture.data, &mut self.spare);
            }
            // SAFETY: pide que se dibuje; una ventana que ya no existe solo devuelve error.
            let _ = unsafe { InvalidateRect(Some(HWND(self.window as _)), None, false) };
        }

        pub fn watcher(&self) -> Watcher {
            Watcher { window: self.window, state: self.state.clone() }
        }

        pub fn closed(&self) -> bool {
            self.state.closed.load(Ordering::SeqCst)
        }
    }

    impl Drop for Viewer {
        fn drop(&mut self) {
            if !self.closed() {
                // SAFETY: solo deja un mensaje; el hilo de la ventana la cierra.
                let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// Lo que se está pulsando para esa ventana. Vale en otro hilo.
    pub struct Watcher {
        window: isize,
        state: Arc<State>,
    }

    impl Watcher {
        pub fn closed(&self) -> bool {
            self.state.closed.load(Ordering::SeqCst)
        }

        /// Sin el foco, todo suelto. `slot` es el mando que se usa; sin él, el teclado.
        pub fn pad(&self, slot: Option<u32>) -> XInputPad {
            // SAFETY: son consultas sin punteros.
            unsafe {
                if GetForegroundWindow().0 as isize != self.window {
                    return XInputPad::default();
                }
                if let Some(pad) = slot.and_then(poll_xinput_slot) {
                    return pad;
                }
                keys_as_pad(|key| GetAsyncKeyState(key.into()) < 0)
            }
        }
    }

    fn run(title: &HSTRING, state: &Arc<State>, opened: &mpsc::Sender<windows::core::Result<isize>>) {
        // SAFETY: `state` vive hasta que termina este hilo, después de destruir la ventana.
        unsafe {
            let made = (|| {
                let module = GetModuleHandleW(None)?;
                let class = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(procedure),
                    hInstance: module.into(),
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    lpszClassName: w!("TesselGGVisor"),
                    ..Default::default()
                };
                // Si ya estaba registrada, sirve la misma.
                RegisterClassW(&class);
                let place = CW_USEDEFAULT;
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(), w!("TesselGGVisor"), title, WS_OVERLAPPEDWINDOW,
                    place, place, 1280, 760, None, None, Some(module.into()), None,
                )?;
                SetWindowLongPtrW(window, GWLP_USERDATA, Arc::as_ptr(state) as isize);
                let _ = ShowWindow(window, SW_SHOW);
                let _ = SetForegroundWindow(window);
                Ok(window.0 as isize)
            })();
            let failed = made.is_err();
            let _ = opened.send(made);
            if !failed {
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    DispatchMessageW(&message);
                }
            }
            state.closed.store(true, Ordering::SeqCst);
        }
    }

    unsafe extern "system" fn procedure(window: HWND, message: u32, key: WPARAM, more: LPARAM) -> LRESULT {
        // SAFETY: el puntero lo puso `run` y vive más que la ventana; antes de ponerlo es nulo.
        unsafe {
            let state = (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref();
            match message {
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    let device = BeginPaint(window, &mut paint);
                    if let Some(state) = state {
                        draw(window, device, &state.picture.lock().unwrap_or_else(PoisonError::into_inner));
                    }
                    let _ = EndPaint(window, &paint);
                    LRESULT(0)
                }
                // Lo pinta todo `draw`: borrar antes parpadea.
                WM_ERASEBKGND => LRESULT(1),
                WM_KEYDOWN if key.0 == 0x7A && more.0 & (1 << 30) == 0 => {
                    fullscreen(window, !is_fullscreen(window));
                    LRESULT(0)
                }
                WM_KEYDOWN if key.0 == 0x1B => {
                    fullscreen(window, false);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(window, message, key, more),
            }
        }
    }

    unsafe fn draw(window: HWND, device: HDC, picture: &Picture) {
        // SAFETY: la imagen mide lo que dice su descripción, y está sujeta mientras se dibuja.
        unsafe {
            let mut area = RECT::default();
            let _ = GetClientRect(window, &mut area);
            let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
            let (w, h) = picture.size;
            if picture.data.is_empty() || picture.data.len() != w as usize * h as usize * 4 {
                FillRect(device, &area, black);
                return;
            }
            let (x, y, width, height) = place(picture.size, (area.right, area.bottom));
            for bar in [
                RECT { right: x, ..area },
                RECT { left: x + width, ..area },
                RECT { bottom: y, ..area },
                RECT { top: y + height, ..area },
            ] {
                if bar.right > bar.left && bar.bottom > bar.top {
                    FillRect(device, &bar, black);
                }
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    // Negativo: la primera fila es la de arriba.
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetStretchBltMode(device, COLORONCOLOR);
            StretchDIBits(
                device, x, y, width, height, 0, 0, w as i32, h as i32,
                Some(picture.data.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY,
            );
        }
    }

    unsafe fn is_fullscreen(window: HWND) -> bool {
        // SAFETY: solo consulta el estilo.
        unsafe { GetWindowLongPtrW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == 0 }
    }

    unsafe fn fullscreen(window: HWND, on: bool) {
        // SAFETY: la ventana es de este hilo; `info` declara su tamaño.
        unsafe {
            if on == is_fullscreen(window) {
                return;
            }
            let frame = SWP_FRAMECHANGED | SWP_NOZORDER;
            if on {
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info);
                let all = info.rcMonitor;
                SetWindowLongPtrW(window, GWL_STYLE, (WS_POPUP | WS_VISIBLE).0 as isize);
                let _ = SetWindowPos(window, None, all.left, all.top, all.right - all.left, all.bottom - all.top, frame);
            } else {
                SetWindowLongPtrW(window, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize);
                let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut info);
                let work = info.rcWork;
                let (w, h) = ((work.right - work.left) * 3 / 4, (work.bottom - work.top) * 3 / 4);
                let _ = SetWindowPos(window, None, work.left + w / 6, work.top + h / 6, w, h, frame);
            }
        }
    }
}

#[cfg(windows)]
pub use native::{Viewer, Watcher};

#[cfg(not(windows))]
mod other {
    use super::{XInputPad, io};
    use crate::video::Image;

    pub struct Viewer(std::convert::Infallible);
    impl Viewer {
        pub fn open(_title: &str) -> io::Result<Self> {
            Err(io::ErrorKind::Unsupported.into())
        }
        pub fn show(&mut self, _image: &Image) {
            match self.0 {}
        }
        pub fn watcher(&self) -> Watcher {
            match self.0 {}
        }
        pub fn closed(&self) -> bool {
            match self.0 {}
        }
    }

    pub struct Watcher(std::convert::Infallible);
    impl Watcher {
        pub fn closed(&self) -> bool {
            match self.0 {}
        }
        pub fn pad(&self, _slot: Option<u32>) -> XInputPad {
            match self.0 {}
        }
    }
}
#[cfg(not(windows))]
pub use other::{Viewer, Watcher};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyboard_is_a_pad() {
        assert_eq!(keys_as_pad(|_| false), XInputPad::default());
        let held = [0x57, 0x44, 0x20, 0x10];
        let pad = keys_as_pad(|key| held.contains(&key));
        assert_eq!((pad.buttons, pad.triggers, pad.left), (0x1000, (0, 255), (i16::MAX, i16::MAX)));
        // Dos direcciones contrarias se anulan.
        assert_eq!(keys_as_pad(|key| key == 0x41 || key == 0x44).left, (0, 0));
        let mut buttons: Vec<_> = KEYS.iter().map(|(_, button)| button).collect();
        buttons.sort();
        buttons.dedup();
        assert_eq!(buttons.len(), KEYS.len());
    }

    #[test]
    fn the_picture_fills_the_window_without_changing_shape() {
        assert_eq!(place((1920, 1080), (1920, 1080)), (0, 0, 1920, 1080));
        assert_eq!(place((1920, 1080), (1000, 1000)), (0, 219, 1000, 562));
        assert_eq!(place((400, 800), (1000, 800)), (300, 0, 400, 800));
        assert_eq!(place((400, 800), (0, 0)), (0, 0, 0, 0));
    }
}
