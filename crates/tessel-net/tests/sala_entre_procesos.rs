//! Una sala entre dos procesos de verdad: este programa se abre otra vez a sí mismo como invitado.

use std::{
    io::{BufRead, BufReader, Write},
    net::Ipv4Addr,
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use tessel_net::room::{End, Guest, Room, local_address};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "invitado") {
        return guest(&args[2], &args[3]);
    }
    // La de la red si hay, como la usaría alguien. No sale de este equipo.
    let address = local_address().unwrap_or(Ipv4Addr::LOCALHOST);
    let room = Room::open(address, "Ana", 4).unwrap();
    let names = || room.players().into_iter().map(|player| player.name).collect::<Vec<_>>();

    // Entra, ve quién está y sale cuando quiere.
    let mut beto = open(room.code(), "Beto");
    assert_eq!(beto.line(), "2: Ana, Beto");
    assert_eq!(names(), ["Ana", "Beto"]);
    beto.0.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(beto.0.wait().unwrap().success());
    until("Beto sale", || names() == ["Ana"]);

    // Su proceso se corta sin despedirse: la sala se entera.
    let mut caro = open(room.code(), "Caro");
    assert_eq!(caro.line(), "2: Ana, Caro");
    caro.0.kill().unwrap();
    until("Caro se pierde", || names() == ["Ana"]);

    // Se cierra la sala: el invitado lo sabe y termina.
    let mut dani = open(room.code(), "Dani");
    assert_eq!(dani.line(), "2: Ana, Dani");
    drop(room);
    assert_eq!(dani.line(), "cerrada");
    assert!(dani.0.wait().unwrap().success());
    println!("Dos procesos entraron, se vieron y salieron por {address}");
}

fn guest(code: &str, name: &str) {
    let guest = Guest::join(code, name).unwrap();
    until("la lista", || guest.players().len() == 2);
    let names: Vec<_> = guest.players().into_iter().map(|player| player.name).collect();
    println!("{}: {}", guest.seat(), names.join(", "));
    let (tx, leave) = mpsc::channel();
    thread::spawn(move || {
        let _ = std::io::stdin().read_line(&mut String::new());
        let _ = tx.send(());
    });
    until("irse o que se cierre", || leave.try_recv().is_ok() || guest.end().is_some());
    if guest.end() == Some(End::Closed) {
        println!("cerrada");
    }
}

/// Si la prueba falla, no deja procesos.
struct Other(Child, BufReader<ChildStdout>);

impl Other {
    fn line(&mut self) -> String {
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        line.trim().to_owned()
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn open(code: &str, name: &str) -> Other {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["invitado", code, name])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    Other(child, out)
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "no pasó: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}
