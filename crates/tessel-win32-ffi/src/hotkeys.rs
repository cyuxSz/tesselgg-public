//! El atajo que cierra todas las copias del juego. Funciona aunque el foco lo tenga una de ellas.

/// Como se le dice al usuario.
pub const CLOSE_COPIES: &str = "Ctrl+Shift+F4";

#[cfg(windows)]
pub use native::Hotkey;

#[cfg(not(windows))]
pub struct Hotkey;

#[cfg(not(windows))]
impl Hotkey {
    pub fn close_copies(_on_press: impl Fn() + Send + 'static) -> Option<Self> {
        None
    }
}

#[cfg(windows)]
mod native {
    use std::{sync::mpsc, thread};

    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_F4,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, KillTimer, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetTimer, WM_HOTKEY,
        WM_QUIT, WM_TIMER,
    };

    const ID: i32 = 1;
    /// Cada cuánto se vuelve a pedir si lo tiene otro programa.
    const RETRY_MS: u32 = 1000;

    /// El atajo, mientras viva.
    pub struct Hotkey {
        thread: u32,
    }

    impl Hotkey {
        /// `on_press` corre en el hilo del atajo. Si ahora lo tiene otro programa, se queda esperándolo:
        /// así pasa de la app a su vigilante.
        pub fn close_copies(on_press: impl Fn() + Send + 'static) -> Option<Self> {
            let (tx, rx) = mpsc::channel();
            thread::Builder::new()
                .name("tessel-atajo".to_owned())
                .spawn(move || {
                    let mut message = MSG::default();
                    // SAFETY: `message` es local. Esta llamada crea la cola del hilo: antes, los avisos se
                    // perderían.
                    let id = unsafe {
                        let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                        GetCurrentThreadId()
                    };
                    if tx.send(id).is_ok() {
                        listen(&on_press);
                    }
                })
                .ok()?;
            rx.recv().ok().map(|thread| Self { thread })
        }
    }

    impl Drop for Hotkey {
        fn drop(&mut self) {
            // SAFETY: el hilo solo termina con este aviso, así que su número sigue siendo suyo.
            let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
    }

    fn register() -> bool {
        // SAFETY: sin ventana, el atajo es de este hilo y sus avisos llegan a su cola.
        unsafe { RegisterHotKey(None, ID, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(VK_F4.0)) }.is_ok()
    }

    fn listen(on_press: &impl Fn()) {
        let mut ours = register();
        let mut message = MSG::default();
        // SAFETY: el temporizador, el atajo y la cola son de este hilo, y `message` es local.
        unsafe {
            let timer = if ours { 0 } else { SetTimer(None, 0, RETRY_MS, None) };
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                match message.message {
                    WM_HOTKEY => on_press(),
                    WM_TIMER if !ours => {
                        ours = register();
                        if ours {
                            let _ = KillTimer(None, timer);
                        }
                    }
                    _ => {}
                }
            }
            if ours {
                let _ = UnregisterHotKey(None, ID);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::Duration;

        #[test]
        fn it_answers_until_it_is_dropped() {
            let (tx, rx) = mpsc::channel();
            let hotkey = Hotkey::close_copies(move || tx.send(()).unwrap()).unwrap();
            // SAFETY: solo se deja un aviso en la cola de ese hilo.
            unsafe { PostThreadMessageW(hotkey.thread, WM_HOTKEY, WPARAM(ID as usize), LPARAM(0)) }.unwrap();
            assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Ok(()));
            drop(hotkey);
            // Al terminar el hilo se suelta `tx`.
            assert_eq!(rx.recv_timeout(Duration::from_secs(10)), Err(mpsc::RecvTimeoutError::Disconnected));
        }
    }
}
