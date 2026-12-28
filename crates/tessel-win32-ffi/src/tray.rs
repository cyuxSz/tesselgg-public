//! Ícono junto al reloj. Vive en su propio hilo, con una ventana invisible que recibe los clics.
//!
//! Mientras existe, otra copia del programa puede encontrarlo con [`wake`] y pedirle que se abra.
//! En otros sistemas no hay ícono: [`Tray::show`] devuelve un error y quien llama debe minimizar.

#[cfg(not(windows))]
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// Clic en el ícono o «Abrir» en su menú.
    Open,
    /// Otra copia del programa pide abrir esta. Si no lo hace en un rato, se abre ella.
    Wake,
    /// «Cerrar las copias» en su menú, o su atajo.
    CloseCopies,
    /// Se agotó la espera y la copia que lo pidió va a abrir su propia ventana.
    Takeover,
    Quit,
    /// El ícono desapareció y no se pudo volver a crear.
    Lost,
}

/// Lo que se espera a que la otra copia vuelva, incluso si tiene que abrir toda la aplicación.
pub const WAKE_WAIT: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 3 } else { 25 });

/// Textos del ícono y su menú.
#[derive(Debug, Clone, Copy)]
pub struct TrayTexts {
    pub tip: &'static str,
    pub open: &'static str,
    /// Solo con varias copias del juego abiertas.
    pub close: Option<&'static str>,
    pub quit: &'static str,
}

#[cfg(windows)]
pub use native::{Notifier, Tray, wake};

#[cfg(not(windows))]
pub struct Tray;

#[cfg(not(windows))]
impl Tray {
    pub fn show(
        _key: &str,
        _texts: TrayTexts,
        _on_event: impl Fn(TrayEvent) + Send + 'static,
    ) -> io::Result<Self> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(not(windows))]
impl Tray {
    pub fn notify(&self, _title: &str, _text: &str) {}
    pub fn notifier(&self) -> Notifier {
        Notifier
    }
}

#[cfg(not(windows))]
#[derive(Clone, Copy)]
pub struct Notifier;

#[cfg(not(windows))]
impl Notifier {
    pub fn notify(self, _title: &str, _text: &str) {}
}

/// Pide que se abra al programa escondido con esa clave. Verdadero si ya lo hizo.
#[cfg(not(windows))]
pub fn wake(_key: &str) -> bool {
    false
}

#[cfg(windows)]
mod native {
    use std::{cell::Cell, io, sync::mpsc, thread, time::{Duration, Instant}};

    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE,
        NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICONDATAW_0, NOTIFYICON_VERSION_4,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HSTRING, PCWSTR, w};

    use super::{TrayEvent, TrayTexts, WAKE_WAIT};
    use crate::process_list;

    const CLASS: PCWSTR = w!("TesselGG.Bandeja");
    const WM_ICON: u32 = WM_APP + 1;
    const WM_WAKE: u32 = WM_APP + 2;
    const WM_TAKEOVER: u32 = WM_APP + 4;
    /// Lo manda [`Tray`] al soltarse. Si la ventana se cierra sin él, el ícono se perdió.
    const WM_RELEASE: u32 = WM_APP + 3;
    /// Respuesta a `WM_WAKE`: distinta de lo que contesta una ventana cualquiera.
    const AWAKE: isize = 0x7E55;
    /// Enter sobre el ícono: `NIN_SELECT | NINF_KEY`.
    const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
    const ICON_ID: u32 = 1;
    const MENU_OPEN: usize = 1;
    const MENU_QUIT: usize = 2;
    const MENU_CLOSE: usize = 3;
    /// El Explorador puede estar ocupado o arrancando.
    const ADD_ATTEMPTS: u32 = 5;
    const ADD_WAIT: Duration = Duration::from_millis(200);
    const CLOSE_WAIT: Duration = Duration::from_secs(2);

    struct State {
        texts: TrayTexts,
        icon: HICON,
        /// Mensaje con el que el Explorador avisa de que volvió a arrancar.
        taskbar_created: u32,
        menu_open: Cell<bool>,
        released: Cell<bool>,
        on_event: Box<dyn Fn(TrayEvent)>,
    }

    /// El ícono. Al soltarlo se quita.
    pub struct Tray {
        window: isize,
        closed: mpsc::Receiver<()>,
    }

    impl Tray {
        /// Pone el ícono y espera a saber si se pudo. `on_event` corre en el hilo del ícono.
        pub fn show(
            key: &str,
            texts: TrayTexts,
            on_event: impl Fn(TrayEvent) + Send + 'static,
        ) -> io::Result<Self> {
            let (ready_tx, ready) = mpsc::channel();
            let (closed_tx, closed) = mpsc::channel();
            let key = HSTRING::from(key);
            thread::Builder::new().name("tessel-tray".to_owned()).spawn(move || {
                run(&key, texts, Box::new(on_event), &ready_tx);
                let _ = closed_tx.send(());
            })?;
            let window = ready
                .recv()
                .unwrap_or_else(|_| Err(io::Error::other("el hilo del ícono se detuvo")))?;
            Ok(Self { window, closed })
        }

        /// Enseña un aviso junto al reloj, sin quitarle el foco a nadie. No espera al Explorador.
        pub fn notify(&self, title: &str, text: &str) {
            self.notifier().notify(title, text);
        }

        pub fn notifier(&self) -> Notifier {
            Notifier(self.window)
        }
    }

    /// Avisa por el ícono desde otro hilo. Si el ícono ya no está, no hace nada.
    #[derive(Clone, Copy)]
    pub struct Notifier(isize);

    impl Notifier {
        pub fn notify(self, title: &str, text: &str) {
            // Los datos no se pueden mandar a otro hilo: se arman allí.
            let (window, title, text) = (self.0, title.to_owned(), text.to_owned());
            let _ = thread::Builder::new().name("tessel-aviso".to_owned()).spawn(move || {
                let mut data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: HWND(window as _),
                    uID: ICON_ID,
                    uFlags: NIF_INFO,
                    dwInfoFlags: NIIF_WARNING,
                    ..Default::default()
                };
                copy_text(&mut data.szInfoTitle, &title);
                copy_text(&mut data.szInfo, &text);
                // SAFETY: `data` está completa y vive durante la llamada; si el ícono ya no está,
                // Windows devuelve un error.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
                }
            });
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            // SAFETY: si la ventana ya no existe, Windows devuelve un error.
            let posted = unsafe {
                PostMessageW(Some(HWND(self.window as _)), WM_RELEASE, WPARAM(0), LPARAM(0))
            };
            if posted.is_ok() {
                // Con el Explorador colgado no se espera para siempre.
                let _ = self.closed.recv_timeout(CLOSE_WAIT);
            }
        }
    }

    /// Pide que se abra a la otra copia de este programa escondida con esa clave, y espera a que lo
    /// haga: entonces quita su ícono. Verdadero si lo hizo; si no, hay que abrir esta copia.
    pub fn wake(key: &str) -> bool {
        // SAFETY: las cadenas viven durante la llamada; `answer` y `pid` son locales.
        let target = unsafe {
            let Ok(window) = FindWindowW(CLASS, &HSTRING::from(key)) else {
                return false;
            };
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            // Cualquier programa puede usar ese nombre de ventana: solo vale otra copia de este.
            if !process_list::is_same_program(pid) {
                return false;
            }
            // El usuario acaba de abrir esta copia: le cede a la otra el permiso de ponerse delante.
            let _ = AllowSetForegroundWindow(pid);
            let mut answer = 0;
            SendMessageTimeoutW(
                window,
                WM_WAKE,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                2000,
                Some(&mut answer),
            );
            if answer as isize != AWAKE {
                return false;
            }
            window
        };
        // Que recibiera el aviso no quiere decir que la ventana haya vuelto.
        let limit = Instant::now() + WAKE_WAIT;
        // SAFETY: las cadenas viven durante la llamada.
        while unsafe { FindWindowW(CLASS, &HSTRING::from(key)) }.ok() == Some(target) {
            if Instant::now() >= limit {
                // SAFETY: solo se deja un aviso. Desde aquí ya no se espera a que desaparezca el ícono.
                let _ = unsafe { PostMessageW(Some(target), WM_TAKEOVER, WPARAM(0), LPARAM(0)) };
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    }

    fn icon_data(window: HWND, state: &State) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_ICON,
            hIcon: state.icon,
            Anonymous: NOTIFYICONDATAW_0 { uVersion: NOTIFYICON_VERSION_4 },
            ..Default::default()
        };
        copy_text(&mut data.szTip, state.texts.tip);
        data
    }

    /// Copia lo que quepa y deja el cero del final.
    fn copy_text(room: &mut [u16], text: &str) {
        let last = room.len() - 1;
        for (to, from) in room[..last].iter_mut().zip(text.encode_utf16()) {
            *to = from;
        }
    }

    fn add_icon(window: HWND, state: &State) -> bool {
        let data = icon_data(window, state);
        for attempt in 0..ADD_ATTEMPTS {
            if attempt > 0 {
                thread::sleep(ADD_WAIT);
            }
            // SAFETY: `data` está completa y vive durante las llamadas. Al agotarse el tiempo de
            // espera el ícono pudo quedar puesto: entonces modificarlo funciona.
            unsafe {
                if Shell_NotifyIconW(NIM_ADD, &data).as_bool()
                    || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool()
                {
                    if Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool() {
                        return true;
                    }
                    // Sin esa versión los clics llegarían de otra forma y no se entenderían.
                    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                }
            }
        }
        false
    }

    fn show_menu(window: HWND, state: &State, at: POINT) {
        if state.menu_open.replace(true) {
            return;
        }
        // SAFETY: el menú se crea y se destruye aquí; la ventana es de este hilo.
        let chosen = unsafe {
            let chosen = CreatePopupMenu().ok().map(|menu| {
                let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, &HSTRING::from(state.texts.open));
                if let Some(close) = state.texts.close {
                    let _ = AppendMenuW(menu, MF_STRING, MENU_CLOSE, &HSTRING::from(close));
                }
                let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, &HSTRING::from(state.texts.quit));
                let _ = SetMenuDefaultItem(menu, MENU_OPEN as u32, 0);
                // Sin esto el menú no se cierra al hacer clic fuera.
                let _ = SetForegroundWindow(window);
                let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
                let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, window, None);
                let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
                let _ = DestroyMenu(menu);
                chosen.0 as usize
            });
            chosen.unwrap_or(0)
        };
        state.menu_open.set(false);
        match chosen {
            MENU_OPEN => (state.on_event)(TrayEvent::Open),
            MENU_QUIT => (state.on_event)(TrayEvent::Quit),
            MENU_CLOSE => (state.on_event)(TrayEvent::CloseCopies),
            _ => {}
        }
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: `run` guarda ahí un `State` que vive hasta que termina el ciclo de mensajes, y
        // solo este hilo lo usa. Antes de eso es nulo.
        let state = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
        let default = || unsafe { DefWindowProcW(window, message, wparam, lparam) };
        let Some(state) = state else {
            return default();
        };
        match message {
            WM_ICON => {
                match lparam.0 as u32 & 0xFFFF {
                    NIN_SELECT | NIN_KEYSELECT => (state.on_event)(TrayEvent::Open),
                    WM_CONTEXTMENU => {
                        // Las coordenadas pueden ser negativas en otra pantalla.
                        let x = i32::from(wparam.0 as u16 as i16);
                        let y = i32::from((wparam.0 >> 16) as u16 as i16);
                        show_menu(window, state, POINT { x, y });
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_WAKE => {
                (state.on_event)(TrayEvent::Wake);
                LRESULT(AWAKE)
            }
            WM_TAKEOVER => {
                (state.on_event)(TrayEvent::Takeover);
                LRESULT(0)
            }
            WM_RELEASE => {
                state.released.set(true);
                // SAFETY: la ventana es de este hilo. Sin su nombre nadie la encuentra ya, aunque el
                // Explorador tarde en quitar el ícono.
                unsafe {
                    let _ = SetWindowTextW(window, w!(""));
                    let _ = DestroyWindow(window);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                if !state.released.get() {
                    (state.on_event)(TrayEvent::Lost);
                }
                // SAFETY: la ventana y el ícono son de este hilo; termina su ciclo de mensajes.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window, state));
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ if message == state.taskbar_created => {
                if !add_icon(window, state) {
                    (state.on_event)(TrayEvent::Lost);
                }
                LRESULT(0)
            }
            _ => default(),
        }
    }

    /// El ícono del programa (recurso 1) o, si no lleva, el genérico. Lo segundo no se destruye.
    fn load_icon(module: HINSTANCE) -> (HICON, bool) {
        // SAFETY: el nombre es un número de recurso, no un puntero que se lea.
        unsafe {
            let side = GetSystemMetrics(SM_CXSMICON);
            let own = LoadImageW(
                Some(module),
                PCWSTR(std::ptr::without_provenance(1)),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            );
            match own {
                Ok(icon) => (HICON(icon.0), true),
                Err(_) => (LoadIconW(None, IDI_APPLICATION).unwrap_or_default(), false),
            }
        }
    }

    fn run(
        key: &HSTRING,
        texts: TrayTexts,
        on_event: Box<dyn Fn(TrayEvent)>,
        ready: &mpsc::Sender<io::Result<isize>>,
    ) {
        // SAFETY: todo lo que se crea aquí es de este hilo. `state` vive hasta el final, después de
        // que la ventana que lo apunta se destruya.
        unsafe {
            let module = match GetModuleHandleW(None) {
                Ok(module) => HINSTANCE(module.0),
                Err(error) => {
                    let _ = ready.send(Err(io::Error::other(error)));
                    return;
                }
            };
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: module,
                lpszClassName: CLASS,
                ..Default::default()
            };
            // Falla si ya estaba registrada, y entonces sirve la misma.
            RegisterClassW(&class);
            // No puede ser una ventana solo de mensajes: no recibiría el aviso del Explorador.
            let window = match CreateWindowExW(
                WS_EX_TOOLWINDOW,
                CLASS,
                key,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            ) {
                Ok(window) => window,
                Err(error) => {
                    let _ = ready.send(Err(io::Error::other(error)));
                    return;
                }
            };
            // Abierta como administrador, Windows no dejaría que otra copia normal le pidiera volver.
            let _ = ChangeWindowMessageFilterEx(window, WM_WAKE, MSGFLT_ALLOW, None);
            let (icon, own_icon) = load_icon(module);
            let state = Box::new(State {
                texts,
                icon,
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                menu_open: Cell::new(false),
                released: Cell::new(false),
                on_event,
            });
            // Con el programa como administrador, el aviso del Explorador se perdería.
            let _ = ChangeWindowMessageFilterEx(window, state.taskbar_created, MSGFLT_ALLOW, None);
            if add_icon(window, &state) {
                SetWindowLongPtrW(window, GWLP_USERDATA, &raw const *state as isize);
                if ready.send(Ok(window.0 as isize)).is_err() {
                    let _ = PostMessageW(Some(window), WM_RELEASE, WPARAM(0), LPARAM(0));
                }
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            } else {
                let _ = DestroyWindow(window);
                let _ = ready.send(Err(io::Error::other("el Explorador no aceptó el ícono")));
            }
            if own_icon {
                let _ = DestroyIcon(icon);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const TEXTS: TrayTexts = TrayTexts { tip: "Prueba", open: "Abrir", close: None, quit: "Salir" };

        #[test]
        fn nobody_answers_for_an_unknown_key() {
            assert!(!wake("clave-que-nadie-usa"));
        }

        #[test]
        fn another_copy_finds_the_icon_with_its_key_until_it_is_removed() {
            let key = format!("prueba-{}", std::process::id());
            let (tx, rx) = mpsc::channel();
            let Ok(tray) = Tray::show(&key, TEXTS, move |event| {
                let _ = tx.send(event);
            }) else {
                // Sin Explorador (un servicio o una sesión remota) no hay dónde ponerlo.
                eprintln!("sin barra de tareas: no se pudo probar el ícono");
                return;
            };
            assert!(!wake(&format!("{key}-otra")));
            // Recibe el aviso pero no se muestra: quien llama abre su propia ventana.
            assert!(!wake(&key));
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(TrayEvent::Wake));
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(TrayEvent::Takeover));

            // Un reinicio del Explorador lo vuelve a crear en lugar de darlo por perdido.
            let window = HWND(tray.window as _);
            unsafe {
                let restarted = RegisterWindowMessageW(w!("TaskbarCreated"));
                SendMessageW(window, restarted, Some(WPARAM(0)), Some(LPARAM(0)));
                // Clic y Enter abren; mover el ratón encima, no.
                for event in [WM_MOUSEMOVE, NIN_SELECT, NIN_KEYSELECT] {
                    SendMessageW(window, WM_ICON, Some(WPARAM(0)), Some(LPARAM(event as isize)));
                }
            }
            assert_eq!(rx.try_iter().collect::<Vec<_>>(), [TrayEvent::Open; 2]);
            // Al mostrarse suelta el ícono, y eso es lo que se espera.
            let restores = thread::spawn(move || {
                assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(TrayEvent::Wake));
                drop(tray);
                // Soltarlo no es perderlo.
                assert!(!rx.try_iter().any(|event| event == TrayEvent::Lost));
            });
            assert!(wake(&key));
            restores.join().unwrap();
            assert!(!wake(&key));
        }

        #[test]
        fn an_icon_closed_by_someone_else_is_reported_as_lost() {
            let key = format!("prueba-perdida-{}", std::process::id());
            let (tx, rx) = mpsc::channel();
            let Ok(tray) = Tray::show(&key, TEXTS, move |event| {
                let _ = tx.send(event);
            }) else {
                eprintln!("sin barra de tareas: no se pudo probar el ícono");
                return;
            };
            let window = HWND(tray.window as _);
            unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(TrayEvent::Lost));
            drop(tray);
        }
    }
}
