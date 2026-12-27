//! Una sala entre dos procesos de verdad: este programa se abre otra vez a sí mismo como invitado.

mod common;

use std::time::{Duration, Instant};

use common::{Other, address, by, join, names, signaled, until};
use tessel_net::room::{End, Room};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "invitado") {
        return guest(&args[2], &args[3]);
    }
    let end = Instant::now() + Duration::from_secs(60);
    let address = address();
    let room = Room::open(address, "Ana", 4).unwrap();
    let enter = |name: &str| {
        let mut other = Other::open(&["invitado", room.code(), name]);
        other.expect_signal("lista", end);
        assert_eq!(names(room.players()), ["Ana", name]);
        other
    };

    // Entra, ve quién está y sale cuando quiere.
    let mut beto = enter("Beto");
    beto.signal("salir");
    beto.wait(end);
    by(end, "que Beto salga", || (names(room.players()) == ["Ana"]).then_some(()));

    // Su proceso se corta sin despedirse: la sala se entera.
    let mut caro = enter("Caro");
    caro.child.kill().unwrap();
    drop(caro);
    by(end, "que se note la pérdida de Caro", || (names(room.players()) == ["Ana"]).then_some(()));

    // Se cierra la sala: el invitado lo sabe y termina.
    let mut dani = enter("Dani");
    drop(room);
    dani.wait(end);
    println!("Dos procesos entraron, se vieron y salieron por {address}");
}

fn guest(code: &str, name: &str) {
    let guest = join(code, name);
    until("salir o perder la sala", || (signaled("salir") || guest.end().is_some()).then_some(()));
    match name {
        "Beto" => assert_eq!(guest.end(), None),
        "Dani" => assert_eq!(guest.end(), Some(End::Closed)),
        _ => panic!("Caro debería seguir en la sala"),
    }
}
