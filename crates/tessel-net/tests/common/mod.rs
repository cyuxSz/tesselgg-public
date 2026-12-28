//! Ayudas para las pruebas que vuelven a abrir su propio programa. Ninguna usa todas.
#![allow(dead_code)]

use std::{
    env, fs,
    io::ErrorKind,
    net::Ipv4Addr,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use tempfile::TempDir;
use tessel_net::room::{Guest, Player, local_address};

pub fn address() -> Ipv4Addr {
    local_address().filter(|ip| !ip.is_loopback()).expect("no hay una dirección IPv4 de red para la prueba")
}

pub fn names(players: Vec<Player>) -> Vec<String> {
    players.into_iter().map(|player| player.name).collect()
}

pub fn join(code: &str, name: &str) -> Guest {
    let guest = Guest::join(code, name).unwrap();
    until("la lista", || (guest.players().len() == 2).then_some(()));
    assert_eq!(guest.seat(), 2);
    assert_eq!(names(guest.players()), ["Ana", name]);
    fs::write("lista", []).unwrap();
    guest
}

pub fn until<T>(what: &str, done: impl FnMut() -> Option<T>) -> T {
    by(Instant::now() + Duration::from_secs(30), what, done)
}

pub fn by<T>(end: Instant, what: &str, mut done: impl FnMut() -> Option<T>) -> T {
    loop {
        assert!(Instant::now() < end, "se agotó el plazo para {what}");
        if let Some(value) = done() {
            return value;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Cada proceso tiene su carpeta. Los archivos vacíos sirven de avisos sin bloquear un hilo leyendo la entrada.
pub struct Other {
    pub child: Child,
    dir: TempDir,
}

impl Other {
    pub fn open(args: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        for folder in ["datos", "local", "temporal"] {
            fs::create_dir(path.join(folder)).unwrap();
        }
        let child = Command::new(env::current_exe().unwrap())
            .args(args)
            .current_dir(path)
            .env("APPDATA", path.join("datos"))
            .env("LOCALAPPDATA", path.join("local"))
            .env("TEMP", path.join("temporal"))
            .env("TMP", path.join("temporal"))
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        Self { child, dir }
    }

    pub fn signal(&self, name: &str) {
        fs::write(self.dir.path().join(name), []).unwrap();
    }

    pub fn clear(&self, name: &str) {
        fs::remove_file(self.dir.path().join(name)).unwrap();
    }

    /// Lo último que escribió ahí, o nada.
    pub fn said(&self, name: &str) -> String {
        fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    pub fn expect_signal(&mut self, name: &str, end: Instant) {
        by(end, name, || {
            assert!(self.child.try_wait().unwrap().is_none(), "el invitado terminó antes del aviso {name}");
            self.dir.path().join(name).try_exists().unwrap().then_some(())
        });
    }

    pub fn wait(&mut self, end: Instant) {
        let status = by(end, "que termine el invitado", || self.child.try_wait().unwrap());
        assert!(status.success(), "falló el invitado ({status})");
    }
}

impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn signaled(name: &str) -> bool {
    match Path::new(name).try_exists() {
        // Así contesta Windows mientras otro proceso termina de borrarlo.
        Err(error) if error.kind() == ErrorKind::PermissionDenied => false,
        found => found.unwrap(),
    }
}
