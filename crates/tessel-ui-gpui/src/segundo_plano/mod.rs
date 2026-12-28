//! Quitarse de en medio mientras se juega: esconder la ventana junto al reloj cuando el juego abre,
//! gastar lo mínimo y volver cuando termina.
//!
//! - `partida`: si el juego empezó o terminó, según lo que se ve.
//! - `vigia`: el hilo que mira.
//! - `control`: qué hacer con la ventana ante cada aviso.
//! - `acomodo`: lleva cada ventana del juego a la zona de su jugador.
//! - `relevo`: cierra la app mientras se juega y deja un vigilante pequeño que la vuelve a abrir.
//! - `pausa`: detiene a los hilos de imágenes mientras no hay nada que enseñar.

pub(crate) mod acomodo;
mod control;
pub(crate) mod partida;
pub mod pausa;
pub mod relevo;
pub(crate) mod vigia;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use gpui_kit::{AnyWindowHandle, App, AsyncApp, Global, Window, WindowVisibility};
use sha2::{Digest, Sha256};
use tessel_win32_ffi::{
    background_window::{self, Place},
    hotkeys::Hotkey,
    process_list,
    single_window::{self, Raised},
    tray::{self, Tray, TrayEvent, TrayTexts},
};

use crate::state::OnLaunch;
use control::{Control, Orden};
use relevo::{Regreso, Vigilante};
use vigia::Rastro;
pub(crate) use partida::Estado;

const NOMBRE: &str = "TesselGG";

/// `varias`: hay una copia del juego por jugador, y se pueden cerrar todas a la vez.
fn textos(idioma: crate::idioma::Idioma, varias: bool) -> TrayTexts {
    TrayTexts {
        tip: NOMBRE,
        open: crate::idioma::tablero::BANDEJA_ABRIR.get(idioma),
        close: varias.then(|| crate::idioma::tablero::BANDEJA_CERRAR_COPIAS.get(idioma)),
        quit: crate::idioma::tablero::BANDEJA_SALIR.get(idioma),
    }
}

/// Cuánto se espera, ya escondida la ventana, para devolver la memoria que quedó libre.
const RECORTAR_TRAS: Duration = Duration::from_secs(2);
/// Cuánto lleva escondida cuando se intenta dejar al vigilante, y cada cuánto se vuelve a intentar si
/// había algo a medias.
const RELEVAR_TRAS: Duration = Duration::from_secs(5);
const RELEVAR_CADA: Duration = Duration::from_secs(20);
/// Lo que puede tardar otra copia en abrir su ventana, o en guardar y cerrarse.
const ABRIENDO: Duration = Duration::from_secs(10);
/// Y en enseñarla, una vez abierta.
const APARECIENDO: Duration = Duration::from_secs(2);

/// Guarda lo pendiente y devuelve lo que hace falta para volver, ya en texto. `None` si ahora no se
/// puede cerrar la app sin perder algo.
type Despedida = Box<dyn Fn(Option<Place>, &mut App) -> Option<Regreso>>;

#[derive(Default)]
struct SegundoPlano {
    control: Control,
    ventana: Option<AnyWindowHandle>,
    /// La misma ventana para Windows; en otros sistemas no hay.
    hwnd: Option<isize>,
    /// Con ella la encuentra otra copia que use los mismos datos.
    clave: String,
    icono: Option<Tray>,
    lugar: Option<Place>,
    /// La minimizó la app y no el usuario: al terminar el juego se deshace.
    minimizada_por_la_app: bool,
    /// El juego en curso, para que otro proceso lo siga mirando.
    rastro: Option<Rastro>,
    /// Con varias copias abiertas, el atajo que las cierra.
    atajo: Option<Hotkey>,
    /// Hay una copia abierta por jugador.
    varias: bool,
    /// Mientras sea verdadero, se siguen acomodando las ventanas que traía el vigilante.
    acomodando: Arc<AtomicBool>,
    /// `None` si la app no se puede cerrar y volver igual, como en una muestra.
    despedida: Option<Despedida>,
}

impl Global for SegundoPlano {}

impl SegundoPlano {
    /// Apunta el juego en curso, o que ya no hay ninguno.
    fn seguir(&mut self, rastro: Option<Rastro>) {
        self.varias = rastro.as_ref().is_some_and(Rastro::varias);
        if !self.varias {
            self.atajo = None;
        } else if self.atajo.is_none()
            && let Some(rastro) = rastro.clone()
        {
            self.atajo = Hotkey::close_copies(move || rastro.cerrar());
        }
        self.rastro = rastro;
    }
}

/// Hay varias copias del juego abiertas y se pueden cerrar juntas.
pub fn hay_copias(cx: &App) -> bool {
    cx.try_global::<SegundoPlano>().is_some_and(|plano| plano.varias)
}

/// Les pide a todas las copias que se cierren. Cada una puede guardar o preguntar antes.
pub fn cerrar_copias(cx: &mut App) {
    if let Some(rastro) = cx.default_global::<SegundoPlano>().rastro.clone().filter(|_| hay_copias(cx)) {
        cx.background_executor().spawn(async move { rastro.cerrar() }).detach();
    }
}

/// La app volvió con el juego todavía abierto: se sigue mirando para poder cerrar sus copias. No vuelve a
/// esconder la ventana.
pub fn retomar(cedido: relevo::Partidas, terminar: impl FnOnce(u64, u64, &mut App) + 'static, cx: &mut App) {
    let historial = cedido.1;
    let rastro = Rastro::retomar(cedido.0);
    let plano = cx.default_global::<SegundoPlano>();
    let turno = plano.control.turno();
    plano.seguir(Some(rastro.clone()));
    let (tx, vistas) = flume::unbounded();
    let mira = rastro.clone();
    // Termina cuando ya nadie recibe lo que ve.
    let _ = thread::Builder::new().name("tessel-partida".to_owned()).spawn(move || {
        loop {
            mira.esperar(vigia::CADA_JUGANDO);
            if tx.send((mira.mirar(), Instant::now(), crate::historial::ahora())).is_err() {
                return;
            }
        }
    });
    cx.spawn(async move |cx| {
        let mut partida = partida::Partida::en_marcha(Instant::now());
        let mut fin = None;
        while let Ok((vista, ahora, fecha)) = vistas.recv_async().await {
            if partida.ver(vista, ahora) == Some(Estado::Terminado) {
                fin = Some(fecha);
                break;
            }
            let sigue = cx.update(|app| {
                let plano = app.default_global::<SegundoPlano>();
                if plano.control.turno() != turno {
                    return false;
                }
                if plano.varias != rastro.varias() {
                    plano.seguir(Some(rastro.clone()));
                    app.refresh_windows();
                }
                true
            });
            if !sigue {
                return;
            }
        }
        cx.update(|app| {
            let plano = app.default_global::<SegundoPlano>();
            if plano.control.turno() != turno {
                return;
            }
            plano.seguir(None);
            if let Some((clave, fecha)) = historial.zip(fin) {
                terminar(clave, fecha, app);
            }
            app.refresh_windows();
        });
    })
    .detach();
}

/// Sigue con las ventanas que acomodaba el vigilante. `decir` recibe el juego, si todo está en su lugar y el texto; lo
/// que el vigilante ya dijo se repite, porque nadie lo ha visto en el tablero.
pub fn retomar_ventanas(
    cedido: acomodo::Cedido,
    jugando: bool,
    decir: impl Fn(&str, bool, String, &mut App) + 'static,
    cx: &mut App,
) {
    let juego = cedido.juego.clone();
    // Terminado el juego, que estuvieran en su lugar ya no dice nada.
    if let Some((bien, texto)) = cedido.mensaje(crate::idioma::actual()).filter(|(bien, _)| jugando || !bien) {
        decir(&juego, bien, texto, cx);
    }
    if !jugando || cedido.acabado {
        return;
    }
    let sigue = Arc::new(AtomicBool::new(true));
    cx.default_global::<SegundoPlano>().acomodando = sigue.clone();
    let (tx, avisos) = flume::unbounded();
    let vigente = sigue.clone();
    if let Err(pendiente) = acomodo::acomodar(
        cedido,
        move || sigue.load(Ordering::SeqCst),
        move |bien, texto| tx.send((bien, texto)).is_ok(),
    ) {
        pendiente.en_fondo(cx.background_executor());
    }
    cx.spawn(async move |cx| {
        while let Ok((bien, texto)) = avisos.recv_async().await {
            // Uno que quedó en la cola no habla del juego que se acaba de lanzar.
            cx.update(|app| {
                if vigente.load(Ordering::SeqCst) {
                    decir(&juego, bien, texto, app);
                }
            });
        }
    })
    .detach();
}

/// Distinta para cada carpeta de datos, así que una copia portátil no se mezcla con la instalada.
fn clave(datos: Option<&Path>) -> String {
    let Some(datos) = datos else {
        // Una sesión temporal no comparte datos con nadie.
        return format!("sesion-{}", std::process::id());
    };
    let real = ruta_real(datos);
    let texto = real.to_string_lossy();
    let texto = if cfg!(windows) { texto.to_lowercase() } else { texto.into_owned() };
    Sha256::digest(texto.as_bytes()).iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

/// La ruta sin enlaces. De una carpeta que todavía no existe se resuelve la parte que sí, para que dé
/// lo mismo antes y después de crearla.
fn ruta_real(ruta: &Path) -> PathBuf {
    let ruta = std::path::absolute(ruta).unwrap_or_else(|_| ruta.to_path_buf());
    for base in ruta.ancestors() {
        if let Ok(real) = base.canonicalize() {
            return match ruta.strip_prefix(base) {
                Ok(falta) if !falta.as_os_str().is_empty() => real.join(falta),
                _ => real,
            };
        }
    }
    ruta
}

/// Si hay otra copia escondida con esos datos, le pide que se muestre. Verdadero si ya se muestra.
pub fn mostrar_la_escondida(datos: &Path) -> bool {
    tray::wake(&clave(Some(datos)))
}

/// Si hay otra copia abierta con esos datos, la trae delante. Verdadero si esta ya no hace falta. También espera
/// a una que se está abriendo o cerrando: dos a la vez se pisarían los ajustes.
pub fn traer_la_abierta(datos: &Path) -> bool {
    let clave = clave(Some(datos));
    una_sola(
        || single_window::raise(&clave),
        || {
            // Es de este programa hasta que termine, y entonces la suelta Windows.
            single_window::claim(&clave).map(std::mem::forget).is_some()
        },
        Instant::now,
        thread::sleep,
    )
}

fn una_sola(
    traer: impl Fn() -> Raised,
    apartar: impl Fn() -> bool,
    ahora: impl Fn() -> Instant,
    dormir: impl Fn(Duration),
) -> bool {
    let inicio = ahora();
    let mut escondida = None;
    loop {
        match traer() {
            Raised::Yes => return true,
            Raised::Unusable => return false,
            Raised::Hidden => {
                if ahora() - *escondida.get_or_insert_with(&ahora) >= APARECIENDO {
                    return false;
                }
            }
            Raised::Missing => {
                if apartar() || ahora() - inicio >= ABRIENDO {
                    return false;
                }
            }
        }
        dormir(Duration::from_millis(50));
    }
}

/// Otra copia que use los mismos datos podrá encontrar esta ventana.
pub fn dejarse_encontrar(cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    // Si la abrió el vigilante, nadie la había apartado todavía.
    single_window::claim(&plano.clave).map(std::mem::forget);
    if let Some(hwnd) = plano.hwnd {
        single_window::mark(hwnd, &plano.clave);
    }
}

/// El juego que abrió la app, si sigue abierto.
pub fn juego_abierto(cx: &App) -> Option<Rastro> {
    cx.try_global::<SegundoPlano>()?.rastro.clone()
}

/// Recuerda la ventana. Hay que llamarla al crearla.
pub fn conectar(datos: Option<&Path>, window: &mut Window, cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    plano.ventana = Some(window.window_handle());
    plano.hwnd = crate::window_hwnd(window);
    plano.clave = clave(datos);
    // También cubre que el usuario la devuelva desde la barra de tareas. Al minimizarla se duerme
    // aquí y no antes: donde no se sabe si se ve, nunca se queda sin imágenes a la vista.
    window
        .observe_window_visibility(|visible, _, cx| {
            if visible == WindowVisibility::Visible {
                a_la_vista(cx);
            } else if cx.default_global::<SegundoPlano>().control.oculta() {
                dormir(cx);
            }
        })
        .detach();
    cx.on_app_quit(|cx| {
        drop(cx.default_global::<SegundoPlano>().icono.take());
        async {}
    })
    .detach();
}

/// Deja que la app se cierre mientras se juega. `despedida` prepara la vuelta.
pub fn permitir_relevo(
    despedida: impl Fn(Option<Place>, &mut App) -> Option<Regreso> + 'static,
    cx: &mut App,
) {
    cx.default_global::<SegundoPlano>().despedida = Some(Box::new(despedida));
}

/// Con la ventana escondida, deja un vigilante y cierra la app. Mientras no se pueda, sigue escondida
/// como siempre y lo vuelve a intentar.
fn relevar(turno: u64, cx: &mut App) {
    if cx.default_global::<SegundoPlano>().despedida.is_none() {
        return;
    }
    cx.spawn(async move |cx| {
        let mut espera = RELEVAR_TRAS;
        loop {
            cx.background_executor().timer(espera).await;
            espera = RELEVAR_CADA;
            let sigue = cx.update(|app| app.default_global::<SegundoPlano>().control.con_icono(turno));
            if !sigue {
                return;
            }
            let Some((clave, rastro, lugar)) = cx.update(despedirse) else { continue };
            let vigilante = cx.background_executor().spawn(async move {
                // Parado desde ya: nunca hay dos moviendo la misma ventana.
                let trabajo = acomodo::tomar_el_ultimo();
                let ventanas = trabajo.as_ref().map(|trabajo| trabajo.cedido()).filter(|cedido| !cedido.acabado);
                (Vigilante::abrir(clave, crate::idioma::actual(), rastro.ceder(), ventanas, lugar), trabajo)
            });
            let (vigilante, trabajo) = vigilante.await;
            let fondo = cx.background_executor().clone();
            let seguir = move || {
                if let Some(trabajo) = &trabajo
                    && let Err(pendiente) = trabajo.seguir()
                {
                    pendiente.en_fondo(&fondo);
                }
            };
            let vigilante = match vigilante {
                Ok(vigilante) => vigilante,
                // Sin vigilante la app sigue haciendo su trabajo: no se insiste.
                Err(error) => {
                    seguir();
                    return crate::fallos::anotar(&format!("the watcher did not start: {error}"));
                }
            };
            let sobra = cx.update(|app| {
                // Mientras tanto terminó el juego, o alguien pidió ver la ventana.
                if !app.default_global::<SegundoPlano>().control.con_icono(turno) {
                    seguir();
                    return Some(vigilante);
                }
                if vigilante.adelante() {
                    app.quit();
                } else {
                    seguir();
                }
                None
            });
            if let Some(vigilante) = sobra {
                cx.background_executor().spawn(async move { vigilante.cancelar() }).detach();
            }
            return;
        }
    })
    .detach();
}

fn despedirse(cx: &mut App) -> Option<(String, Rastro, Regreso)> {
    let plano = cx.default_global::<SegundoPlano>();
    let (clave, rastro, lugar) = (plano.clave.clone(), plano.rastro.clone()?, plano.lugar);
    // Fuera del estado global: guardar puede necesitarlo.
    let despedida = plano.despedida.take()?;
    let texto = despedida(lugar, cx);
    cx.default_global::<SegundoPlano>().despedida = Some(despedida);
    Some((clave, rastro, texto?))
}

/// Empieza un lanzamiento: los avisos de los anteriores dejan de contar.
pub fn nuevo_turno(cx: &mut App) -> u64 {
    let plano = cx.default_global::<SegundoPlano>();
    plano.seguir(None);
    plano.acomodando.store(false, Ordering::SeqCst);
    plano.control.lanzar()
}

/// El del último lanzamiento.
pub fn turno(cx: &mut App) -> u64 {
    cx.default_global::<SegundoPlano>().control.turno()
}

/// Atiende un cambio del juego lanzado en `turno`. Verdadero si es el último y ya terminó, o si se cerró la última
/// de sus copias.
pub fn aviso(turno: u64, estado: Estado, rastro: Rastro, ajuste: OnLaunch, cx: &mut App) -> bool {
    let mut acabo = false;
    let plano = cx.default_global::<SegundoPlano>();
    if turno == plano.control.turno() {
        let habia = plano.varias;
        plano.seguir((!estado.es_final()).then_some(rastro));
        acabo = estado.es_final() || habia && !plano.varias;
        if plano.varias != habia {
            cx.refresh_windows();
        }
    }
    let plano = cx.default_global::<SegundoPlano>();
    match plano.control.aviso(turno, estado, ajuste) {
        Orden::Nada => {}
        Orden::PonerIcono => poner_icono(turno, cx),
        Orden::Minimizar => minimizar(cx),
        Orden::Volver => volver(false, cx),
    }
    acabo
}

/// Dice algo mientras se juega sin quitarle el foco al juego. A la vista no hace falta: ya se lee en el
/// tablero.
pub fn avisar(texto: &str, cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    if let Some(icono) = &plano.icono {
        icono.notify(NOMBRE, texto);
    } else if plano.control.oculta()
        && let Some(ventana) = plano.ventana
    {
        let _ = ventana.update(cx, |_, window, _| window.request_attention());
    }
}

/// Pone el ícono sin detener la interfaz y, solo si quedó puesto, esconde la ventana.
fn poner_icono(turno: u64, cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    let (clave, varias) = (plano.clave.clone(), plano.varias);
    let (tx, eventos) = flume::unbounded();
    let textos = textos(crate::idioma::actual(), varias);
    let icono = cx.background_executor().spawn(async move {
        Tray::show(&clave, textos, move |evento| {
            let _ = tx.send(evento);
        })
    });
    cx.spawn(async move |cx| {
        let icono = icono.await.ok();
        let sigue = cx.update(|app| {
            let plano = app.default_global::<SegundoPlano>();
            plano.control.espera_icono(turno).then_some(plano.hwnd)
        });
        // El juego terminó, se lanzó otro o alguien pidió ver la ventana mientras tanto.
        let Some(hwnd) = sigue else {
            soltar_icono(icono, cx);
            return;
        };
        // Fuera de `update`: Windows avisa a la ventana antes de volver.
        let lugar = icono.as_ref().and(hwnd).and_then(background_window::hide);
        let escondida = lugar.is_some();
        cx.update(|app| {
            let plano = app.default_global::<SegundoPlano>();
            plano.control.icono_puesto(escondida);
            if escondida {
                plano.lugar = lugar;
                plano.minimizada_por_la_app = false;
                plano.icono = icono;
                dormir(app);
                relevar(turno, app);
            } else {
                soltar_icono(icono, &app.to_async());
                minimizar(app);
            }
        });
        while let Ok(evento) = eventos.recv_async().await {
            cx.update(|app| del_icono(evento, app));
        }
    })
    .detach();
}

/// Quitarlo puede esperar al Explorador: no se hace en el hilo de la interfaz.
fn soltar_icono(icono: Option<Tray>, cx: &AsyncApp) {
    if let Some(icono) = icono {
        cx.background_executor().spawn(async move { drop(icono) }).detach();
    }
}

fn del_icono(evento: TrayEvent, cx: &mut App) {
    match evento {
        TrayEvent::Open | TrayEvent::Wake => mostrar(cx),
        TrayEvent::Takeover => {}
        TrayEvent::CloseCopies => cerrar_copias(cx),
        TrayEvent::Quit => {
            // Pasa por el cierre normal, que guarda y puede avisar de un problema.
            if let Some(hwnd) = cx.default_global::<SegundoPlano>().hwnd {
                background_window::request_close(hwnd);
            }
        }
        TrayEvent::Lost => {
            let plano = cx.default_global::<SegundoPlano>();
            if !plano.control.icono_perdido() {
                return;
            }
            let (icono, hwnd) = (plano.icono.take(), plano.hwnd);
            let ya_minimizada = hwnd.is_some_and(background_window::is_minimized);
            plano.minimizada_por_la_app = !ya_minimizada;
            cx.spawn(async move |cx| {
                if let Some(hwnd) = hwnd
                    && !background_window::show_minimized(hwnd)
                {
                    // Sin el ícono no habría cómo llegar a ella.
                    background_window::show(hwnd, None, false, true);
                }
                soltar_icono(icono, cx);
            })
            .detach();
        }
    }
}

/// La trae delante porque el usuario lo pidió.
fn mostrar(cx: &mut App) {
    cx.default_global::<SegundoPlano>().control.pedir_vista();
    volver(true, cx);
}

/// Tiene algo que decir antes de cerrarse: si no se veía, la trae delante, y si iba a esconderse, no.
pub fn mostrar_si_oculta(cx: &mut App) {
    if cx.default_global::<SegundoPlano>().control.pedir_vista() {
        volver(true, cx);
    }
}

fn minimizar(cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    let ya_minimizada = plano.hwnd.is_some_and(background_window::is_minimized);
    plano.minimizada_por_la_app = !ya_minimizada;
    let ventana = plano.ventana;
    if ya_minimizada {
        dormir(cx);
    } else if let Some(ventana) = ventana {
        let _ = ventana.update(cx, |_, window, _| window.minimize_window());
    }
}

/// Devuelve la ventana a su sitio. Si no la pidió el usuario, no le quita el foco a otra aplicación.
fn volver(pedida: bool, cx: &mut App) {
    despertar(cx);
    let plano = cx.default_global::<SegundoPlano>();
    let (icono, lugar) = (plano.icono.take(), plano.lugar.take());
    let desminimizar = std::mem::take(&mut plano.minimizada_por_la_app);
    let (hwnd, ventana) = (plano.hwnd, plano.ventana);
    cx.spawn(async move |cx| {
        if let Some(hwnd) = hwnd {
            let activar = pedida || background_window::focus_is_free();
            // Una que el usuario ya había minimizado se queda así, salvo que él la pida.
            let activar = activar && (pedida || desminimizar || !background_window::is_minimized(hwnd));
            let vuelve = background_window::show(hwnd, lugar, activar, desminimizar)
                || background_window::show_minimized(hwnd);
            if !vuelve && icono.is_some() {
                // Sigue escondida: sin el ícono no habría cómo llegar a ella.
                cx.update(|app| {
                    let plano = app.default_global::<SegundoPlano>();
                    plano.control.icono_puesto(true);
                    (plano.icono, plano.lugar) = (icono, lugar);
                });
                return;
            }
        } else if let Some(ventana) = ventana {
            // Aquí no se puede restaurar sin quitar el foco: solo se avisa.
            let _ = ventana.update(cx, |_, window, _| {
                if pedida { window.activate_window() } else { window.request_attention() }
            });
        }
        soltar_icono(icono, cx);
    })
    .detach();
}

/// La ventana volvió por cualquier camino: nada debe quedar en pausa ni sobrar un ícono.
fn a_la_vista(cx: &mut App) {
    let plano = cx.default_global::<SegundoPlano>();
    if !plano.control.a_la_vista() {
        if pausa::activa() {
            despertar(cx);
        }
        return;
    }
    plano.minimizada_por_la_app = false;
    plano.lugar = None;
    let icono = plano.icono.take();
    soltar_icono(icono, &cx.to_async());
    despertar(cx);
}

/// Sin ventana no se preparan imágenes, y las que había se sueltan: siguen en la caché del disco.
fn dormir(cx: &mut App) {
    pausa::poner(true);
    let imagenes = crate::views::artwork::release_images()
        .into_iter()
        .chain(crate::teso::imagenes::vaciar())
        .chain(crate::ambientes::imagenes::vaciar());
    for imagen in imagenes {
        cx.drop_image(imagen, None);
    }
    // El dibujo que había ya no tiene imágenes: el primero al volver tiene que ser nuevo.
    cx.refresh_windows();
    // Las imágenes se sueltan al dibujar y los hilos terminan la que tenían: después se devuelve.
    let espera = cx.background_executor().timer(RECORTAR_TRAS);
    cx.background_executor()
        .spawn(async move {
            espera.await;
            if pausa::activa() {
                process_list::release_memory();
            }
        })
        .detach();
}

fn despertar(cx: &mut App) {
    pausa::poner(false);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_data_folder_has_its_own_key() {
        let dir = tempfile::tempdir().unwrap();
        let (una, otra) = (dir.path().join("una"), dir.path().join("otra"));
        std::fs::create_dir_all(&una).unwrap();
        std::fs::create_dir_all(&otra).unwrap();
        assert_eq!(clave(Some(&una)), clave(Some(&dir.path().join("otra/../una"))));
        assert_ne!(clave(Some(&una)), clave(Some(&otra)));
        assert_ne!(clave(None), clave(Some(&una)));
        // La primera vez la carpeta todavía no existe: al crearla sigue siendo la misma.
        let nueva = dir.path().join("Por crear/datos");
        let antes = clave(Some(&nueva));
        assert_ne!(antes, clave(Some(dir.path())));
        std::fs::create_dir_all(&nueva).unwrap();
        assert_eq!(clave(Some(&nueva)), antes);
        // Nadie escondido con esos datos: se abre una copia normal.
        assert!(!mostrar_la_escondida(&una));
    }

    #[test]
    fn a_second_copy_waits_for_the_first_and_never_for_long() {
        use std::cell::Cell;
        let inicio = Instant::now();
        // Lo que se ve en cada momento, y desde cuándo está libre: si esta copia sobra, y a los cuántos ms.
        let probar = |traer: &dyn Fn(u64) -> Raised, libre: u64| {
            let reloj = Cell::new(Duration::ZERO);
            let ms = || reloj.get().as_millis() as u64;
            let sobra = una_sola(
                || traer(ms()),
                || ms() >= libre,
                || inicio + reloj.get(),
                |espera| reloj.set(reloj.get() + espera),
            );
            (sobra, ms())
        };
        const NUNCA: u64 = u64::MAX;
        assert_eq!(probar(&|_| Raised::Missing, 0), (false, 0));
        assert_eq!(probar(&|_| Raised::Yes, NUNCA), (true, 0));
        // Dos clics seguidos: la primera todavía no tiene ventana.
        let tarda = |ms: u64| match ms {
            0..900 => Raised::Missing,
            900..1000 => Raised::Hidden,
            _ => Raised::Yes,
        };
        assert_eq!(probar(&tarda, NUNCA), (true, 1000));
        // La primera se estaba cerrando.
        assert_eq!(probar(&|_| Raised::Missing, 700), (false, 700));
        // No contesta, no aparece o no se ve: se abre esta.
        assert_eq!(probar(&|_| Raised::Unusable, NUNCA), (false, 0));
        assert_eq!(probar(&|_| Raised::Missing, NUNCA), (false, 10_000));
        assert_eq!(probar(&|_| Raised::Hidden, NUNCA), (false, 2_000));
    }
}
