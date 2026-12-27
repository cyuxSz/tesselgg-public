//! El hilo que lleva la ventana de cada jugador a su zona mientras el juego abre. Lo que decide está en
//! `tessel_core::split_screen::placement`; aquí se mira y se mueve.

use std::{
    collections::HashMap,
    process::Child,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, Instant, SystemTime},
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

type Avisar = dyn Fn(bool, String) -> bool + Send + Sync;

/// Un acomodo en marcha. Lo lleva un solo hilo, y se puede parar para que siga otro proceso.
pub struct Trabajo {
    estado: Mutex<Estado>,
    sigue: Box<dyn Fn() -> bool + Send + Sync>,
    avisar: Box<Avisar>,
}

struct Estado {
    cedido: Cedido,
    /// El hilo que lo lleva. Los de antes, al ver otro, se van.
    hilo: u64,
}

/// El último de la app, por si hay que pasárselo al vigilante.
static ULTIMO: Mutex<Option<Arc<Trabajo>>> = Mutex::new(None);

/// Para el último acomodo de la app, si su juego sigue siendo el de ahora. Puede esperar a que termine de mirar.
pub fn tomar_el_ultimo() -> Option<Arc<Trabajo>> {
    let trabajo = ULTIMO.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
    if !(trabajo.sigue)() {
        return None;
    }
    trabajo.parar();
    Some(trabajo)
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
    /// Cuánto hacía que se abrió el juego al mirar por última vez, y cuándo fue.
    desde: Duration,
    visto: SystemTime,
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
        Cedido { copias: self.copias, desde: Duration::ZERO, visto: SystemTime::now(), dicho: None, acabado: false, juego, aviso }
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
    cedido: Cedido,
    sigue: impl Fn() -> bool + Send + Sync + 'static,
    avisar: impl Fn(bool, String) -> bool + Send + Sync + 'static,
) -> Arc<Trabajo> {
    let estado = Mutex::new(Estado { cedido, hilo: 0 });
    let trabajo = Arc::new(Trabajo { estado, sigue: Box::new(sigue), avisar: Box::new(avisar) });
    trabajo.seguir();
    *ULTIMO.lock().unwrap_or_else(PoisonError::into_inner) = Some(trabajo.clone());
    trabajo
}

impl Trabajo {
    fn estado(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Al volver, ya nadie mueve estas ventanas.
    pub fn parar(&self) {
        self.estado().hilo += 1;
    }

    pub fn cedido(&self) -> Cedido {
        self.estado().cedido.clone()
    }

    /// Empieza, o sigue después de [`Self::parar`].
    pub fn seguir(self: &Arc<Self>) {
        let hilo = {
            let mut estado = self.estado();
            if estado.cedido.acabado {
                return;
            }
            estado.hilo += 1;
            estado.hilo
        };
        let trabajo = self.clone();
        let abierto = thread::Builder::new().name("tessel-acomodo".to_owned()).spawn(move || trabajo.recorrer(hilo));
        if let Err(error) = abierto {
            crate::fallos::anotar(&format!("nobody is placing the windows of the copies: {error}"));
        }
    }

    fn recorrer(&self, hilo: u64) {
        let (mut acomodo, antes, inicio) = {
            let cedido = &self.estado().cedido;
            // El tiempo entre un proceso y otro también cuenta.
            let antes = cedido.desde + cedido.visto.elapsed().unwrap_or_default();
            (Acomodo { copias: cedido.copias.clone(), tabla: ProcessTable::default() }, antes, Instant::now())
        };
        while (self.sigue)() {
            let mut estado = self.estado();
            // Con el estado apartado, nadie puede llevárselo a medio mover.
            if estado.hilo != hilo {
                return;
            }
            let cedido = &mut estado.cedido;
            (cedido.desde, cedido.visto) = (antes + inicio.elapsed(), SystemTime::now());
            let ahora = problems(&acomodo.mirar(cedido.desde));
            let cambio = ahora.is_some() && ahora != cedido.dicho;
            if cambio {
                cedido.dicho = ahora;
            }
            cedido.copias.clone_from(&acomodo.copias);
            cedido.acabado = cedido.desde >= LIMIT || acomodo.copias.iter().all(|copia| copia.ventana.ended());
            let acabado = cedido.acabado;
            let mensaje = cambio.then(|| cedido.mensaje(idioma::actual())).flatten();
            drop(estado);
            if mensaje.is_some_and(|(bien, texto)| !(self.avisar)(bien, texto)) || acabado {
                return;
            }
            thread::sleep(CADA);
        }
    }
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
        let trabajo = acomodar(cedido, || true, move |bien, texto| tx.send((bien, texto)).is_ok());
        // Parado no mira nada; al seguir, cuenta también ese rato.
        trabajo.parar();
        let parado = trabajo.cedido();
        thread::sleep(CADA * 2);
        assert_eq!(trabajo.cedido().visto, parado.visto);
        trabajo.seguir();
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
        let desde = trabajo.cedido().desde;
        assert!(desde >= parado.desde + CADA * 2, "{desde:?}");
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
