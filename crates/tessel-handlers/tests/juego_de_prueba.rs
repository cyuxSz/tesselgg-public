//! De principio a fin con un juego propio: este mismo programa, copiado a una carpeta como `juego.exe`.
//! Al abrirlo lee su configuración y dice con qué arrancó.

use std::{fs, path::Path, process::Command};

use tessel_handlers::{
    apply::{applied, apply, launch_options, plan, undo},
    format::{Handler, Seat},
};

fn main() {
    let exe = std::env::current_exe().unwrap();
    if exe.file_name().is_some_and(|name| name == "juego.exe") {
        play(exe.parent().unwrap().parent().unwrap());
    } else {
        a_game_opens_with_the_handler_and_goes_back_to_normal(&exe);
    }
}

/// Lo que haría un juego de verdad.
fn play(folder: &Path) {
    let read = |path: &str| fs::read_to_string(folder.join(path)).unwrap_or_default();
    let line = |text: &str, start: &str| {
        text.lines().find_map(|line| line.strip_prefix(start)).unwrap_or("-").trim().to_owned()
    };
    println!(
        "completa {} caben {} mesa {} opciones {}",
        line(&read("config/video.ini"), "PantallaCompleta="),
        line(&read("config/red.cfg"), "max_jugadores"),
        line(&read("config/tessel.txt"), "jugadores="),
        std::env::args().skip(1).collect::<Vec<_>>().join(" "),
    );
}

fn a_game_opens_with_the_handler_and_goes_back_to_normal(exe: &Path) {
    let dir = tempfile::tempdir().unwrap();
    let (game, store) = (dir.path().join("Mi juego"), dir.path().join("respaldos"));
    for folder in ["bin", "config"] {
        fs::create_dir_all(game.join(folder)).unwrap();
    }
    fs::copy(exe, game.join("bin/juego.exe")).unwrap();
    fs::write(game.join("config/video.ini"), "[Video]\nPantallaCompleta=1\n").unwrap();
    fs::write(game.join("config/red.cfg"), "max_jugadores 1\n").unwrap();

    let handler = Handler::parse(include_str!("../ejemplos/configuracion-local.toml")).unwrap();
    let open = |arguments: &[String]| {
        let out = Command::new(game.join(handler.program())).args(arguments).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let normal = "completa 1 caben 1 mesa - opciones";
    assert_eq!(open(&[]), normal);

    apply(&plan(&handler, &game, 2).unwrap(), &store).unwrap();
    let launch = launch_options(&game, &store, &game.join(handler.program()), 2).unwrap().unwrap();
    for player in 1..=2 {
        let seat = Seat { player, players: 2, width: 960, height: 1080, x: 0, y: 0 };
        assert_eq!(
            open(&launch.arguments(&seat)),
            format!("completa 0 caben 2 mesa 2 opciones -player={player}")
        );
    }
    assert!(applied(&game, &store).unwrap().is_some());

    assert!(undo(&game, &store, false).unwrap().is_empty());
    assert_eq!(open(&[]), normal);
    assert!(applied(&game, &store).unwrap().is_none());
    println!("El juego de prueba abrió con el handler y volvió a como estaba");
}
