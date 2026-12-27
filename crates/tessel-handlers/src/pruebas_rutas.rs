//! Rutas y enlaces tramposos para las pruebas. También las usa la interfaz.

use std::{
    path::Path,
    process::{Child, Command},
    time::{Duration, Instant},
};

pub const RUTAS: &[&str] = &[
    "archivo.txt:oculto", "archivo.txt::$DATA", "archivo.txt.", "archivo.txt ",
    "partidas.", "partidas ", "datos./juego.exe", "datos /juego.exe",
    "datos:oculto/juego.exe", "datos::$DATA/juego.exe",
];

struct Hijo(Child);

impl Drop for Hijo {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn ejecutar(orden: &mut Command, segundos: u64) {
    let fin = Instant::now() + Duration::from_secs(segundos);
    let mut hijo = Hijo(orden.spawn().unwrap());
    loop {
        if let Some(estado) = hijo.0.try_wait().unwrap() {
            assert!(estado.success(), "{orden:?} terminó con {estado}");
            return;
        }
        assert!(Instant::now() < fin, "Se agotó el tiempo de {orden:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// La unión de Windows se prueba siempre, aunque no se puedan crear enlaces simbólicos.
pub fn unir(destino: &Path, enlace: &Path) {
    #[cfg(windows)]
    {
        // mklink interpreta la barra normal como el inicio de una opción.
        let rutas = [enlace, destino].map(|ruta| ruta.components().collect::<std::path::PathBuf>());
        ejecutar(Command::new("cmd").args(["/D", "/C", "mklink", "/J"]).args(rutas), 5);
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(destino, enlace).unwrap();
}

/// Falso si Windows no deja crearlo: hace falta un permiso.
#[allow(dead_code)]
pub fn enlazar(destino: &Path, enlace: &Path) -> bool {
    #[cfg(windows)]
    let resultado = if destino.is_dir() {
        std::os::windows::fs::symlink_dir(destino, enlace)
    } else {
        std::os::windows::fs::symlink_file(destino, enlace)
    };
    #[cfg(unix)]
    let resultado = std::os::unix::fs::symlink(destino, enlace);
    #[cfg(windows)]
    if resultado.as_ref().is_err_and(|e| e.raw_os_error() == Some(1314)) {
        assert!(std::env::var_os("CI").is_none(), "aquí sí se tienen que probar los enlaces");
        eprintln!("Windows no dio permiso para crear el enlace simbólico");
        return false;
    }
    resultado.unwrap();
    true
}
