//! El hilo que lleva la ventana de cada jugador a su zona mientras el juego abre. Lo que decide está en
//! `tessel_core::split_screen::placement`; aquí se mira y se mueve.

use std::{
    collections::HashMap,
    process::Child,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tessel_core::split_screen::{
    Rect,
    placement::{LIMIT, Placement, Seen, Status, on_a_screen, problems},
};
use tessel_win32_ffi::{
    game_window::{self, GameWindow},
    process_list::{self, ProcessInfo, ProcessTable},
    window_ops::DisplayRect,
};

use super::partida::{Familia, Vista};
use crate::idioma::{self, Idioma, dividida};

/// El último acomodo de este proceso y quién lo lleva, por si hay que pasárselo a otro.
static ULTIMO: Mutex<Option<(u64, Cedido)>> = Mutex::new(None);
static SIGUIENTE: AtomicU64 = AtomicU64::new(0);

fn apuntado() -> MutexGuard<'static, Option<(u64, Cedido)>> {
    ULTIMO.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Cómo iba el último acomodo la última vez que se miró.
pub fn ultimo() -> Option<Cedido> {
    apuntado().as_ref().map(|(_, cedido)| cedido.clone())
}

const CADA: Duration = Duration::from_secs(1);

/// Una copia del juego y la ventana de su jugador.
#[derive(Clone, Serialize, Deserialize)]
struct Copia {
    familia: Familia,
    ventana: Placement,
    /// La ventana que ya tapa la barra de tareas.
    tapa: Option<isize>,
}

/// Lo que necesita otro proceso para seguir acomodando las mismas ventanas.
#[derive(Clone, Serialize, Deserialize)]
pub struct Cedido {
    copias: Vec<Copia>,
    /// Cuánto hace que se abrió el juego.
    desde: Duration,
    /// Lo último que se dijo de ellas.
    dicho: Option<Vec<(Status, Vec<usize>)>>,
    /// Ya no hay nada que acomodar.
    pub acabado: bool,
    pub juego: String,
    /// Lo que hay que seguir diciendo cuando las ventanas estén en su lugar.
    aviso: Option<String>,
}

impl Cedido {
    /// Si todo está en su lugar, y cómo decirlo. `None` si todavía no se sabe.
    pub fn mensaje(&self, idioma: Idioma) -> Option<(bool, String)> {
        let problemas = self.dicho.as_ref()?;
        let texto = if problemas.is_empty() {
            dividida::VENTANAS_EN_SU_LUGAR.get(idioma).to_owned()
        } else {
            dividida::ventanas_con_problema(idioma, problemas)
        };
        let texto = match &self.aviso {
            Some(aviso) => format!("{aviso} {texto}"),
            None => texto,
        };
        Some((problemas.is_empty(), texto))
    }
}

/// Las ventanas de una partida, una por jugador y en su orden.
#[derive(Default)]
pub struct Acomodo {
    copias: Vec<Copia>,
    tabla: ProcessTable,
}

impl Acomodo {
    /// Apunta la copia recién abierta del siguiente jugador. Sin carpeta: es la misma para todas y no
    /// distingue a quién pertenece cada proceso.
    pub fn agregar(&mut self, hijo: &Child, zona: Rect) {
        let mut familia = Familia::new(None, None);
        familia.registrar(hijo.id(), process_list::started(hijo.id()));
        self.copias.push(Copia { familia, ventana: Placement::new(zona), tapa: None });
    }

    /// Listo para empezar con las copias de ese juego.
    pub fn para(self, juego: String, aviso: Option<String>) -> Cedido {
        Cedido { copias: self.copias, desde: Duration::ZERO, dicho: None, acabado: false, juego, aviso }
    }

    /// Mira todas una vez, mueve las que haga falta y devuelve cómo va cada una.
    fn mirar(&mut self, desde: Duration) -> Vec<Status> {
        let procesos = self.tabla.refresh();
        // Pudieron cambiar desde que se abrió el juego. Si no se ven, no se inventa que falte una.
        let pantallas = crate::views::split_editor::connected_screens();
        let copias = self.copias.iter_mut();
        copias
            .map(|copia| {
                let ventana = copia.buscar(procesos);
                let visto = match ventana {
                    Ok(Some(ventana)) => {
                        Seen::Window { id: ventana.id, rect: de_windows(ventana.rect), framed: ventana.framed }
                    }
                    Ok(None) => Seen::NoWindow,
                    Err(Cerrada) => Seen::Gone,
                };
                let zona = copia.ventana.zone();
                copia.ventana.set_screen(pantallas.as_deref().is_none_or(|todas| on_a_screen(zona, todas)));
                if copia.ventana.look(visto, desde)
                    && let Ok(Some(ventana)) = ventana
                {
                    // Si no se pudo, se verá en la próxima mirada que sigue sin estar en su sitio.
                    game_window::place(ventana, a_windows(zona));
                }
                let estado = copia.ventana.status();
                if let Ok(Some(ventana)) = ventana
                    && estado == Status::Placed
                    && copia.tapa != Some(ventana.id)
                    && game_window::cover_taskbar(ventana)
                {
                    copia.tapa = Some(ventana.id);
                }
                estado
            })
            .collect()
    }
}

struct Cerrada;

impl Copia {
    fn buscar(
        &mut self,
        procesos: Option<&HashMap<u32, ProcessInfo>>,
    ) -> Result<Option<GameWindow>, Cerrada> {
        match self.familia.mirar(&[], procesos, process_list::now()) {
            Vista::Corre => Ok(game_window::main_window(&self.familia.abiertos())),
            Vista::NoSeSabe => Ok(None),
            Vista::NoCorre => Err(Cerrada),
        }
    }
}

fn de_windows(rect: DisplayRect) -> Rect {
    Rect { x: rect.x, y: rect.y, w: rect.w, h: rect.h }
}

fn a_windows(rect: Rect) -> DisplayRect {
    DisplayRect { x: rect.x, y: rect.y, w: rect.w, h: rect.h }
}

/// Acomoda las ventanas hasta [`LIMIT`], hasta que se cierren todas las copias o mientras `sigue`. `avisar` recibe
/// si todo está en su lugar y el texto en el idioma de ese momento, solo cuando cambia, y devuelve falso si ya nadie
/// escucha.
pub fn acomodar(
    mut cedido: Cedido,
    sigue: impl Fn() -> bool + Send + 'static,
    avisar: impl Fn(bool, String) -> bool + Send + 'static,
) {
    let este = SIGUIENTE.fetch_add(1, Ordering::SeqCst);
    *apuntado() = Some((este, cedido.clone()));
    // Otro más nuevo no se toca.
    let apuntar = move |cedido: &Cedido| {
        if let Some((_, ultimo)) = apuntado().as_mut().filter(|(quien, _)| *quien == este) {
            ultimo.clone_from(cedido);
        }
    };
    let _ = thread::Builder::new().name("tessel-acomodo".to_owned()).spawn(move || {
        let (antes, inicio) = (cedido.desde, Instant::now());
        let mut acomodo = Acomodo { copias: std::mem::take(&mut cedido.copias), tabla: ProcessTable::default() };
        while sigue() {
            cedido.desde = antes + inicio.elapsed();
            let ahora = problems(&acomodo.mirar(cedido.desde));
            let cambio = ahora.is_some() && ahora != cedido.dicho;
            if cambio {
                cedido.dicho = ahora;
            }
            cedido.copias.clone_from(&acomodo.copias);
            cedido.acabado = cedido.desde >= LIMIT || acomodo.copias.iter().all(|copia| copia.ventana.ended());
            apuntar(&cedido);
            let escucha = !cambio || cedido.mensaje(idioma::actual()).is_none_or(|(bien, texto)| avisar(bien, texto));
            if !escucha || cedido.acabado {
                return;
            }
            thread::sleep(CADA);
        }
    });
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    const VENTANA: &str = "Add-Type -AssemblyName System.Windows.Forms; \
                           $f = New-Object Windows.Forms.Form; $f.ShowInTaskbar = $false; \
                           [Windows.Forms.Application]::Run($f)";

    fn abrir(guion: &str) -> Child {
        Command::new("powershell")
            .args(["-NoProfile", "-Command", guion])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// La pantalla del jugador se desconectó mientras el juego abría.
    #[test]
    fn a_window_is_never_sent_where_there_is_no_screen() {
        let lejos = Rect { x: 60_000, y: 0, w: 480, h: 500 };
        let mut hijo = abrir(VENTANA);
        let mut acomodo = Acomodo::default();
        acomodo.agregar(&hijo, lejos);
        let inicio = Instant::now();
        let mut estado = Status::Waiting;
        while estado == Status::Waiting && inicio.elapsed() < LIMIT {
            estado = acomodo.mirar(Duration::from_secs(1))[0];
            thread::sleep(Duration::from_millis(200));
        }
        let sitio = game_window::main_window(&[hijo.id()]).map(|ventana| ventana.rect.x);
        let _ = hijo.kill();
        let _ = hijo.wait();
        assert_eq!(estado, Status::NoScreen);
        assert!(sitio.is_some_and(|x| x < lejos.x), "{sitio:?}");
    }

    /// Dos copias de un programa con ventana: cada una acaba en su zona. Una tercera se cierra sola.
    #[test]
    fn each_copy_ends_in_its_own_zone() {
        let zonas = [
            Rect { x: 0, y: 0, w: 480, h: 500 },
            Rect { x: 480, y: 0, w: 480, h: 500 },
            Rect { x: 0, y: 500, w: 960, h: 200 },
        ];
        let mut hijos = [abrir(VENTANA), abrir(VENTANA), abrir("exit")];
        let mut acomodo = Acomodo::default();
        for (hijo, zona) in hijos.iter().zip(zonas) {
            acomodo.agregar(hijo, zona);
        }
        // Lo empieza uno y lo termina otro, como al pasar de la app al vigilante.
        acomodo.mirar(Duration::ZERO);
        let texto = serde_json::to_string(&acomodo.para("juego".to_owned(), Some("Ojo.".to_owned()))).unwrap();
        let cedido: Cedido = serde_json::from_str(&texto).unwrap();
        assert!(!cedido.acabado && cedido.copias.len() == 3 && cedido.juego == "juego");
        let (tx, rx) = flume::unbounded();
        acomodar(cedido, || true, move |bien, texto| tx.send((bien, texto)).is_ok());
        let dicho = rx.recv_timeout(LIMIT + Duration::from_secs(20));
        let mut sitios = Vec::new();
        for hijo in &mut hijos {
            sitios.push(game_window::main_window(&[hijo.id()]).map(|ventana| de_windows(ventana.rect)));
        }
        // Se les pide a las dos a la vez y se cierran solas.
        let pids: Vec<_> = hijos.iter().map(Child::id).collect();
        let pedidas = game_window::close(&pids);
        let fin = Instant::now() + Duration::from_secs(20);
        let solas = |hijos: &mut [Child]| hijos.iter_mut().all(|hijo| matches!(hijo.try_wait(), Ok(Some(_))));
        while !solas(&mut hijos) && Instant::now() < fin {
            thread::sleep(Duration::from_millis(100));
        }
        let cerradas = solas(&mut hijos);
        for hijo in &mut hijos {
            let _ = hijo.kill();
            let _ = hijo.wait();
        }
        let (bien, texto) = dicho.unwrap();
        assert!(!bien && (texto.starts_with("Ojo. Player 3: the game closed") || texto.starts_with("Ojo. Jugador 3: el juego se cerró")), "{texto}");
        assert_eq!(sitios, [Some(zonas[0]), Some(zonas[1]), None]);
        assert!(pedidas == 2 && cerradas, "{pedidas}");
    }
}
