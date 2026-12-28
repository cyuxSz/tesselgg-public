//! El relevo: con el juego en marcha y la ventana escondida, la app se cierra del todo y deja en su sitio
//! un vigilante, este mismo programa sin ventana ni motor gráfico. Al terminar el juego, o si alguien
//! la pide, el vigilante la vuelve a abrir donde estaba.
//!
//! Lo que hay que recordar pasa de uno a otro por su entrada, nunca por un archivo. La app solo se
//! cierra cuando el vigilante ya puso su ícono y tiene con qué acomodar las ventanas.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tessel_win32_ffi::{
    background_window, dpi_geometry,
    hotkeys::Hotkey,
    process_list,
    tray::{Notifier, Tray, TrayEvent, WAKE_WAIT},
};

use crate::{
    fallos::{self, Parte},
    idioma::{self, Idioma},
};

use super::{
    acomodo,
    partida::Partida,
    NOMBRE, textos,
    vigia::{CADA_JUGANDO, Cedido, Seguimiento},
};

const VIGILAR: &str = "--vigilar";
const VOLVER: &str = "--volver=";
const LISTO: &str = "listo";
const ADELANTE: &str = "adelante";
/// Ni la biblioteca más grande se acerca.
const MAXIMO: u64 = 64 * 1024 * 1024;
/// Lo que se espera a que la app que vuelve tenga su ventana. Menos de lo que otra copia espera al ícono.
const ESPERA_APP: Duration = Duration::from_secs(20);
/// Y el vigilante, que mientras tanto tiene paradas las ventanas.
const ESPERA_VIGILANTE: Duration = Duration::from_secs(10);
/// Otra copia que pide abrir esta espera 25 segundos y luego se abre ella. Con más retraso que este ya no
/// da tiempo, y quedarían dos.
const AVISO_VIGENTE: Duration = Duration::from_secs(4);
/// Entre un intento fallido de volver y el siguiente. Después solo queda el ícono.
const REINTENTOS: [Duration; 4] =
    [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(60)];

/// Por qué se vuelve a abrir la app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motivo {
    Termino,
    /// El usuario la pidió desde el ícono o abriendo otra copia.
    Pedida,
    /// Sin ícono no habría cómo llegar a ella.
    SinIcono,
}

impl Motivo {
    const TODOS: [(Self, &str); 3] =
        [(Self::Termino, "termino"), (Self::Pedida, "pedida"), (Self::SinIcono, "sin-icono")];

    fn nombre(self) -> &'static str {
        Self::TODOS.iter().find(|(motivo, _)| *motivo == self).map_or("", |(_, nombre)| nombre)
    }

    /// El de estos argumentos, si a esta copia la abrió un vigilante.
    pub fn de_argumentos(args: impl IntoIterator<Item = String>) -> Option<Self> {
        args.into_iter().find_map(|arg| {
            let nombre = arg.strip_prefix(VOLVER)?;
            Self::TODOS.iter().find(|(_, suyo)| *suyo == nombre).map(|(motivo, _)| *motivo)
        })
    }
}

#[derive(Serialize, Deserialize)]
pub struct Regreso {
    pub lugar: String,
    pub historial: Option<u64>,
}

/// Lo que recibe el vigilante. `lugar` no lo mira: se lo devuelve a la app.
#[derive(Serialize, Deserialize)]
struct Encargo {
    clave: String,
    idioma: Idioma,
    partida: Cedido,
    /// Si todavía se acomodan las ventanas de las copias.
    ventanas: Option<acomodo::Cedido>,
    regreso: Regreso,
}

/// Una línea, sin el salto. El JSON no lleva saltos dentro.
fn leer_linea(entrada: &mut impl BufRead) -> Option<String> {
    let mut linea = String::new();
    entrada.take(MAXIMO).read_line(&mut linea).ok()?;
    linea.ends_with('\n').then(|| linea.trim_end().to_owned())
}

/// Lo que el vigilante guardó, para la app que acaba de abrir. `None` si no llegó entero.
pub fn recibir<T: DeserializeOwned>() -> Option<T> {
    serde_json::from_str(&leer_linea(&mut io::stdin().lock())?).ok()
}

/// El juego que sigue abierto.
#[derive(Serialize, Deserialize)]
pub struct Partidas(pub(super) Cedido, pub(super) Option<u64>);

/// Le dice al vigilante que la app ya está en su sitio: hasta entonces él no se va.
pub fn ya_volvi() {
    let mut salida = io::stdout();
    let _ = writeln!(salida, "{LISTO}").and_then(|()| salida.flush());
}

/// Este mismo programa, sin compartir más que la entrada y la salida que se le piden.
fn otra_copia(argumento: &str) -> io::Result<Command> {
    let mut copia = Command::new(std::env::current_exe()?);
    // Si no, la copia usaría otra carpeta de datos.
    copia.arg(argumento).args(crate::pidio_portable().then_some(crate::PORTABLE));
    copia.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(copia)
}

/// Un vigilante que ya tiene su ícono y espera a que la app se vaya.
pub struct Vigilante {
    hijo: Child,
    entrada: ChildStdin,
}

impl Vigilante {
    /// Lo abre y espera a que esté listo. Bloquea: hay que llamarla fuera del hilo de la interfaz.
    pub fn abrir(
        clave: String,
        idioma: Idioma,
        partida: Cedido,
        ventanas: Option<acomodo::Cedido>,
        regreso: Regreso,
    ) -> io::Result<Self> {
        let encargo = serde_json::to_string(&Encargo { clave, idioma, partida, ventanas, regreso })?;
        let mut hijo = otra_copia(VIGILAR)?.stdout(Stdio::piped()).spawn()?;
        let preparar = |hijo: &mut Child| {
            let sin_tuberia = || io::Error::other("el vigilante no tiene entrada o salida");
            let entrada = hijo.stdin.take().ok_or_else(sin_tuberia)?;
            let salida = hijo.stdout.take().ok_or_else(sin_tuberia)?;
            encargar(entrada, salida, encargo, ESPERA_VIGILANTE)
        };
        match preparar(&mut hijo) {
            Ok(entrada) => Ok(Self { hijo, entrada }),
            Err(error) => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                Err(error)
            }
        }
    }

    /// Desde aquí manda él: la app debe cerrarse. Falso si ya no está.
    pub fn adelante(mut self) -> bool {
        // Después del «adelante» ya podría estar moviendo las ventanas.
        matches!(self.hijo.try_wait(), Ok(None))
            && writeln!(self.entrada, "{ADELANTE}").and_then(|()| self.entrada.flush()).is_ok()
    }

    /// Ya no hace falta. Al quedarse sin entrada quita su ícono y termina solo.
    pub fn cancelar(self) {
        let Self { mut hijo, entrada } = self;
        drop(entrada);
        let _ = hijo.wait();
    }
}

/// Lo que pasa mientras se vigila.
#[derive(Debug, PartialEq, Eq)]
enum Paso {
    Seguir,
    Esperar,
    Salir,
    Abrir(Motivo),
}

/// `hace` es lo que esperó el aviso a que se atendiera.
fn del_icono(evento: TrayEvent, hace: Duration) -> Paso {
    match evento {
        TrayEvent::Wake if hace > AVISO_VIGENTE => Paso::Esperar,
        TrayEvent::Takeover => Paso::Salir,
        TrayEvent::CloseCopies => Paso::Seguir,
        TrayEvent::Open | TrayEvent::Wake => Paso::Abrir(Motivo::Pedida),
        // Todo quedó guardado antes del relevo.
        TrayEvent::Quit => Paso::Salir,
        TrayEvent::Lost => Paso::Abrir(Motivo::SinIcono),
    }
}

/// Si a esta copia la abrieron para vigilar, lo hace hasta el final y devuelve verdadero. No toca la
/// interfaz ni el motor gráfico: hay que llamarla antes que a nada.
pub fn vigilar_si_toca(datos: impl FnOnce() -> Option<PathBuf>) -> bool {
    if std::env::args().nth(1).as_deref() != Some(VIGILAR) {
        return false;
    }
    let datos = datos();
    if let Some(datos) = &datos {
        fallos::vigilar(datos, Parte::Vigilante);
    }
    let mut entrada = BufReader::new(io::stdin().lock());
    match leer_linea(&mut entrada).map(|linea| serde_json::from_str(&linea)) {
        Some(Ok(encargo)) => vigilar(encargo, entrada, datos),
        // Lo recibido dice a qué se juega: no se escribe.
        Some(Err(_)) => fallos::anotar("the watcher did not understand what to watch"),
        None => fallos::anotar("the watcher was not told what to watch"),
    }
    true
}

/// El vigilante no tiene los hilos de la interfaz para suplir al de acomodo.
fn reservar(cedido: acomodo::Cedido, icono: Notifier) -> io::Result<Arc<acomodo::Trabajo>> {
    acomodo::Trabajo::reservar(cedido, move |bien, texto| {
        if !bien {
            icono.notify(NOMBRE, &texto);
        }
        true
    })
}

fn seguir(ventanas: &Option<Arc<acomodo::Trabajo>>) {
    if let Some(ventanas) = ventanas
        && let Err(pendiente) = ventanas.seguir()
    {
        pendiente.avisar();
    }
}

fn vigilar(encargo: Encargo, mut entrada: impl BufRead, datos: Option<PathBuf>) {
    let Encargo { clave, idioma, partida, ventanas, regreso } = encargo;
    let Regreso { lugar, historial } = regreso;
    idioma::fijar_actual(idioma);
    // Como la app: si no, Windows le daría las medidas de las pantallas ya escaladas. Antes de la primera ventana.
    dpi_geometry::enable_per_monitor_v2_dpi_awareness();
    let mut seguimiento = Seguimiento::retomar(partida);
    let varias = seguimiento.varias();
    let (tx, eventos) = mpsc::channel();
    let del_atajo = varias.then(|| tx.clone());
    let icono = Tray::show(&clave, textos(idioma, varias), move |evento| {
        let _ = tx.send((evento, Instant::now()));
    });
    let icono = match icono {
        Ok(icono) => icono,
        Err(error) => return fallos::anotar(&format!("the watcher could not show its icon: {error}")),
    };
    let ventanas = match ventanas.map(|cedido| reservar(cedido, icono.notifier())).transpose() {
        Ok(ventanas) => ventanas,
        Err(error) => return fallos::anotar(&format!("the watcher could not start window placement: {error}")),
    };
    let mut salida = io::stdout();
    if writeln!(salida, "{LISTO}").and_then(|()| salida.flush()).is_err()
        || leer_linea(&mut entrada).as_deref() != Some(ADELANTE)
    {
        return;
    }
    drop(entrada);
    // La app lo suelta al cerrarse: hasta entonces, espera.
    let _atajo = del_atajo.and_then(|tx| {
        Hotkey::close_copies(move || {
            let _ = tx.send((TrayEvent::CloseCopies, Instant::now()));
        })
    });
    seguir(&ventanas);
    let mut acomodando = ventanas.is_some();
    let mut partida = Partida::en_marcha(Instant::now());
    let mut vuelta: Option<Vuelta> = None;
    let mut esperando = false;
    process_list::release_memory();
    loop {
        // Si quitamos el ícono antes de que la otra copia se haga cargo, creerá que ya volvimos.
        // Si se cerró sin avisar, después de la espera seguimos vigilando.
        let espera = if esperando { WAKE_WAIT + Duration::from_secs(5) } else { CADA_JUGANDO };
        let paso = match eventos.recv_timeout(espera) {
            Ok((TrayEvent::Open | TrayEvent::Wake, _)) if esperando => Paso::Esperar,
            Ok((TrayEvent::Takeover, _)) if !esperando => Paso::Seguir,
            Ok((TrayEvent::CloseCopies, _)) => {
                seguimiento.cerrar();
                if esperando { Paso::Esperar } else { Paso::Seguir }
            }
            Ok((evento, llego)) => {
                // Si falla el intento de volver, quien lo pidió todavía puede abrir su copia.
                esperando = evento == TrayEvent::Wake;
                del_icono(evento, llego.elapsed())
            }
            Err(RecvTimeoutError::Timeout) if esperando => {
                esperando = false;
                Paso::Seguir
            }
            Err(motivo) if vuelta.is_some() => {
                if motivo == RecvTimeoutError::Disconnected {
                    thread::sleep(CADA_JUGANDO);
                }
                match vuelta.as_mut().map(|vuelta| vuelta.toca(Instant::now())) {
                    Some(Some(motivo)) => Paso::Abrir(motivo),
                    // Sin ícono y sin poder volver, no queda nada que hacer. Todo está guardado.
                    Some(None) if vuelta.as_ref().is_some_and(Vuelta::perdida) => Paso::Salir,
                    _ => Paso::Seguir,
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                // Lo que hizo falta para acomodar ya no se usa en el resto de la partida.
                if acomodando && ventanas.as_ref().is_some_and(|ventanas| ventanas.cedido().acabado) {
                    acomodando = false;
                    process_list::release_memory();
                }
                let estado = partida.ver(seguimiento.mirar(), Instant::now());
                if estado == Some(super::Estado::Terminado) {
                    if let (Some(dir), Some(clave)) = (&datos, historial) {
                        crate::historial::Historial::desde_vigilante(dir, clave, crate::historial::ahora());
                    }
                    Paso::Abrir(Motivo::Termino)
                } else {
                    Paso::Seguir
                }
            }
            Err(RecvTimeoutError::Disconnected) => Paso::Abrir(Motivo::SinIcono),
        };
        match paso {
            Paso::Seguir => {}
            Paso::Esperar => esperando = true,
            Paso::Salir => return,
            Paso::Abrir(motivo) => {
                // Si el juego sigue, la app necesita saber cuál es.
                let sigue = (motivo != Motivo::Termino).then(|| Partidas(seguimiento.ceder(), historial));
                let sigue = sigue.and_then(|sigue| serde_json::to_string(&sigue).ok()).unwrap_or_default();
                // Desde aquí las mueve la app.
                let cedido = ventanas.as_ref().map(|ventanas| {
                    ventanas.parar();
                    ventanas.cedido()
                });
                let como = cedido.and_then(|cedido| serde_json::to_string(&cedido).ok()).unwrap_or_default();
                match reabrir(motivo, &format!("{lugar}\n{sigue}\n{como}")) {
                    Ok(true) => break,
                    Ok(false) => fallos::anotar("the app did not come back: it closed or took too long"),
                    Err(error) => fallos::anotar(&format!("the app could not be opened again: {error}")),
                }
                seguir(&ventanas);
                // El ícono sigue: se puede volver a pedir. Lo que nadie pidió se intenta otra vez.
                if motivo != Motivo::Pedida {
                    vuelta.get_or_insert(Vuelta { motivo, fallos: 0, desde: Instant::now() }).fallo(motivo);
                }
            }
        }
    }
    drop(icono);
}

/// Una vuelta que no se pudo hacer.
struct Vuelta {
    motivo: Motivo,
    fallos: usize,
    desde: Instant,
}

impl Vuelta {
    fn fallo(&mut self, motivo: Motivo) {
        // Quedarse sin ícono pesa más: ya no hay cómo pedirla.
        if motivo == Motivo::SinIcono && self.motivo != motivo {
            (self.motivo, self.fallos) = (motivo, 0);
        }
        self.fallos += 1;
        self.desde = Instant::now();
    }

    /// Si ya toca intentarlo otra vez.
    fn toca(&self, ahora: Instant) -> Option<Motivo> {
        let espera = REINTENTOS.get(self.fallos.checked_sub(1)?)?;
        (ahora.saturating_duration_since(self.desde) >= *espera).then_some(self.motivo)
    }

    fn perdida(&self) -> bool {
        self.motivo == Motivo::SinIcono && self.fallos > REINTENTOS.len()
    }
}

/// Abre la app y espera a que diga que ya tiene su ventana. Si no lo dice, la cierra: nunca quedan dos.
fn reabrir(motivo: Motivo, lugar: &str) -> io::Result<bool> {
    let mut app = otra_copia(&format!("{VOLVER}{}", motivo.nombre()))?.stdout(Stdio::piped()).spawn()?;
    if motivo == Motivo::Pedida {
        background_window::let_foreground(app.id());
    }
    let volvio = confirmar(app.stdin.take(), app.stdout.take(), lugar.to_owned(), ESPERA_APP);
    if !volvio {
        let _ = app.kill();
        let _ = app.wait();
    }
    Ok(volvio)
}

/// Entrega el encargo y espera a que esté listo. Si se cuelga no se espera más: al cerrarlo, su hilo termina.
fn encargar<E: Write + Send + 'static>(
    mut entrada: E,
    salida: impl Read + Send + 'static,
    encargo: String,
    espera: Duration,
) -> io::Result<E> {
    let (tx, respuesta) = mpsc::channel();
    thread::Builder::new().name("tessel-encargo".to_owned()).spawn(move || {
        let entregado = writeln!(entrada, "{encargo}").and_then(|()| entrada.flush());
        let listo = entregado.is_ok() && leer_linea(&mut BufReader::new(salida)).as_deref() == Some(LISTO);
        let _ = tx.send(listo.then_some(entrada));
    })?;
    match respuesta.recv_timeout(espera) {
        Ok(Some(entrada)) => Ok(entrada),
        Ok(None) => Err(io::Error::other("the watcher could not begin")),
        Err(_) => Err(io::Error::new(io::ErrorKind::TimedOut, "the watcher did not answer")),
    }
}

/// Entrega `lugar` y espera la respuesta en otro hilo: una app colgada no detiene al vigilante.
fn confirmar(
    entrada: Option<impl Write + Send + 'static>,
    salida: Option<impl Read + Send + 'static>,
    lugar: String,
    espera: Duration,
) -> bool {
    let (Some(mut entrada), Some(salida)) = (entrada, salida) else {
        return false;
    };
    let (tx, respuesta) = mpsc::channel();
    let hilo = thread::Builder::new().name("tessel-vuelta".to_owned()).spawn(move || {
        // Si no lo recibe entero, se abre como siempre.
        let _ = writeln!(entrada, "{lugar}").and_then(|()| entrada.flush());
        drop(entrada);
        let _ = tx.send(leer_linea(&mut BufReader::new(salida)).as_deref() == Some(LISTO));
    });
    hilo.is_ok() && respuesta.recv_timeout(espera).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_only_taken_whole() {
        let leer = |texto: &str| leer_linea(&mut texto.as_bytes());
        assert_eq!(leer("adelante\nmás\n").as_deref(), Some("adelante"));
        // La app se cerró a media frase o sin decir nada.
        assert_eq!(leer("adelan"), None);
        assert_eq!(leer(""), None);
    }

    #[test]
    fn each_reason_survives_the_arguments() {
        for (motivo, _) in Motivo::TODOS {
            let args = ["app".to_owned(), format!("{VOLVER}{}", motivo.nombre())];
            assert_eq!(Motivo::de_argumentos(args), Some(motivo));
        }
        for otro in ["--volver=", "--volver=nada", "--demo", "termino"] {
            assert_eq!(Motivo::de_argumentos([otro.to_owned()]), None);
        }
    }

    #[test]
    fn the_app_is_back_only_when_it_says_so() {
        let probar = |dice: &'static str| {
            confirmar(Some(io::sink()), Some(dice.as_bytes()), "{}".to_owned(), Duration::from_secs(5))
        };
        assert!(probar("listo\n"));
        // Se cerró al arrancar.
        assert!(!probar(""));
        assert!(!probar("lis"));
    }

    #[test]
    fn a_hung_app_does_not_hang_the_watcher() {
        struct Colgada;
        impl Read for Colgada {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                thread::sleep(Duration::from_secs(5));
                Ok(0)
            }
        }
        let antes = Instant::now();
        assert!(!confirmar(Some(io::sink()), Some(Colgada), String::new(), Duration::from_millis(50)));
        let sin_respuesta = encargar(io::sink(), Colgada, String::new(), Duration::from_millis(50));
        assert_eq!(sin_respuesta.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(antes.elapsed() < Duration::from_secs(4));
        assert!(encargar(io::sink(), &b"listo\n"[..], String::new(), Duration::from_secs(5)).is_ok());
        assert!(encargar(io::sink(), &b""[..], String::new(), Duration::from_secs(5)).is_err());
    }

    #[test]
    fn a_failed_return_is_tried_again_a_few_times() {
        let ahora = Instant::now();
        let mut vuelta = Vuelta { motivo: Motivo::Termino, fallos: 0, desde: ahora };
        for espera in REINTENTOS {
            vuelta.fallo(Motivo::Termino);
            assert_eq!(vuelta.toca(vuelta.desde), None);
            assert_eq!(vuelta.toca(vuelta.desde + espera), Some(Motivo::Termino));
        }
        vuelta.fallo(Motivo::Termino);
        assert_eq!(vuelta.toca(vuelta.desde + Duration::from_secs(3600)), None);
        // Con ícono se queda; sin él empieza la cuenta otra vez y al final se va.
        assert!(!vuelta.perdida());
        for _ in 0..=REINTENTOS.len() {
            assert!(!vuelta.perdida());
            vuelta.fallo(Motivo::SinIcono);
        }
        assert!(vuelta.perdida());
    }

    #[test]
    fn what_the_icon_asks_is_done() {
        assert_eq!(del_icono(TrayEvent::Open, ESPERA_APP), Paso::Abrir(Motivo::Pedida));
        assert_eq!(del_icono(TrayEvent::Wake, Duration::ZERO), Paso::Abrir(Motivo::Pedida));
        // Aún espera. Hasta que avise no se quita el ícono ni se vuelve al acabar el juego.
        assert_eq!(del_icono(TrayEvent::Wake, ESPERA_APP), Paso::Esperar);
        assert_eq!(del_icono(TrayEvent::Takeover, Duration::ZERO), Paso::Salir);
        assert_eq!(del_icono(TrayEvent::Quit, Duration::ZERO), Paso::Salir);
        assert_eq!(del_icono(TrayEvent::CloseCopies, Duration::ZERO), Paso::Seguir);
        assert_eq!(del_icono(TrayEvent::Lost, Duration::ZERO), Paso::Abrir(Motivo::SinIcono));
    }
}
