//! Una sola ventana por carpeta de datos: la segunda copia del programa encuentra la primera, la trae delante y se
//! cierra. No deja hilos ni mensajes pendientes: la ventana lleva una marca y quien la busca hace todo.

/// Qué pasó al buscar la ventana de otra copia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// Ya está delante, o Windows avisa de ella en la barra de tareas.
    Yes,
    /// No hay ninguna con esa clave.
    Missing,
    /// La hay, pero no se ve.
    Hidden,
    /// No contesta, o es de otro programa.
    Unusable,
}

#[cfg(windows)]
mod native {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};

    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{BOOL, HSTRING};

    use super::Raised;
    use crate::process_list;

    /// Mientras exista, esta copia es la que usa esos datos. Windows lo suelta si el programa se cae.
    pub struct Claim(#[allow(dead_code)] OwnedHandle);

    /// `None` si otra copia ya la tiene, aunque todavía no haya abierto su ventana.
    pub fn claim(key: &str) -> Option<Claim> {
        // SAFETY: el nombre vive durante la llamada; el identificador es nuevo y lo cierra `OwnedHandle`.
        unsafe {
            let handle = CreateMutexW(None, false, &HSTRING::from(format!("Local\\TesselGG-{key}"))).ok()?;
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let handle = OwnedHandle::from_raw_handle(handle.0);
            (!taken).then_some(Claim(handle))
        }
    }

    fn property(key: &str) -> HSTRING {
        HSTRING::from(format!("TesselGG.{key}"))
    }

    /// Marca la ventana para que otra copia la encuentre.
    pub fn mark(window: isize, key: &str) -> bool {
        // SAFETY: el nombre vive durante la llamada; el valor es un número, no un puntero.
        unsafe { SetPropW(HWND(window as _), &property(key), Some(HANDLE(std::ptr::without_provenance_mut(1)))) }.is_ok()
    }

    struct Search {
        name: HSTRING,
        found: Option<HWND>,
    }

    unsafe extern "system" fn consider(window: HWND, search: LPARAM) -> BOOL {
        // SAFETY: `search` es el de `raise`, vivo durante toda la enumeración.
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            if !GetPropW(window, &search.name).is_invalid() {
                search.found = Some(window);
            }
            search.found.is_none().into()
        }
    }

    /// Trae delante la ventana de otra copia. Quien llama es el programa que el usuario acaba de abrir: Windows
    /// solo a él le deja hacerlo.
    pub fn raise(key: &str) -> Raised {
        let mut search = Search { name: property(key), found: None };
        // SAFETY: `consider` solo usa `search` mientras dura la llamada; lo demás consulta o mueve una ventana.
        unsafe {
            // Al encontrarla se detiene, y Windows lo cuenta como un error.
            let _ = EnumWindows(Some(consider), LPARAM(&raw mut search as isize));
            let Some(window) = search.found else { return Raised::Missing };
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            // Cualquier programa puede poner esa marca: solo vale otra copia de este.
            let own = process_list::path(std::process::id());
            if own.is_none() || process_list::path(pid) != own || IsHungAppWindow(window).as_bool() {
                return Raised::Unusable;
            }
            if !IsWindowVisible(window).as_bool() {
                return Raised::Hidden;
            }
            let _ = AllowSetForegroundWindow(pid);
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
            Raised::Yes
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{sync::mpsc, thread, time::{Duration, Instant}};

        use super::*;
        use windows::Win32::Foundation::WPARAM;
        use windows::core::w;

        #[test]
        fn only_one_copy_holds_each_key() {
            let key = format!("prueba-{}", std::process::id());
            let first = claim(&key).unwrap();
            assert!(claim(&key).is_none());
            assert!(claim(&format!("{key}-otra")).is_some());
            drop(first);
            assert!(claim(&key).is_some());
        }

        #[test]
        fn a_marked_window_is_found_and_restored() {
            let _turn = crate::foreground_turn();
            let key = format!("prueba-ventana-{}", std::process::id());
            assert_eq!(raise(&key), Raised::Missing);
            let (tx, rx) = mpsc::channel();
            let name = key.clone();
            // Con sus propios mensajes, como la ventana de otro programa.
            let owner = thread::spawn(move || unsafe {
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(), w!("STATIC"), w!("Prueba"), WS_OVERLAPPEDWINDOW,
                    40, 50, 300, 200, None, None, None, None,
                )
                .unwrap();
                assert!(mark(window.0 as isize, &name));
                tx.send(window.0 as isize).unwrap();
                let mut message = MSG::default();
                while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                    if message.message == WM_APP {
                        let _ = ShowWindow(window, SHOW_WINDOW_CMD(message.wParam.0 as i32));
                    } else {
                        DispatchMessageW(&message);
                    }
                }
                DestroyWindow(window).unwrap();
            });
            let window = HWND(rx.recv().unwrap() as _);
            let show = |how: SHOW_WINDOW_CMD| unsafe {
                PostMessageW(Some(window), WM_APP, WPARAM(how.0 as usize), LPARAM(0)).unwrap();
            };
            let until = |what: &str, done: &dyn Fn() -> bool| {
                let end = Instant::now() + Duration::from_secs(20);
                while !done() {
                    assert!(Instant::now() < end, "no pasó: {what}");
                    thread::sleep(Duration::from_millis(10));
                }
            };
            assert_eq!(raise(&key), Raised::Hidden);
            // A la vista antes de minimizarla: a una escondida Windows a veces la minimiza sin mostrarla.
            show(SW_SHOWNOACTIVATE);
            show(SW_SHOWMINNOACTIVE);
            until("se minimiza", &|| unsafe { IsWindowVisible(window).as_bool() && IsIconic(window).as_bool() });
            assert_eq!(raise(&format!("{key}-otra")), Raised::Missing);
            assert_eq!(raise(&key), Raised::Yes);
            until("se restaura", &|| unsafe { !IsIconic(window).as_bool() });
            unsafe { PostMessageW(Some(window), WM_QUIT, WPARAM(0), LPARAM(0)) }.unwrap();
            owner.join().unwrap();
            assert_eq!(raise(&key), Raised::Missing);
        }
    }
}

#[cfg(windows)]
pub use native::{Claim, claim, mark, raise};

#[cfg(not(windows))]
mod other {
    use super::Raised;

    pub struct Claim;

    pub fn claim(_key: &str) -> Option<Claim> {
        Some(Claim)
    }
    pub fn mark(_window: isize, _key: &str) -> bool {
        false
    }
    pub fn raise(_key: &str) -> Raised {
        Raised::Missing
    }
}
#[cfg(not(windows))]
pub use other::*;
