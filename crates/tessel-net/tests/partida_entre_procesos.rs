//! Una partida de un proceso a otro, como entre dos equipos: un «juego» pinta su ventana, este programa la
//! comparte y un invitado la ve en la suya. Se mira la ventana del invitado para saber qué llegó y cuándo.

#[cfg(not(windows))]
fn main() {
    println!("solo en Windows");
}

#[cfg(windows)]
mod common;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("juego") => windows::game(),
        Some("invitado") => windows::guest(&args[2]),
        _ => windows::host(),
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        io::Write,
        process::{Child, Command, Stdio},
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use tessel_net::{
        room::{Guest, Room},
        streaming::{Broadcast, Control, Quality, StreamError, View},
    };
    use tessel_win32_ffi::{
        capture::{self, Shareable, Window},
        video::{Image, Pixels, to_bgra, to_nv12},
        viewer::Viewer,
    };

    const COLORS: [[u8; 3]; 2] = [[200, 60, 30], [40, 90, 210]];

    /// Cambia de color con cada línea.
    pub fn game() {
        let mut window = Viewer::open("Juego de prueba").unwrap();
        let (tx, next) = mpsc::channel();
        thread::spawn(move || while std::io::stdin().read_line(&mut String::new()).is_ok_and(|read| read > 0) && tx.send(()).is_ok() {});
        let (mut turn, mut image) = (0, Image::default());
        while !window.closed() {
            if next.try_recv().is_ok() {
                turn += 1;
            }
            let [b, g, r] = COLORS[turn % 2];
            let data = [b, g, r, 255].repeat(640 * 360);
            to_nv12(Pixels { width: 640, height: 360, stride: 640 * 4, data: &data }, 640, 360, &mut image);
            window.show(&image);
            thread::sleep(Duration::from_millis(8));
        }
    }

    pub fn guest(code: &str) {
        let guest = Guest::join(code, "Beto").unwrap();
        until("hay partida", || guest.sharing().then_some(()));
        let view = View::open(&guest, "Partida de prueba", Control::Keyboard).unwrap();
        until("termina", || view.ended().then_some(()));
        println!("vio {} imágenes", view.pictures());
    }

    pub fn host() {
        let mut game = open(&["juego"]);
        let window = window_of(&game);
        let room = Room::open(crate::common::address(), "Ana", 4).unwrap();
        let broadcast = match Broadcast::start(&room, &window, Quality::Smooth) {
            Err(StreamError::NotSupported) => return println!("este Windows no sabe capturar ventanas"),
            other => other.unwrap(),
        };
        let mut beto = open(&["invitado", room.code()]);
        let mut seen = Window::open(window_of(&beto).id).unwrap();
        until("Beto mira", || (broadcast.status().viewers == [2]).then_some(()));
        sees(&mut seen, COLORS[0]);

        // Desde que se le pide al juego hasta que está en la ventana del invitado, con las dos capturas.
        let mut delays: Vec<_> = (1..=20)
            .map(|turn| {
                let asked = Instant::now();
                game.0.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
                sees(&mut seen, COLORS[turn % 2]);
                asked.elapsed().as_millis()
            })
            .collect();
        delays.sort();
        println!("retraso total: mitad {} ms, peor {} ms", delays[10], delays[19]);
        assert_eq!(broadcast.status().end, None);

        // El juego se cierra: se dice y el invitado termina solo.
        drop(game);
        let end = until("se nota que el juego se cerró", || broadcast.status().end);
        assert_eq!(end, StreamError::NoWindow);
        drop(broadcast);
        assert!(until("Beto termina", || beto.0.try_wait().unwrap()).success());
        assert_eq!(room.players().len(), 1);
    }

    fn sees(window: &mut Window, color: [u8; 3]) {
        let (mut image, mut bgra) = (Image::default(), Vec::new());
        until("el color", || {
            if !window.grab((640, 360), &mut image).unwrap() {
                return None;
            }
            to_bgra(&image, &mut bgra);
            let middle = (image.height / 2 * image.width + image.width / 2) as usize * 4;
            bgra[middle..middle + 3].iter().zip(color).all(|(a, b)| a.abs_diff(b) < 16).then_some(())
        });
    }

    fn window_of(child: &Other) -> Shareable {
        until("su ventana", || capture::windows().into_iter().find(|window| window.pid == child.0.id() && window.title.contains("prueba")))
    }

    /// Si la prueba falla, no deja procesos.
    struct Other(Child);

    impl Drop for Other {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn open(args: &[&str]) -> Other {
        Other(Command::new(std::env::current_exe().unwrap()).args(args).stdin(Stdio::piped()).spawn().unwrap())
    }

    fn until<T>(what: &str, mut done: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(value) = done() {
                return value;
            }
            assert!(Instant::now() < end, "no pasó: {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }
}
