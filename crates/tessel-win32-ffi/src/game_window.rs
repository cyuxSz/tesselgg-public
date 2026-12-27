//! La ventana de un juego: encontrarla, ponerla en su sitio sin barra de título ni bordes, y pedirle que
//! se cierre. No entra en su proceso y no le quita el foco a nadie.

use crate::window_ops::DisplayRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameWindow {
    pub id: isize,
    pub pid: u32,
    /// Lo que se ve de ella, sin el margen invisible que Windows añade alrededor.
    pub rect: DisplayRect,
    /// Tiene barra de título o bordes, y el juego contesta: se le pueden quitar.
    pub framed: bool,
}

#[cfg(windows)]
pub use native::{close, cover_taskbar, main_window, place};

#[cfg(not(windows))]
pub fn cover_taskbar(_window: GameWindow) -> bool {
    false
}

#[cfg(not(windows))]
pub fn close(_pids: &[u32]) -> usize {
    0
}

#[cfg(not(windows))]
pub fn main_window(_pids: &[u32]) -> Option<GameWindow> {
    None
}

#[cfg(not(windows))]
pub fn place(_window: GameWindow, _target: DisplayRect) -> bool {
    false
}

#[cfg(windows)]
mod native {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{
        DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList2, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;

    use super::{DisplayRect, GameWindow};
    use crate::com::Com;
    use crate::dpi_geometry::{DwmFrameMargins, compensate_dwm_margins};

    /// Lo que dibuja la barra de título, sus botones y los bordes.
    const FRAME: u32 = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;

    struct Search<'a> {
        pids: &'a [u32],
        best: Option<GameWindow>,
    }

    /// La ventana más grande a la vista de esos procesos. Las minimizadas, los avisos que dependen de
    /// otra y las que Windows tiene ocultas no cuentan.
    pub fn main_window(pids: &[u32]) -> Option<GameWindow> {
        let mut search = Search { pids, best: None };
        if !pids.is_empty() {
            // SAFETY: `search` vive durante la llamada, que no vuelve hasta terminar.
            unsafe {
                let _ = EnumWindows(Some(consider), LPARAM(&raw mut search as isize));
            }
        }
        search.best.map(|best| {
            let window = HWND(best.id as _);
            GameWindow { framed: has_frame(window) && answers(window), ..best }
        })
    }

    fn style(window: HWND) -> u32 {
        // SAFETY: solo consulta; con una ventana que ya no existe da 0.
        unsafe { GetWindowLongPtrW(window, GWL_STYLE) as u32 }
    }

    fn has_frame(window: HWND) -> bool {
        let style = style(window);
        style & WS_THICKFRAME.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0
    }

    /// Mientras carga, un juego puede no atender a su ventana, y cambiarle el marco esperaría por él.
    fn answers(window: HWND) -> bool {
        // SAFETY: el mensaje no hace nada y la espera tiene un tope.
        unsafe { SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 100, None) }.0 != 0
    }

    unsafe extern "system" fn consider(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: es el `Search` de `main_window`, y nadie más lo usa mientras tanto.
        let search = unsafe { &mut *(search.0 as *mut Search) };
        let pid = owner(window);
        if search.pids.contains(&pid)
            && is_main(window)
            && let Some((_, seen)) = rects(window)
        {
            let area = |rect: DisplayRect| i64::from(rect.w) * i64::from(rect.h);
            if area(seen) > search.best.map_or(0, |best| area(best.rect)) {
                search.best = Some(GameWindow { id: window.0 as isize, pid, rect: seen, framed: false });
            }
        }
        BOOL(1)
    }

    fn owner(window: HWND) -> u32 {
        let mut pid = 0;
        // SAFETY: `pid` es local; con una ventana que ya no existe queda en 0.
        unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        pid
    }

    fn is_main(window: HWND) -> bool {
        // SAFETY: solo consulta.
        is_top(window) && !unsafe { IsIconic(window) }.as_bool()
    }

    /// Una ventana principal, aunque esté minimizada.
    fn is_top(window: HWND) -> bool {
        let mut cloaked = 0u32;
        // SAFETY: solo consulta; `cloaked` es local y se dice su tamaño.
        unsafe {
            let _ = DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            );
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            IsWindowVisible(window).as_bool()
                && cloaked == 0
                && style & WS_EX_TOOLWINDOW.0 == 0
                // Algunos programas cuelgan su ventana principal de otra que nunca se ve.
                && !GetWindow(window, GW_OWNER).is_ok_and(|other| IsWindowVisible(other).as_bool())
        }
    }

    /// La ventana entera y lo que se ve de ella.
    fn rects(window: HWND) -> Option<(RECT, DisplayRect)> {
        let (mut whole, mut seen) = (RECT::default(), RECT::default());
        // SAFETY: las dos salidas son locales y se dice su tamaño.
        unsafe {
            GetWindowRect(window, &mut whole).ok()?;
            let known = DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut seen).cast(),
                size_of::<RECT>() as u32,
            );
            if known.is_err() || seen.right <= seen.left || seen.bottom <= seen.top {
                seen = whole;
            }
        }
        let rect = DisplayRect {
            x: seen.left,
            y: seen.top,
            w: seen.right - seen.left,
            h: seen.bottom - seen.top,
        };
        Some((whole, rect))
    }

    /// Pide que esa ventana ocupe `target`, sin esperar a que el juego conteste, y le quita el marco si
    /// lo tiene. Falso si ya no es de ese proceso, si se minimizó o si Windows no lo permite, como con un
    /// juego abierto como administrador.
    pub fn place(game: GameWindow, target: DisplayRect) -> bool {
        let window = HWND(game.id as _);
        // El número de una ventana cerrada puede pasar a otro programa.
        if game.pid == 0 || owner(window) != game.pid || !is_main(window) {
            return false;
        }
        // SAFETY: la ventana es de ese proceso; ninguna de las dos llamadas espera a su hilo.
        unsafe {
            if IsZoomed(window).as_bool() {
                // Maximizada volvería sola a ocupar toda la pantalla.
                let _ = ShowWindowAsync(window, SW_SHOWNOACTIVATE);
            }
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            if game.framed {
                SetWindowLongPtrW(window, GWL_STYLE, (style(window) & !FRAME) as isize);
                flags |= SWP_FRAMECHANGED;
                if !has_frame(window) {
                    // Sin marco, lo que se ve es la ventana entera.
                    return SetWindowPos(window, None, target.x, target.y, target.w, target.h, flags).is_ok();
                }
            }
            let Some((whole, seen)) = rects(window) else { return false };
            let margins = DwmFrameMargins {
                left: (seen.x - whole.left).max(0),
                top: (seen.y - whole.top).max(0),
                right: (whole.right - seen.x - seen.w).max(0),
                bottom: (whole.bottom - seen.y - seen.h).max(0),
            };
            let to = compensate_dwm_margins(target, margins);
            SetWindowPos(window, None, to.x, to.y, to.w, to.h, flags).is_ok()
        }
    }

    /// Le dice a Windows que esa ventana es de pantalla completa: mientras se use, la barra de tareas
    /// queda detrás. Vuelve sola al pasar a otro programa.
    pub fn cover_taskbar(game: GameWindow) -> bool {
        let window = HWND(game.id as _);
        if game.pid == 0 || owner(window) != game.pid {
            return false;
        }
        let Ok(_com) = Com::start() else { return false };
        // SAFETY: COM está abierto en este hilo hasta después de soltar `taskbar`.
        unsafe {
            CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
                .and_then(|taskbar| {
                    taskbar.HrInit()?;
                    taskbar.MarkFullscreenWindow(window, true)
                })
                .is_ok()
        }
    }

    struct Closing<'a> {
        pids: &'a [u32],
        asked: usize,
    }

    /// Pide que se cierren las ventanas principales de esos procesos, también las minimizadas, como al
    /// pulsar su X: el juego puede guardar o preguntar. Devuelve a cuántas se lo pidió.
    pub fn close(pids: &[u32]) -> usize {
        unsafe extern "system" fn each(window: HWND, closing: LPARAM) -> BOOL {
            // SAFETY: es el `Closing` de `close`, y nadie más lo usa mientras tanto.
            let closing = unsafe { &mut *(closing.0 as *mut Closing) };
            closing.asked += usize::from(ask_to_close(window, closing.pids));
            BOOL(1)
        }
        let mut closing = Closing { pids, asked: 0 };
        if !pids.is_empty() {
            // SAFETY: `closing` vive durante la llamada, que no vuelve hasta terminar.
            unsafe {
                let _ = EnumWindows(Some(each), LPARAM(&raw mut closing as isize));
            }
        }
        closing.asked
    }

    fn ask_to_close(window: HWND, pids: &[u32]) -> bool {
        let pid = owner(window);
        pid != 0
            && pids.contains(&pid)
            && is_top(window)
            // SAFETY: solo deja un aviso en la cola de esa ventana.
            && unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::core::w;

        fn window(style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, parent: Option<HWND>, w: i32) -> HWND {
            unsafe {
                CreateWindowExW(
                    ex | WS_EX_NOACTIVATE, w!("STATIC"), w!("Prueba"), style, 40, 50, w, 200, parent,
                    None, None, None,
                )
                .unwrap()
            }
        }

        /// Todo en una prueba: las ventanas de las demás también son de este proceso.
        #[test]
        fn only_the_main_window_of_that_process_is_moved() {
            let _turn = crate::foreground_turn();
            let own = [std::process::id()];
            let normal = WS_OVERLAPPEDWINDOW;
            let main = window(normal, WINDOW_EX_STYLE(0), None, 1500);
            let tool = window(normal, WS_EX_TOOLWINDOW, None, 1700);
            let child = window(normal, WINDOW_EX_STYLE(0), Some(main), 1700);
            let show = |window, how| unsafe {
                let _ = ShowWindow(window, how);
            };
            for each in [main, tool, child] {
                show(each, SW_SHOWNOACTIVATE);
            }
            let found = main_window(&own).unwrap();
            assert_eq!((found.id, found.pid, found.framed), (main.0 as isize, own[0], true));
            assert_eq!(main_window(&[]), None);
            assert_eq!(main_window(&[4]), None);

            let target = DisplayRect { x: 100, y: 60, w: 640, h: 480 };
            assert!(!place(GameWindow { pid: 4, ..found }, target));
            assert!(place(found, target));
            assert_eq!(rects(main).unwrap().1, target);
            // Sin marco: la ventana entera es lo que se ve.
            assert_eq!(style(main) & FRAME, 0);
            let whole = rects(main).unwrap().0;
            assert_eq!((whole.left, whole.top, whole.right, whole.bottom), (100, 60, 740, 540));
            assert!(!main_window(&own).unwrap().framed);

            show(main, SW_SHOWMINNOACTIVE);
            assert!(!place(found, target));
            assert!(!ask_to_close(main, &[]) && !ask_to_close(main, &[4]) && !ask_to_close(tool, &own));
            // Minimizada también se cierra.
            assert!(ask_to_close(main, &own));
            let mut asked = MSG::default();
            assert!(unsafe { PeekMessageW(&mut asked, Some(main), WM_CLOSE, WM_CLOSE, PM_REMOVE) }.as_bool());
            unsafe {
                DestroyWindow(main).unwrap();
                DestroyWindow(tool).unwrap();
            }
            assert!(!place(found, target));
        }
    }
}
