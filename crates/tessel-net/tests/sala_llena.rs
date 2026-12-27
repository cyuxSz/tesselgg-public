//! Una sala llena por una mala red, con cada quien en su proceso: mandos que se desconectan y vuelven a media partida,
//! un lugar que cambia de dueño y un anfitrión que se cierra de golpe. Los mandos son simulados.

mod common;
#[path = "common/repetidor.rs"]
mod repetidor;

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicU16, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use common::{Other, address, by, names, signaled, until};
use repetidor::Relay;
use tessel_net::room::{End, Event, Guest, Room, RoomError, Video};
use tessel_win32_ffi::xinput::XInputPad;

/// Nadie juega desde ese lugar.
const NOBODY: u16 = u16::MAX;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("anfitrion") => host(),
        Some("invitado") => guest(&args[2], &args[3]),
        _ => play(),
    }
}

fn play() {
    let end = Instant::now() + Duration::from_secs(120);
    let mut host = Other::open(&["anfitrion"]);
    host.expect_signal("listo", end);
    let code = host.said("codigo");
    let relay = Relay::open(address(), &code);
    let enter = |name: &str, seat: &str| {
        let guest = Other::open(&["invitado", &relay.code, name]);
        by(end, name, || (guest.said("lugar") == seat).then_some(()));
        guest
    };
    // Lo que ve cada quien en la imagen: quién está y qué pulsa cada lugar.
    let all_see = |guests: &[&Other], what: &str| {
        by(end, what, || guests.iter().all(|guest| guest.said("ve") == what).then_some(()));
    };

    let (beto, caro, mut dani) = (enter("Beto", "2"), enter("Caro", "3"), enter("Dani", "4"));
    all_see(&[&beto, &caro, &dani], "Ana Beto Caro Dani: 4 8 16");
    assert_eq!(Guest::join(&code, "Eva").err(), Some(RoomError::Full));

    // Un mando se desconecta y vuelve: conserva su lugar y los demás siguen igual.
    caro.signal("sin mando");
    all_see(&[&beto, &caro, &dani], "Ana Beto Caro Dani: 4 0 16");
    caro.clear("sin mando");
    all_see(&[&beto, &caro, &dani], "Ana Beto Caro Dani: 4 8 16");

    // Quien sale suelta su mando, y su lugar es del siguiente.
    dani.signal("salir");
    dani.wait(end);
    all_see(&[&beto, &caro], "Ana Beto Caro: 4 8 nadie");
    let eva = enter("Eva", "4");
    all_see(&[&beto, &caro, &eva], "Ana Beto Caro Eva: 4 8 16");

    // El anfitrión se cierra sin despedirse: todos lo notan y nadie se queda esperando.
    host.child.kill().unwrap();
    let killed = Instant::now();
    for mut guest in [beto, caro, eva] {
        guest.wait(killed + Duration::from_secs(20));
    }
    println!("tres invitados notaron el cierre del anfitrión en {} ms", killed.elapsed().as_millis());
    assert_eq!(Guest::join(&code, "Beto").err(), Some(RoomError::Unreachable));
}

/// Enseña en cada imagen lo que pulsa cada lugar.
fn host() {
    let room = Room::open(address(), "Ana", 4).unwrap();
    let (sharing, inputs) = room.share().unwrap();
    fs::write("codigo", room.code()).unwrap();
    fs::write("listo", []).unwrap();
    let mut held = [NOBODY; 3];
    let mut next = Instant::now();
    loop {
        while let Ok((seat, pad)) = inputs.try_recv() {
            held[usize::from(seat) - 2] = pad.map_or(NOBODY, |pad| pad.buttons);
        }
        let mut data = vec![7; 16_000];
        for (place, buttons) in data.chunks_mut(2).zip(held) {
            place.copy_from_slice(&buttons.to_be_bytes());
        }
        let key = sharing.key_wanted();
        sharing.video(&Video { time_us: 0, width: 1280, height: 720, key, data });
        next += Duration::from_micros(16_667);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn guest(code: &str, name: &str) {
    let guest = Guest::join(code, name).unwrap();
    fs::write("lugar", guest.seat().to_string()).unwrap();
    until("la partida", || guest.sharing().then_some(()));
    let mut watching = guest.watch().unwrap();
    let own = 1 << guest.seat();
    let held = Arc::new(AtomicU16::new(own));
    let (pads, pressed) = (watching.pads(), held.clone());
    thread::spawn(move || {
        while pads.send(&XInputPad { buttons: pressed.load(Ordering::SeqCst), ..Default::default() }) {
            thread::sleep(Duration::from_millis(50));
        }
    });
    let mut before = String::new();
    while let Some(event) = watching.next() {
        let Event::Video(video) = event else { continue };
        let places = video.data.chunks(2).take(3).map(|place| match u16::from_be_bytes([place[0], place[1]]) {
            NOBODY => "nadie".to_owned(),
            buttons => buttons.to_string(),
        });
        let now = format!("{}: {}", names(guest.players()).join(" "), places.collect::<Vec<_>>().join(" "));
        if now != before {
            fs::write("ve", &now).unwrap();
            before = now;
        }
        // Un mando desconectado se lee como uno sin nada pulsado.
        held.store(if signaled("sin mando") { 0 } else { own }, Ordering::SeqCst);
        if signaled("salir") {
            return;
        }
    }
    assert_eq!(until("que se note el cierre", || guest.end()), End::Lost);
}
