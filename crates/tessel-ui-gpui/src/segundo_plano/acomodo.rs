//! El hilo que lleva la ventana de cada jugador a su zona mientras el juego abre. Lo que decide está en
//! `tessel_core::split_screen::placement`; aquí se mira y se mueve.

use std::{
    collections::HashMap,
    process::Child,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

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
use crate::idioma::{self, dividida};

/// Cuántos hilos están acomodando ventanas.
static EN_CURSO: AtomicUsize = AtomicUsize::new(0);

/// Todavía se están acomodando ventanas: la app no se puede ir.
pub fn en_curso() -> bool {
    EN_CURSO.load(Ordering::SeqCst) > 0
}

struct Turno;

impl Turno {
    fn tomar() -> Self {
        EN_CURSO.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        EN_CURSO.fetch_sub(1, Ordering::SeqCst);
    }
}

const CADA: Duration = Duration::from_secs(1);

/// Una copia del juego y la ventana de su jugador.
struct Copia {
    familia: Familia,
    ventana: Placement,
    /// La ventana que ya tapa la barra de tareas.
    tapa: Option<isize>,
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

/// Acomoda las ventanas hasta [`LIMIT`], hasta que se cierren todas las copias o hasta que se lance otro
/// juego. `avisar` recibe si todo está en su lugar y el texto en el idioma de ese momento, solo cuando cambia, y devuelve falso si
/// ya nadie escucha.
pub fn acomodar(
    mut acomodo: Acomodo,
    turno: u64,
    vigente: Arc<AtomicU64>,
    avisar: impl Fn(bool, String) -> bool + Send + 'static,
) {
    let ocupado = Turno::tomar();
    let _ = thread::Builder::new().name("tessel-acomodo".to_owned()).spawn(move || {
        let _ocupado = ocupado;
        let inicio = Instant::now();
        let mut dicho = None;
        while vigente.load(Ordering::SeqCst) == turno {
            let desde = inicio.elapsed();
            let estados = acomodo.mirar(desde);
            let ahora = problems(&estados);
            if ahora.is_some() && ahora != dicho {
                dicho.clone_from(&ahora);
                if ahora.is_some_and(|problemas| {
                    let idioma = idioma::actual();
                    let texto = if problemas.is_empty() {
                        dividida::VENTANAS_EN_SU_LUGAR.get(idioma).to_owned()
                    } else {
                        dividida::ventanas_con_problema(idioma, &problemas)
                    };
                    !avisar(problemas.is_empty(), texto)
                }) {
                    return;
                }
            }
            if desde >= LIMIT || acomodo.copias.iter().all(|copia| copia.ventana.ended()) {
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
        let (tx, rx) = flume::unbounded();
        acomodar(acomodo, 1, Arc::new(AtomicU64::new(1)), move |bien, texto| {
            tx.send((bien, texto)).is_ok()
        });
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
        assert!(!bien && (texto.starts_with("Player 3: the game closed") || texto.starts_with("Jugador 3: el juego se cerró")), "{texto}");
        assert_eq!(sitios, [Some(zonas[0]), Some(zonas[1]), None]);
        assert!(pedidas == 2 && cerradas, "{pedidas}");
    }
}
