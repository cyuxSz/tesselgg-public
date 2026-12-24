//! El hilo que mira si el juego sigue abierto. Solo mira: no abre ni toca el proceso del juego,
//! salvo el identificador del que lanzó la propia app.

use std::{
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use tessel_core::store_paths::{self, Destination};
use tessel_win32_ffi::{
    process_list::{self, ProcessTable},
    registry::{self, Hive},
};

use super::partida::{Estado, Familia, Partida, Vista, vista_de_steam};

/// Nunca más de una mirada por segundo.
const CADA: Duration = Duration::from_secs(1);
/// Con el juego en marcha basta con menos.
const CADA_JUGANDO: Duration = Duration::from_secs(2);

/// Cómo se sabe si un juego está abierto.
pub struct Seguimiento {
    hijo: Option<Child>,
    /// Sin programa propio ni carpeta no hay procesos que mirar.
    familia: Familia,
    tabla: ProcessTable,
    steam: Option<u32>,
}

impl Seguimiento {
    /// Se prepara antes de lanzar, para distinguir lo que ya estaba abierto. `por_programa` dice si se
    /// va a abrir un programa o a pedirle el juego a la tienda.
    pub fn preparar(carpeta: Option<&Path>, steam: Option<u32>, por_programa: bool) -> Self {
        // De un juego que abre Steam ya informa Steam.
        let carpeta = carpeta.filter(|_| por_programa || steam.is_none()).and_then(carpeta_local);
        let mut tabla = ProcessTable::default();
        let familia = if por_programa || carpeta.is_some() {
            Familia::new(carpeta, tabla.refresh())
        } else {
            Familia::default()
        };
        Self { hijo: None, familia, tabla, steam }
    }

    pub fn con_hijo(mut self, hijo: Option<Child>) -> Self {
        if let Some(hijo) = &hijo {
            // Mientras se sujeta, su número no puede ser de otro, aunque ya se haya cerrado.
            self.familia.registrar(hijo.id(), process_list::started(hijo.id()));
        }
        self.hijo = hijo;
        self
    }

    fn mirar(&mut self, por_programa: bool) -> Vista {
        let steam = self.steam.map(leer_steam);
        if steam == Some(Vista::Corre) {
            return Vista::Corre;
        }
        if !por_programa && !self.familia.tiene_carpeta() {
            return steam.unwrap_or(Vista::NoSeSabe);
        }
        // Si no se puede preguntar por él, se suelta y queda lo que diga la lista de procesos.
        if self.hijo.as_mut().is_some_and(|hijo| !matches!(hijo.try_wait(), Ok(None))) {
            self.hijo = None;
        }
        let propio = self.hijo.as_ref().map(Child::id);
        self.familia.mirar(propio, self.tabla.refresh(), process_list::now())
    }
}

fn carpeta_local(carpeta: &Path) -> Option<PathBuf> {
    match store_paths::destination(carpeta) {
        Destination::Local(real) => Some(real),
        Destination::Network | Destination::Unknown => None,
    }
}

fn leer_steam(app_id: u32) -> Vista {
    const STEAM: &str = r"Software\Valve\Steam";
    let leer = |clave: &str, valor| registry::read_u32(Hive::CurrentUser, clave, valor);
    let abierto = leer(&format!(r"{STEAM}\ActiveProcess"), "pid").and_then(process_list::is_running);
    let este = leer(&format!(r"{STEAM}\Apps\{app_id}"), "Running").map(|corre| corre != 0);
    let actual = leer(STEAM, "RunningAppID").map(|actual| actual == app_id);
    vista_de_steam(abierto, este.max(actual))
}

/// Mira hasta que el juego termina, no empieza, o se lanza otro (`vigente` deja de ser `turno`).
/// `avisar` recibe solo los cambios y devuelve falso si ya nadie escucha.
pub fn vigilar(
    mut seguimiento: Seguimiento,
    turno: u64,
    vigente: Arc<AtomicU64>,
    avisar: impl Fn(Estado) -> bool + Send + 'static,
) {
    let por_programa = seguimiento.hijo.is_some();
    // Si no arranca, la app sigue como si no se supiera nada: la ventana no se esconde.
    let _ = thread::Builder::new().name("tessel-partida".to_owned()).spawn(move || {
        seguir(
            move || seguimiento.mirar(por_programa),
            || vigente.load(Ordering::SeqCst) == turno,
            Instant::now,
            thread::sleep,
            avisar,
        );
    });
}

fn seguir(
    mut mirar: impl FnMut() -> Vista,
    sigue_vigente: impl Fn() -> bool,
    ahora: impl Fn() -> Instant,
    mut dormir: impl FnMut(Duration),
    avisar: impl Fn(Estado) -> bool,
) {
    let mut partida = Partida::new(ahora());
    while sigue_vigente() {
        let vista = mirar();
        if let Some(estado) = partida.ver(vista, ahora())
            && (!sigue_vigente() || !avisar(estado) || estado.es_final())
        {
            return;
        }
        let jugando = !matches!(partida.estado(), Estado::Esperando);
        dormir(if jugando { CADA_JUGANDO } else { CADA });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Recorre lo que se ve en cada segundo sin esperar de verdad.
    fn recorrer(vista: impl Fn(u64) -> Vista, vigente_hasta: u64) -> (Vec<Estado>, Vec<Duration>) {
        let inicio = Instant::now();
        let reloj = Cell::new(Duration::ZERO);
        let (vistos, esperas) = (RefCell::default(), RefCell::new(Vec::new()));
        seguir(
            || vista(reloj.get().as_secs()),
            || reloj.get().as_secs() < vigente_hasta,
            || inicio + reloj.get(),
            |espera| {
                esperas.borrow_mut().push(espera);
                reloj.set(reloj.get() + espera);
            },
            |estado| {
                RefCell::<Vec<Estado>>::borrow_mut(&vistos).push(estado);
                true
            },
        );
        (vistos.into_inner(), esperas.into_inner())
    }

    #[test]
    fn the_watcher_reports_each_change_and_stops_at_the_end() {
        let (estados, esperas) =
            recorrer(|s| if s < 100 { Vista::Corre } else { Vista::NoCorre }, u64::MAX);
        assert_eq!(estados, [Estado::Jugando, Estado::Terminado]);
        assert!(esperas.iter().all(|espera| *espera >= Duration::from_secs(1)));
        let (estados, _) = recorrer(|_| Vista::NoCorre, u64::MAX);
        assert_eq!(estados, [Estado::NoEmpezo]);
    }

    #[test]
    fn launching_another_game_stops_the_previous_watcher() {
        let (estados, esperas) = recorrer(|_| Vista::Corre, 50);
        assert_eq!(estados, [Estado::Jugando]);
        assert!(esperas.len() < 50);
        assert!(recorrer(|_| Vista::Corre, 2).0.is_empty());
    }

    #[test]
    fn without_a_program_a_folder_or_steam_nothing_is_guessed() {
        let mut nada = Seguimiento::preparar(None, None, false);
        assert_eq!(nada.mirar(false), Vista::NoSeSabe);
        let mut perdida = Seguimiento::preparar(Some(Path::new("no-existe")), None, false);
        assert_eq!(perdida.mirar(false), Vista::NoSeSabe);
        // Un juego que Steam no conoce.
        let mut steam = Seguimiento::preparar(None, Some(u32::MAX), false);
        assert_ne!(steam.mirar(false), Vista::Corre);
    }

    /// El lanzador se cierra antes de la primera mirada y lo que abrió vive en otra carpeta.
    #[cfg(windows)]
    #[test]
    fn a_launcher_that_closes_at_once_still_leads_to_its_game() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let seguimiento = Seguimiento::preparar(Some(dir.path()), None, true);
        let hijo = Command::new("cmd")
            .args(["/C", "start", "/B", "ping", "-n", "6", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = hijo.id();
        let limite = Instant::now() + Duration::from_secs(60);
        while process_list::is_running(pid) != Some(false) {
            assert!(Instant::now() < limite);
            thread::sleep(Duration::from_millis(20));
        }
        let mut seguimiento = seguimiento.con_hijo(Some(hijo));
        assert_eq!(seguimiento.mirar(true), Vista::Corre);
        assert!(seguimiento.hijo.is_none());
    }

    /// Un programa propio que abre otro y se cierra: el segundo sigue siendo el juego.
    #[cfg(windows)]
    #[test]
    fn a_real_launcher_hands_over_to_its_child() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let mut seguimiento = Seguimiento::preparar(Some(dir.path()), None, true);
        assert_eq!(seguimiento.mirar(true), Vista::NoCorre);
        // `ping` hace de juego y dura unos cinco segundos.
        let hijo = Command::new("cmd")
            .args(["/C", "start", "/B", "ping", "-n", "6", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = hijo.id();
        seguimiento = seguimiento.con_hijo(Some(hijo));
        assert_eq!(seguimiento.mirar(true), Vista::Corre);
        let limite = Instant::now() + Duration::from_secs(60);
        while process_list::is_running(pid) != Some(false) {
            assert!(Instant::now() < limite);
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(seguimiento.mirar(true), Vista::Corre);
        assert!(seguimiento.hijo.is_none());
        while seguimiento.mirar(true) == Vista::Corre {
            assert!(Instant::now() < limite);
            thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(seguimiento.mirar(true), Vista::NoCorre);
    }
}
