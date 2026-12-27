//! El hilo que mira si el juego sigue abierto. Solo mira: no abre ni toca el proceso del juego,
//! salvo el identificador del que lanzó la propia app.

use std::{
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tessel_core::store_paths::{self, Destination};
use tessel_win32_ffi::{
    game_window,
    process_list::{self, ProcessTable},
    registry::{self, Hive},
};

use super::partida::{Estado, Familia, Partida, Vista, vista_de_steam};

/// Nunca más de una mirada por segundo.
const CADA: Duration = Duration::from_secs(1);
/// Con el juego en marcha basta con menos.
pub(super) const CADA_JUGANDO: Duration = Duration::from_secs(2);

/// Cómo se sabe si un juego está abierto.
pub struct Seguimiento {
    /// Los programas que abrió la app y siguen abiertos: uno, o uno por jugador.
    hijos: Vec<Child>,
    /// Sin programa propio ni carpeta no hay procesos que mirar.
    familia: Familia,
    tabla: ProcessTable,
    steam: Option<u32>,
    /// Se abrió un programa y no la tienda.
    por_programa: bool,
    /// Se abrió una copia por jugador.
    varias: bool,
}

/// Lo que necesita otro proceso para seguir mirando el mismo juego.
#[derive(Serialize, Deserialize)]
pub struct Cedido {
    familia: Familia,
    steam: Option<u32>,
    por_programa: bool,
    varias: bool,
}

/// El seguimiento en curso, para poder cederlo desde otro hilo.
#[derive(Clone)]
pub struct Rastro(Arc<Mutex<Seguimiento>>);

impl Rastro {
    /// Sigue donde lo dejó otro proceso.
    pub(super) fn retomar(cedido: Cedido) -> Self {
        Self(Arc::new(Mutex::new(Seguimiento::retomar(cedido))))
    }

    pub(super) fn mirar(&self) -> Vista {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).mirar()
    }

    pub(super) fn varias(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).varias()
    }

    /// Mira los procesos: no es para el hilo de la interfaz.
    pub(super) fn cerrar(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).cerrar();
    }

    pub fn ceder(&self) -> Cedido {
        let este = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        este.ceder()
    }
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
        Self { hijos: Vec::new(), familia, tabla, steam, por_programa: false, varias: false }
    }

    /// Sigue donde lo dejó otro proceso. Los programas abiertos se reconocen por su número y su hora.
    pub(super) fn retomar(cedido: Cedido) -> Self {
        let Cedido { familia, steam, por_programa, varias } = cedido;
        Self { hijos: Vec::new(), familia, tabla: ProcessTable::default(), steam, por_programa, varias }
    }

    pub(super) fn ceder(&self) -> Cedido {
        Cedido {
            familia: self.familia.clone(),
            steam: self.steam,
            por_programa: self.por_programa,
            varias: self.varias,
        }
    }

    pub(super) fn varias(&self) -> bool {
        self.varias
    }

    /// Les pide a todas las copias que se cierren, como con su X.
    pub(super) fn cerrar(&mut self) {
        self.mirar_procesos();
        game_window::close(&self.familia.abiertos());
    }

    pub fn con_hijos(mut self, hijos: impl IntoIterator<Item = Child>) -> Self {
        self.hijos.extend(hijos);
        self.por_programa = !self.hijos.is_empty();
        self.varias = self.hijos.len() > 1;
        for hijo in &self.hijos {
            // Mientras se sujeta, su número no puede ser de otro, aunque ya se haya cerrado.
            self.familia.registrar(hijo.id(), process_list::started(hijo.id()));
        }
        self
    }

    pub(super) fn mirar(&mut self) -> Vista {
        let steam = self.steam.map(leer_steam);
        if steam == Some(Vista::Corre) {
            return Vista::Corre;
        }
        if !self.por_programa && !self.familia.tiene_carpeta() {
            return steam.unwrap_or(Vista::NoSeSabe);
        }
        self.mirar_procesos()
    }

    fn mirar_procesos(&mut self) -> Vista {
        // Si no se puede preguntar por él, se suelta y queda lo que diga la lista de procesos.
        self.hijos.retain_mut(|hijo| matches!(hijo.try_wait(), Ok(None)));
        let propios: Vec<u32> = self.hijos.iter().map(Child::id).collect();
        self.familia.mirar(&propios, self.tabla.refresh(), process_list::now())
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
/// `avisar` recibe solo los cambios, con el seguimiento por si hay que cederlo, y devuelve falso si ya nadie escucha.
pub fn vigilar(
    seguimiento: Seguimiento,
    turno: u64,
    vigente: Arc<AtomicU64>,
    avisar: impl Fn(Estado, &Rastro) -> bool + Send + 'static,
) {
    let rastro = Rastro(Arc::new(Mutex::new(seguimiento)));
    // Si no arranca, la app sigue como si no se supiera nada: la ventana no se esconde.
    let _ = thread::Builder::new().name("tessel-partida".to_owned()).spawn(move || {
        seguir(
            || rastro.mirar(),
            || vigente.load(Ordering::SeqCst) == turno,
            Instant::now,
            thread::sleep,
            |estado| avisar(estado, &rastro),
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
        let jugando = !matches!(partida.estado(), Estado::Esperando | Estado::SeCerro);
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
        // Se cerró al empezar: se avisa y se sigue mirando igual de seguido.
        let ve = |s: u64| if (1..30).contains(&s) { Vista::NoCorre } else { Vista::Corre };
        let (estados, esperas) = recorrer(ve, 35);
        assert_eq!(estados, [Estado::SeCerro, Estado::Jugando]);
        assert!(esperas[..33].iter().all(|espera| *espera == CADA));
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
        assert_eq!(nada.mirar(), Vista::NoSeSabe);
        let mut perdida = Seguimiento::preparar(Some(Path::new("no-existe")), None, false);
        assert_eq!(perdida.mirar(), Vista::NoSeSabe);
        // Un juego que Steam no conoce.
        let mut steam = Seguimiento::preparar(None, Some(u32::MAX), false);
        assert_ne!(steam.mirar(), Vista::Corre);
    }

    /// Otro proceso, que no tiene el identificador del programa, ve lo mismo.
    #[cfg(windows)]
    #[test]
    fn whoever_takes_over_sees_the_same_game() {
        use std::process::{Command, Stdio};
        let seguimiento = Seguimiento::preparar(None, None, true);
        let hijo = Command::new("ping").args(["-n", "60", "127.0.0.1"]).stdout(Stdio::null()).spawn();
        let rastro = Rastro(Arc::new(Mutex::new(seguimiento.con_hijos([hijo.unwrap()]))));
        assert_eq!(rastro.mirar(), Vista::Corre);
        let texto = serde_json::to_string(&rastro.ceder()).unwrap();
        let mut otro = Seguimiento::retomar(serde_json::from_str(&texto).unwrap());
        assert_eq!(otro.mirar(), Vista::Corre);
        let mut original = rastro.0.lock().unwrap();
        original.hijos[0].kill().unwrap();
        original.hijos[0].wait().unwrap();
        assert_eq!(otro.mirar(), Vista::NoCorre);
    }

    /// El lanzador se cierra antes de la primera mirada y lo que abrió vive en otra carpeta.
    #[cfg(windows)]
    #[test]
    fn a_launcher_that_closes_at_once_still_leads_to_its_game() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let seguimiento = Seguimiento::preparar(Some(dir.path()), None, true);
        let mut hijo = Command::new("cmd")
            .args(["/C", "start", "/B", "ping", "-n", "6", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        hijo.wait().unwrap();
        let mut seguimiento = seguimiento.con_hijos([hijo]);
        assert_eq!(seguimiento.mirar(), Vista::Corre);
        assert!(seguimiento.hijos.is_empty());
    }

    /// Un programa propio que abre otro y se cierra: el segundo sigue siendo el juego.
    #[cfg(windows)]
    #[test]
    fn a_real_launcher_hands_over_to_its_child() {
        use std::process::{Command, Stdio};
        let dir = tempfile::tempdir().unwrap();
        let mut seguimiento = Seguimiento::preparar(Some(dir.path()), None, true);
        assert_eq!(seguimiento.mirar(), Vista::NoCorre);
        // `ping` hace de juego y dura unos cinco segundos.
        let hijo = Command::new("cmd")
            .args(["/C", "start", "/B", "ping", "-n", "6", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        seguimiento = seguimiento.con_hijos([hijo]);
        assert_eq!(seguimiento.mirar(), Vista::Corre);
        let limite = Instant::now() + Duration::from_secs(60);
        // Windows apunta la hora del final un poco antes de darlo por terminado.
        while !matches!(seguimiento.hijos[0].try_wait(), Ok(Some(_))) {
            assert!(Instant::now() < limite);
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(seguimiento.mirar(), Vista::Corre);
        assert!(seguimiento.hijos.is_empty());
        while seguimiento.mirar() == Vista::Corre {
            assert!(Instant::now() < limite);
            thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(seguimiento.mirar(), Vista::NoCorre);
    }
}
