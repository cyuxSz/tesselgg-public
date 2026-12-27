//! Un handler de principio a fin por el mismo camino que usa la aplicación: se aplica, se abren dos copias
//! con ventana, cada una va a su zona, se cierran y se deshace.

use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicU64},
    time::{Duration, Instant},
};

use tessel_core::scanners::GameSource;
use tessel_handlers::{
    apply::{applied, apply, plan, undo},
    format::Handler,
};

use super::{BackendCommand, BackendEvent, Reparto, run_launch_command};
use crate::{handlers::Carpetas, segundo_plano::Estado};

const HANDLER: &str = r#"formato = 1
id = "partida-de-prueba"
version = "1.0.0"
autor = "TesselGG"
licencia = "CC0-1.0"
permisos = ["opciones", "cambiar-archivos", "crear-archivos"]
argumentos = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "partida.ps1", "{jugador}", "{jugadores}"]

[nombre]
en = "Test match"
es = "Partida de prueba"

[juego]
programa = "juego.exe"
jugadores = [2, 4]

[[archivo]]
accion = "cambiar"
ruta = "config/red.cfg"
buscar = "max_jugadores 1"
poner = "max_jugadores {jugadores}"

[[archivo]]
accion = "crear"
ruta = "config/tessel.txt"
texto = "mesa={jugadores}"
"#;

/// El juego: apunta con qué se abrió y qué leyó, enseña una ventana y se cierra cuando se le pide. Si la
/// prueba se corta, se cierra solo.
const GAME: &str = r#"param($jugador, $jugadores)
$red = (Get-Content config/red.cfg -Raw).Trim()
$mesa = (Get-Content config/tessel.txt -Raw).Trim()
Set-Content "copia$jugador.txt" "$jugador/$jugadores $red $mesa"
Add-Type -AssemblyName System.Windows.Forms
$ventana = New-Object Windows.Forms.Form
$ventana.ShowInTaskbar = $false
$fin = (Get-Date).AddSeconds(100)
$reloj = New-Object Windows.Forms.Timer
$reloj.Interval = 200
$reloj.Add_Tick({ if ((Test-Path cerrar.txt) -or (Get-Date) -gt $fin) { $ventana.Close() } })
$reloj.Start()
[Windows.Forms.Application]::Run($ventana)
"#;

const NET: &str = "max_jugadores 1\n";

fn wait_for(rx: &flume::Receiver<BackendEvent>, what: &str, mut found: impl FnMut(BackendEvent) -> bool) {
    let end = Instant::now() + Duration::from_secs(90);
    while let Ok(event) = rx.recv_deadline(end) {
        if found(event) {
            return;
        }
    }
    panic!("no llegó: {what}");
}

fn text(game: &Path, path: &str) -> String {
    fs::read_to_string(game.join(path)).unwrap_or_default().trim().to_owned()
}

#[test]
fn a_handler_goes_from_applied_to_two_windows_and_back() {
    let dir = tempfile::tempdir().unwrap();
    let (game, data) = (dir.path().join("Mi juego"), dir.path().join("datos"));
    fs::create_dir_all(game.join("config")).unwrap();
    let system = std::env::var_os("SystemRoot").unwrap();
    let shell = Path::new(&system).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let exe = game.join("juego.exe");
    fs::copy(shell, &exe).unwrap();
    fs::write(game.join("partida.ps1"), GAME).unwrap();
    fs::write(game.join("config/red.cfg"), NET).unwrap();

    let store = Carpetas::en(&data).respaldos;
    let handler = Handler::parse(HANDLER).unwrap();
    apply(&plan(&handler, &game, 2).unwrap(), &store).unwrap();

    let (tx, rx) = flume::unbounded();
    let launch = BackendCommand::LaunchGame {
        turno: 1,
        game_id: "prueba".into(),
        title: "Mi juego".into(),
        source: GameSource::LocalCustom,
        install_dir: Some(game.clone()),
        exe_path: Some(exe),
        steam_app_id: None,
        store_id: String::new(),
        reparto: Some(Reparto { jugadores: 2, carpeta: Some(data) }),
    };
    assert!(run_launch_command(launch, &tx, &Arc::new(AtomicU64::new(0))).is_none());
    drop(tx);
    wait_for(&rx, "el resultado de abrirlo", |event| match event {
        BackendEvent::LaunchResult { ok, message, .. } => {
            assert!(ok, "{message}");
            true
        }
        _ => false,
    });

    // Las dos cosas llegan de hilos distintos, en cualquier orden.
    let (mut placed, mut playing) = (false, false);
    wait_for(&rx, "las dos ventanas en su zona y el juego abierto", |event| {
        match event {
            BackendEvent::Acomodo { bien, .. } => placed = bien,
            BackendEvent::Partida { estado, .. } => playing = estado == Estado::Jugando,
            _ => {}
        }
        placed && playing
    });
    for player in 1..=2 {
        assert_eq!(text(&game, &format!("copia{player}.txt")), format!("{player}/2 max_jugadores 2 mesa=2"));
    }

    fs::write(game.join("cerrar.txt"), "").unwrap();
    wait_for(&rx, "el final del juego", |event| {
        matches!(event, BackendEvent::Partida { estado: Estado::Terminado, .. })
    });
    assert_eq!(undo(&game, &store, false), Ok(vec![]));
    assert_eq!(fs::read_to_string(game.join("config/red.cfg")).unwrap(), NET);
    assert!(!game.join("config/tessel.txt").exists());
    assert_eq!(applied(&game, &store), Ok(None));
}
