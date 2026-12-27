//! El visor toma el foco: va en su propio programa para no quitárselo a otras pruebas.
#![cfg(windows)]

#[test]
fn what_is_shown_reaches_the_screen_and_closing_is_noticed() {
    use tessel_win32_ffi::{capture::Window, video::{Image, Pixels, to_bgra, to_nv12}, viewer::Viewer, xinput::XInputPad};
    use windows::{Win32::{Foundation::*, UI::WindowsAndMessaging::*}, core::w};
    let mut viewer = Viewer::open("Prueba").unwrap();
    // SAFETY: solo busca la ventana que se acaba de abrir.
    let window = unsafe { FindWindowW(w!("TesselGGVisor"), None) }.unwrap();
    let mut image = Image::default();
    let data = [40u8, 80, 200, 255].repeat(320 * 180);
    to_nv12(Pixels { width: 320, height: 180, stride: 1280, data: &data }, 320, 180, &mut image);
    // La misma captura que usa quien comparte.
    let mut capture = Window::open(window.0 as isize).unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let (mut seen, mut bgra) = (Image::default(), Vec::new());
    loop {
        assert!(std::time::Instant::now() < end, "no se vio");
        viewer.show(&image);
        std::thread::sleep(std::time::Duration::from_millis(20));
        if capture.grab((1280, 720), &mut seen).unwrap() {
            to_bgra(&seen, &mut bgra);
            let middle = (seen.height / 2 * seen.width + seen.width / 2) as usize * 4;
            if bgra[middle..middle + 3].iter().zip([40u8, 80, 200]).all(|(a, b)| a.abs_diff(b) < 10) {
                break;
            }
        }
    }
    let watcher = viewer.watcher();
    assert!(!watcher.closed());
    // SAFETY: deja un mensaje en la ventana de esta prueba.
    unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    while !viewer.closed() {
        assert!(std::time::Instant::now() < end + std::time::Duration::from_secs(5), "no se cerró");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(watcher.pad(None), XInputPad::default());
}
