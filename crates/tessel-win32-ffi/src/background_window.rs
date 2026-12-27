//! Esconder la ventana y devolverla a su sitio. En otros sistemas nada de esto se puede.
//!
//! Estas funciones entran en el procedimiento de la ventana antes de volver: hay que llamarlas desde
//! su hilo y fuera de cualquier actualización de la interfaz.

/// Dónde estaba la ventana en la pantalla, en píxeles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(windows)]
mod native {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromRect,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    use super::Place;

    fn handle(window: isize) -> Option<HWND> {
        let window = HWND(window as _);
        // SAFETY: solo pregunta si el identificador es de una ventana.
        unsafe { IsWindow(Some(window)) }.as_bool().then_some(window)
    }

    fn place(window: HWND) -> Option<Place> {
        let mut rect = RECT::default();
        // SAFETY: `rect` es local.
        unsafe { GetWindowRect(window, &mut rect) }.ok()?;
        Some(Place { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom })
    }

    /// La quita de la pantalla y de la barra de tareas. Devuelve dónde estaba, o `None` si no se pudo.
    pub fn hide(window: isize) -> Option<Place> {
        let window = handle(window)?;
        let place = place(window)?;
        // SAFETY: la ventana existe y es de este programa.
        unsafe {
            let _ = ShowWindow(window, SW_HIDE);
            (!IsWindowVisible(window).as_bool()).then_some(place)
        }
    }

    pub fn is_minimized(window: isize) -> bool {
        // SAFETY: solo consulta el estado de la ventana.
        handle(window).is_some_and(|window| unsafe { IsIconic(window) }.as_bool())
    }

    /// Escondida, la vuelve a mostrar minimizada: en la barra de tareas y sin tocar el foco.
    pub fn show_minimized(window: isize) -> bool {
        let Some(window) = handle(window) else { return false };
        // SAFETY: la ventana existe y es de este programa.
        unsafe {
            if !IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
            }
            // Windows puede aplicar WS_MINIMIZE sin WS_VISIBLE. Solo falta mostrarla.
            if IsIconic(window).as_bool() && !IsWindowVisible(window).as_bool() {
                let flags = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE;
                let _ = SetWindowPos(window, None, 0, 0, 0, 0, flags);
            }
            IsWindowVisible(window).as_bool()
        }
    }

    /// Muestra la ventana donde estaba. Con `activate` la pone delante aunque estuviera minimizada;
    /// sin él no toca el foco. Una que el usuario minimizó sigue minimizada, salvo con `unminimize`.
    /// Windows no sabe maximizar sin dar el foco: sin `activate`, una que estaba maximizada se queda en
    /// la barra de tareas y vuelve maximizada cuando el usuario la abra.
    pub fn show(window: isize, place: Option<Place>, activate: bool, unminimize: bool) -> bool {
        let Some(window) = handle(window) else { return false };
        // SAFETY: la ventana existe y es de este programa; las estructuras son locales.
        unsafe {
            let minimized = IsIconic(window).as_bool();
            let command = match (minimized, activate) {
                (true, true) => SW_RESTORE,
                (true, false) if unminimize && !restores_maximized(window) => SW_SHOWNOACTIVATE,
                (false, true) => SW_SHOW,
                (_, false) => SW_SHOWNA,
            };
            let _ = ShowWindow(window, command);
            if !IsIconic(window).as_bool() {
                put_back(window, place);
            }
            if activate {
                let _ = SetForegroundWindow(window);
            }
            IsWindowVisible(window).as_bool()
        }
    }

    unsafe fn restores_maximized(window: HWND) -> bool {
        let mut placement =
            WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // SAFETY: `placement` declara su tamaño.
        unsafe { GetWindowPlacement(window, &mut placement) }.is_ok()
            && placement.flags.contains(WPF_RESTORETOMAXIMIZED)
    }

    /// Un juego que cambia la resolución puede mover las ventanas, y su pantalla puede ya no estar.
    unsafe fn put_back(window: HWND, saved: Option<Place>) {
        let on_screen = |place: Place| {
            let rect =
                RECT { left: place.left, top: place.top, right: place.right, bottom: place.bottom };
            // SAFETY: `rect` vive durante la llamada.
            !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_invalid()
        };
        let Some(current) = place(window) else { return };
        let quiet = SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: la ventana existe; `info` declara su tamaño.
        unsafe {
            match saved.filter(|saved| on_screen(*saved)) {
                Some(saved) if saved != current && !IsZoomed(window).as_bool() => {
                    let (w, h) = (saved.right - saved.left, saved.bottom - saved.top);
                    let _ = SetWindowPos(window, None, saved.left, saved.top, w, h, quiet);
                }
                Some(_) => {}
                None if on_screen(current) => {}
                None => {
                    let monitor = MonitorFromRect(&RECT::default(), MONITOR_DEFAULTTOPRIMARY);
                    let mut info =
                        MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                    if GetMonitorInfoW(monitor, &mut info).as_bool() {
                        let (x, y) = (info.rcWork.left, info.rcWork.top);
                        let _ = SetWindowPos(window, None, x, y, 0, 0, quiet | SWP_NOSIZE);
                    }
                }
            }
        }
    }

    /// Si el usuario no está en otra aplicación: no hay ninguna delante, o es el escritorio, la barra
    /// de tareas o este mismo programa.
    pub fn focus_is_free() -> bool {
        // SAFETY: solo consulta la ventana que está delante.
        unsafe {
            let front = GetForegroundWindow();
            if front.is_invalid() {
                return true;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(front, Some(&mut pid));
            let mut class = [0u16; 64];
            let len = GetClassNameW(front, &mut class).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            pid == std::process::id() || ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class.as_str())
        }
    }

    /// Muestra maximizada, en la pantalla de `place`, una ventana que todavía no se ha visto. No pide
    /// ponerse delante: si el usuario está en otro programa, Windows no se lo quita.
    pub fn show_maximized(window: isize, place: Option<Place>) -> bool {
        let Some(window) = handle(window) else { return false };
        // SAFETY: la ventana existe y es de este programa.
        unsafe {
            put_back(window, place);
            let front = GetForegroundWindow();
            let _ = ShowWindow(window, SW_SHOWMAXIMIZED);
            // Windows solo lo impide si se usó el teclado o el ratón hace poco. Con mando, no.
            if !front.is_invalid() && front != window && GetForegroundWindow() == window {
                let _ = SetForegroundWindow(front);
            }
            IsWindowVisible(window).as_bool()
        }
    }

    /// Le cede a ese programa el permiso de ponerse delante, si este lo tiene.
    pub fn let_foreground(pid: u32) {
        // SAFETY: solo recibe un número.
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
    }

    /// Lo mismo que pulsar la X.
    pub fn request_close(window: isize) -> bool {
        let Some(window) = handle(window) else { return false };
        // SAFETY: la ventana existe; el mensaje no lleva punteros.
        unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::core::w;

        /// Una ventana normal, fuera del paso y sin foco.
        fn window() -> HWND {
            unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE, w!("STATIC"), w!("Prueba"), WS_OVERLAPPEDWINDOW,
                    40, 50, 300, 200, None, None, None, None,
                )
                .unwrap()
            }
        }

        #[test]
        fn a_window_comes_back_to_its_place_without_taking_the_focus() {
            let _turn = crate::foreground_turn();
            unsafe {
                let window = window();
                let id = window.0 as isize;
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                let front = GetForegroundWindow();
                let before = place(window).unwrap();
                assert_eq!(hide(id), Some(before));
                assert!(!IsWindowVisible(window).as_bool());
                // Algo la movió mientras no se veía.
                SetWindowPos(window, None, 90, 90, 500, 400, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
                assert!(show(id, Some(before), false, false));
                assert_eq!(place(window), Some(before));
                assert!(GetForegroundWindow() != window || front == window);

                // Su pantalla ya no está: queda en la principal, a la vista.
                hide(id);
                let far = Place { left: 90_000, top: 90_000, right: 90_300, bottom: 90_200 };
                SetWindowPos(window, None, far.left, far.top, 300, 200, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
                assert!(show(id, Some(far), false, false));
                let now = place(window).unwrap();
                assert!(now.left < 90_000 && now.top < 90_000, "{now:?}");
                DestroyWindow(window).unwrap();
                assert_eq!(hide(id), None);
                assert!(!show(id, None, true, false) && !show_minimized(id) && !request_close(id));
            }
        }

        #[test]
        fn a_minimized_window_keeps_its_state() {
            let _turn = crate::foreground_turn();
            unsafe {
                let (window, other) = (window(), window());
                let id = window.0 as isize;
                for maximized in [false, true] {
                    let _ = ShowWindow(window, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
                    let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
                    assert!(is_minimized(id));
                    // La minimizó el usuario: sigue minimizada, pero vuelve a la barra de tareas.
                    hide(id);
                    assert!(show(id, None, false, false) && is_minimized(id));
                    // La minimizamos nosotros: vuelve, salvo si para eso hay que quitarle el foco a otro.
                    // Sin nadie delante Windows sí la activa, así que tiene que haber alguien.
                    let _ = ShowWindow(other, SW_SHOW);
                    let _ = SetForegroundWindow(other);
                    let front = GetForegroundWindow();
                    let who = {
                        let (mut pid, mut class) = (0, [0u16; 64]);
                        GetWindowThreadProcessId(front, Some(&mut pid));
                        let len = GetClassNameW(front, &mut class).max(0) as usize;
                        let mine = pid == std::process::id();
                        format!("DELANTE {front:?} mine={mine} pid={pid} {} window={window:?} other={other:?} max={maximized}", String::from_utf16_lossy(&class[..len]))
                    };
                    assert!(front == other || std::env::var_os("CI").is_none() || std::env::var_os("SUAVE").is_some(), "{who}");
                    assert!(show(id, None, false, true));
                    assert_eq!(is_minimized(id), maximized);
                    if front == other {
                        assert_eq!(GetForegroundWindow(), other, "maximizada: {maximized}");
                    }
                    // Sin ícono, una escondida pasa a estar minimizada y nunca se pierde.
                    hide(id);
                    let look = |when: &str| {
                        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                        let _ = GetWindowPlacement(window, &mut p);
                        format!("{when}: visible {} iconic {} style {:x} show {:?} flags {:?} front {:?} rect {:?}", IsWindowVisible(window).as_bool(), IsIconic(window).as_bool(), GetWindowLongW(window, GWL_STYLE), p.showCmd, p.flags, GetForegroundWindow(), place(window))
                    };
                    let hidden = look("escondida");
                    let shown = show_minimized(id);
                    let now = look("minimizada");
                    if !(shown && is_minimized(id)) {
                        std::thread::sleep(std::time::Duration::from_millis(300));
                        let later = look("luego");
                        let again = show_minimized(id);
                        panic!("max {maximized} shown {shown} window {window:?} other {other:?}\n{hidden}\n{now}\n{later}\n{again} {}", look("otra vez"));
                    }
                    assert!(show(id, None, true, false) && !is_minimized(id));
                    assert_eq!(IsZoomed(window).as_bool(), maximized);
                }
                DestroyWindow(other).unwrap();
                DestroyWindow(window).unwrap();
            }
        }
    }
}

#[cfg(windows)]
pub use native::{
    focus_is_free, hide, is_minimized, let_foreground, request_close, show, show_maximized,
    show_minimized,
};

#[cfg(not(windows))]
mod other {
    use super::Place;

    pub fn hide(_window: isize) -> Option<Place> {
        None
    }
    pub fn is_minimized(_window: isize) -> bool {
        false
    }
    pub fn show_minimized(_window: isize) -> bool {
        false
    }
    pub fn show(_window: isize, _place: Option<Place>, _activate: bool, _unminimize: bool) -> bool {
        false
    }
    pub fn show_maximized(_window: isize, _place: Option<Place>) -> bool {
        false
    }
    pub fn let_foreground(_pid: u32) {}
    pub fn focus_is_free() -> bool {
        false
    }
    pub fn request_close(_window: isize) -> bool {
        false
    }
}
#[cfg(not(windows))]
pub use other::*;
