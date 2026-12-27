//! Una partida entre dos procesos por una mala red: con retraso, pausas y un corte. Las imágenes son inventadas,
//! así corre sin tarjeta gráfica; las de verdad se prueban en `partida_entre_procesos`.

mod common;
#[path = "common/repetidor.rs"]
mod repetidor;

use std::{
    fs,
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use common::{Other, address, by, join, names, signaled, until};
use repetidor::Relay;
use tessel_net::room::{End, Event, Room, Sharing, Video, Watching};
use tessel_win32_ffi::xinput::XInputPad;

const HELD: XInputPad = XInputPad { buttons: 0x1000, triggers: (0, 255), left: (-32768, 0), right: (0, 0) };
const TAP: XInputPad = XInputPad { buttons: 0x2000, triggers: (0, 0), left: (0, 0), right: (0, 0) };

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("invitado") => guest(&args[2], &args[3]),
        _ => host(),
    }
}

fn host() {
    let end = Instant::now() + Duration::from_secs(120);
    let address = address();
    let room = Room::open(address, "Ana", 4).unwrap();
    let relay = Relay::open(address, room.code());
    let (sharing, inputs) = room.share().unwrap();
    let sharing = Arc::new(sharing);
    let playing = sharing.clone();
    // Si algo falla, termina el proceso y con él este hilo.
    thread::spawn(move || play(&playing));

    let mut beto = Other::open(&["invitado", &relay.code, room.code()]);
    beto.expect_signal("lista", end);
    beto.expect_signal("visto", end);
    assert_eq!(names(room.players()), ["Ana", "Beto"]);
    // Lo que tiene pulsado llega, y se repite mientras siga así.
    for _ in 0..2 {
        assert_eq!(inputs.recv_timeout(Duration::from_secs(5)), Ok((2, Some(HELD))));
    }

    relay.cut();
    let cut = Instant::now();
    // Nadie se despide. Primero deja de mirar y suelta su mando; que un mando sin noticias se suelte antes, en
    // medio segundo, se prueba en `streaming`.
    by(cut + Duration::from_secs(20), "que se suelte su mando", || match inputs.try_recv() {
        Ok((2, None)) => Some(()),
        Ok((2, Some(pad))) => {
            assert_eq!(pad, HELD);
            None
        }
        Ok(other) => panic!("nadie más juega: {other:?}"),
        Err(_) => None,
    });
    println!("el corte se notó al jugar en {} ms", cut.elapsed().as_millis());
    by(cut + Duration::from_secs(20), "que salga de la sala", || (names(room.players()) == ["Ana"]).then_some(()));
    assert!(sharing.on() && sharing.viewers().is_empty());
    beto.expect_signal("perdido", end);

    // Vuelve a entrar en la misma sala, mira y juega.
    beto.signal("volver");
    assert_eq!(inputs.recv_timeout(Duration::from_secs(30)), Ok((2, Some(TAP))));
    beto.signal("salir");
    beto.wait(end);
    println!("la partida siguió por {address} con retraso, pausas y un corte");
}

fn now_us() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_micros() as u64
}

/// Como `streaming`: 60 imágenes por segundo de unos 8 Mb/s, completas solo cuando hacen falta, y sonido.
fn play(sharing: &Sharing) {
    let mut next = Instant::now();
    for number in 0_u64.. {
        let mut data = vec![7; 16_000];
        data[..8].copy_from_slice(&number.to_be_bytes());
        let key = sharing.key_wanted();
        sharing.video(&Video { time_us: now_us(), width: 1280, height: 720, key, data });
        let mut sound = vec![1; 3200];
        sound[..8].copy_from_slice(&number.to_be_bytes());
        sharing.sound(&sound);
        next += Duration::from_micros(16_667);
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

fn number(data: &[u8]) -> u64 {
    u64::from_be_bytes(data[..8].try_into().unwrap())
}

fn guest(bad: &str, good: &str) {
    let guest = join(bad, "Beto");
    until("la partida", || guest.sharing().then_some(()));
    let mut watching = guest.watch().unwrap();
    let pads = watching.pads();
    thread::spawn(move || {
        while pads.send(&HELD) {
            thread::sleep(Duration::from_millis(125));
        }
    });

    let (mut last, mut skipped, mut last_sound, mut sounds) = (None, 0, None, 0);
    let mut delays = Vec::new();
    while let Some(event) = watching.next() {
        match event {
            Event::Video(video) => {
                let number = number(&video.data);
                assert_eq!((video.data.len(), video.data[8..].iter().all(|byte| *byte == 7)), (16_000, true));
                match last {
                    None => assert!(video.key),
                    // Lo que falta se salta, y se sigue por una que se ve sola.
                    Some(before) if number != before + 1 => {
                        assert!(number > before && video.key, "{before} y luego {number}");
                        skipped += number - before - 1;
                    }
                    Some(_) => {}
                }
                last = Some(number);
                delays.push(now_us().saturating_sub(video.time_us) / 1000);
            }
            Event::Sound(sound) => {
                assert_eq!(sound.len(), 3200);
                assert!(last_sound.is_none_or(|before| number(&sound) > before));
                last_sound = Some(number(&sound));
                sounds += 1;
            }
        }
        if delays.len() == 150 {
            fs::write("visto", []).unwrap();
        }
    }
    // Se cortó. La sala lo nota también, por su cuenta.
    assert_eq!(until("que se note el corte", || guest.end()), End::Lost);
    assert!(delays.len() >= 150 && sounds >= 50, "{} imágenes y {sounds} sonidos", delays.len());
    // El repetidor ya tarda 40 ms: si no, no pasó por él.
    assert!(*delays.iter().min().unwrap() >= 35, "{delays:?}");
    // Si las atrasadas se acumularan, las últimas llegarían cada vez más tarde.
    let average = |some: &[u64]| some.iter().sum::<u64>() / some.len() as u64;
    let (all, late, worst) = (average(&delays), average(&delays[delays.len() - 50..]), *delays.iter().max().unwrap());
    println!("{} imágenes, {skipped} saltadas, {sounds} sonidos; retraso medio {all} ms, al final {late} ms, peor {worst} ms", delays.len());
    assert!(late < 1_500 && worst < 5_000, "se acumula retraso");
    // Las pausas del repetidor son cortas: esperarlas se ve mejor que saltar a la siguiente completa.
    assert!(skipped * 5 < delays.len() as u64, "se saltan demasiadas");
    drop((watching, guest));
    fs::write("perdido", []).unwrap();

    until("volver", || signaled("volver").then_some(()));
    let guest = join(good, "Beto");
    until("la partida otra vez", || guest.sharing().then_some(()));
    let mut watching = guest.watch().unwrap();
    assert!(first_picture(&mut watching).key);
    assert!(watching.pads().send(&TAP));
    // No cierra hasta que el mando llegó.
    while !signaled("salir") {
        first_picture(&mut watching);
    }
}

fn first_picture(watching: &mut Watching) -> Video {
    loop {
        if let Event::Video(video) = watching.next().expect("la partida sigue") {
            return video;
        }
    }
}
