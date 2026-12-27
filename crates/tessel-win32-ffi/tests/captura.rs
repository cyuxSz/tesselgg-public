//! La ventana que se captura va en su propio programa: otras pruebas miran las ventanas del suyo.
#![cfg(windows)]

use tessel_win32_ffi::{capture::{self, Window, available}, video::{Image, to_bgra}};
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
                to_bgra(&image, &mut bgra);
                let middle = (image.height / 2 * image.width + image.width / 2) as usize * 4;
                if bgra[middle..middle + 3].iter().zip([0x28, 0xC8, 0x50]).all(|(a, b)| a.abs_diff(b) < 8) {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!((image.width, image.height), (320, 240));
        // La propia no se ofrece: sería un espejo sin fin.
        assert!(capture::windows().iter().all(|other| other.id != window.0 as isize));
        DestroyWindow(window).unwrap();
        assert_eq!(capture.grab((1920, 1080), &mut image).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }
    assert!(Window::open(0).is_err());
}

/// Al cerrar una, los hilos de Windows que la servían pueden seguir un momento.
#[test]
fn many_captures_can_open_and_close() {
    // SAFETY: la ventana es de esta prueba y de este hilo.
    unsafe {
        let window = CreateWindowExW(
            WS_EX_APPWINDOW, w!("STATIC"), w!("Otra"), WS_POPUP, 500, 60, 200, 200, None, None, None, None,
        ).unwrap();
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let mut image = Image::default();
        for _ in 0..30 {
            let mut capture = Window::open(window.0 as isize).unwrap();
            let _ = InvalidateRect(Some(window), None, true);
            std::thread::sleep(Duration::from_millis(20));
            capture.grab((640, 480), &mut image).unwrap();
        }
        DestroyWindow(window).unwrap();
    }
}
