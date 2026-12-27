//! Pantalla dividida: abre una copia del juego por jugador y prepara el sitio de cada ventana.

use std::{
    path::{Path, PathBuf},
    process::Child,
};

use tessel_core::split_screen::{Monitor, Origin, Rect, SplitLayouts};
use tessel_handlers::{
    apply::{Launch, launch_options, separates_saves},
    format::Seat,
};

use crate::{
    handlers::{Carpetas, Fallo},
    idioma::{Idioma, dividida, errores, handlers as i18n},
    segundo_plano::acomodo::Acomodo,
};

/// Cómo se reparte la pantalla en un lanzamiento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reparto {
    pub jugadores: u8,
    /// Dónde están los acomodos guardados. Sin ella se usan partes iguales.
    pub carpeta: Option<PathBuf>,
}

/// Las variables con que se abre una copia, además de las de siempre.
pub(super) type Entorno = Vec<(&'static str, PathBuf)>;

/// Lo que se abrió.
pub(super) struct Copias {
    pub hijos: Vec<Child>,
    pub mensaje: String,
    pub acomodo: Acomodo,
    /// Lo que hay que seguir diciendo cuando las ventanas estén en su lugar.
    pub aviso: Option<String>,
}

/// La zona de cada jugador, en su orden, y lo que haya que avisar.
fn zonas(
    idioma: Idioma,
    juego: &str,
    reparto: &Reparto,
    pantallas: Option<Vec<Monitor>>,
) -> Result<(Vec<Rect>, Option<String>), String> {
    let pantallas = pantallas.ok_or(dividida::NO_SE_VEN_PANTALLAS.get(idioma))?;
    let (guardados, aviso) = SplitLayouts::open_typed(reparto.carpeta.as_deref());
    let aviso = aviso.map(|aviso| errores::aviso_apertura_dividida(idioma, &aviso));
    let acomodo = guardados
        .layout_for(juego, reparto.jugadores, &pantallas)
        .ok_or(dividida::SIN_ACOMODO.get(idioma))?;
    let adaptado = (acomodo.origin == Origin::Adapted)
        .then(|| dividida::AVISO_ACOMODO_AJUSTADO.get(idioma).to_owned());
    let mut zonas = acomodo.layout.desktop_zones();
    zonas.sort_by_key(|(jugador, _)| *jugador);
    Ok((zonas.into_iter().map(|(_, zona)| zona).collect(), juntar(aviso, adaptado)))
}

fn juntar(uno: Option<String>, otro: Option<String>) -> Option<String> {
    [uno, otro].into_iter().flatten().reduce(|todo, otro| format!("{todo} {otro}"))
}

/// Si el handler separa las partidas, abrir sin sus opciones las juntaría.
pub(super) fn opciones(
    idioma: Idioma,
    reparto: &Reparto,
    juego: Option<&Path>,
    programa: Option<&Path>,
) -> Result<(Option<Launch>, Option<String>), String> {
    let (Some(datos), Some(juego), Some(programa)) = (&reparto.carpeta, juego, programa) else {
        return Ok((None, None));
    };
    let store = Carpetas::en(datos).respaldos;
    match launch_options(juego, &store, programa, reparto.jugadores) {
        Ok(opciones) => Ok((opciones, None)),
        Err(error) if separates_saves(juego, &store).unwrap_or(true) => {
            Err(i18n::sin_separar(idioma, &Fallo::Juego(error)))
        }
        Err(error) => Ok((None, Some(i18n::sin_opciones(idioma, &Fallo::Juego(error))))),
    }
}

/// Lo que cambia de una copia a otra.
fn puesto(indice: usize, total: usize, zona: Rect) -> Seat {
    Seat {
        player: indice as u8 + 1,
        players: total as u8,
        width: zona.w.max(0) as u32,
        height: zona.h.max(0) as u32,
        x: zona.x,
        y: zona.y,
    }
}

/// Abre una copia por jugador con `abrir`, que recibe las opciones de cada una. No abre ninguna si no
/// sabe dónde ponerlas. Si alguna falla después de la primera, las abiertas se quedan y se dice.
pub(super) fn abrir_copias(
    idioma: Idioma,
    juego: &str,
    titulo: &str,
    reparto: &Reparto,
    pantallas: Option<Vec<Monitor>>,
    (opciones, sin_opciones): (Option<Launch>, Option<String>),
    abrir: impl Fn(&[String], &Entorno) -> Result<Child, String>,
) -> Result<Copias, String> {
    let (zonas, mut aviso) = zonas(idioma, juego, reparto, pantallas)
        .map_err(|motivo| dividida::no_se_lanzo_dividida(idioma, titulo, &motivo))?;
    aviso = juntar(aviso, sin_opciones);
    let total = zonas.len();
    let mut acomodo = Acomodo::default();
    let mut hijos = Vec::with_capacity(total);
    for (i, zona) in zonas.into_iter().enumerate() {
        let argumentos = opciones.as_ref().map(|opciones| opciones.arguments(&puesto(i, total, zona)));
        // Sin su carpeta no se abre: pisaría las partidas de otro.
        let carpetas = match (&opciones, &reparto.carpeta) {
            (Some(opciones), Some(datos)) => opciones
                .save_folders(&datos.join("partidas"), i as u8 + 1)
                .map_err(|error| dividida::sin_carpeta_de_partidas(idioma, &error.to_string())),
            _ => Ok(Entorno::new()),
        };
        match carpetas.and_then(|carpetas| abrir(&argumentos.unwrap_or_default(), &carpetas)) {
            Ok(hijo) => {
                acomodo.agregar(&hijo, zona);
                hijos.push(hijo);
            }
            Err(motivo) if hijos.is_empty() => return Err(motivo),
            Err(motivo) => {
                let parcial = dividida::copias_abiertas(idioma, hijos.len(), total, &motivo);
                aviso = juntar(aviso, Some(parcial));
                break;
            }
        }
    }
    let mensaje = dividida::lanzado_dividida(idioma, titulo, hijos.len());
    let mensaje = juntar(aviso.clone(), Some(mensaje)).unwrap_or_default();
    Ok(Copias { hijos, mensaje, acomodo, aviso })
}

/// Un juego que solo se abre desde su tienda no se puede abrir dos veces.
pub(super) fn sin_programa(
    idioma: Idioma,
    titulo: &str,
    tienda: &str,
    programa: Option<&Path>,
) -> Result<(), String> {
    if programa.is_some_and(Path::exists) {
        return Ok(());
    }
    let motivo = dividida::solo_desde_tienda(idioma, tienda);
    Err(dividida::no_se_lanzo_dividida(idioma, titulo, &motivo))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tessel_core::split_screen::{Layout, Template};
    use tessel_handlers::{
        apply::{apply, plan},
        format::Handler,
    };

    fn pantallas() -> Vec<Monitor> {
        let una = |id: &str, x, primary| Monitor { id: id.to_owned(), x, y: 0, w: 1920, h: 1080, primary };
        vec![una("a", 0, true), una("b", 1920, false)]
    }

    fn reparto(carpeta: Option<&Path>) -> Reparto {
        Reparto { jugadores: 2, carpeta: carpeta.map(Path::to_owned) }
    }

    #[test]
    fn the_saved_layout_gives_each_player_a_zone() {
        let dir = tempfile::tempdir().unwrap();
        let mitades = [Rect { x: 0, y: 0, w: 960, h: 1080 }, Rect { x: 960, y: 0, w: 960, h: 1080 }];
        assert_eq!(zonas(Idioma::Es, "juego", &reparto(None), Some(pantallas())), Ok((mitades.to_vec(), None)));

        let mut layout = Layout::equal(&pantallas(), 2).unwrap();
        assert!(layout.apply(Template::PerMonitor, 0) && layout.swap(0, 1));
        SplitLayouts::open(Some(dir.path())).0.save("juego", &layout).unwrap();
        let entera = |x| Rect { x, y: 0, w: 1920, h: 1080 };
        let guardado = zonas(Idioma::Es, "juego", &reparto(Some(dir.path())), Some(pantallas()));
        assert_eq!(guardado, Ok((vec![entera(1920), entera(0)], None)));
        // Falta una pantalla: caben los dos y se avisa.
        let (ajustado, aviso) =
            zonas(Idioma::Es, "juego", &reparto(Some(dir.path())), Some(pantallas()[..1].to_vec())).unwrap();
        assert!(ajustado.len() == 2 && ajustado.iter().all(|zona| zona.x < 1920));
        assert!(aviso.unwrap().contains("pantallas cambiaron"));
        // Otro juego no lo hereda.
        assert_eq!(zonas(Idioma::Es, "otro", &reparto(Some(dir.path())), Some(pantallas())).unwrap().0, mitades);
    }

    #[test]
    fn nothing_opens_without_knowing_the_screens() {
        let abiertas = Cell::new(0);
        let result = abrir_copias(Idioma::Es, "juego", "Juego", &reparto(None), None, (None, None), |_, _| {
            abiertas.set(abiertas.get() + 1);
            Err("no".to_owned())
        });
        assert!(result.err().unwrap().contains("no se pueden ver tus pantallas"));
        assert_eq!(abiertas.get(), 0);
        // La primera falla: no se insiste con las demás.
        let result = abrir_copias(Idioma::Es, "juego", "Juego", &reparto(None), Some(pantallas()), (None, None), |_, _| {
            abiertas.set(abiertas.get() + 1);
            Err("no".to_owned())
        });
        assert_eq!((result.err().as_deref(), abiertas.get()), (Some("no"), 1));
    }

    #[test]
    fn a_copy_that_fails_later_is_told_and_the_others_stay() {
        let dormir = || {
            let (programa, args): (_, &[&str]) =
                if cfg!(windows) { ("ping", &["-n", "30", "127.0.0.1"]) } else { ("sleep", &["30"]) };
            std::process::Command::new(programa).args(args).stdout(std::process::Stdio::null()).spawn()
        };
        let vez = Cell::new(0);
        let sin = (None, Some("Sin opciones.".to_owned()));
        let mut copias = abrir_copias(Idioma::Es, "juego", "Juego", &reparto(None), Some(pantallas()), sin, |_, _| {
            vez.set(vez.get() + 1);
            if vez.get() == 1 { dormir().map_err(|error| error.to_string()) } else { Err("falló".into()) }
        })
        .unwrap_or_else(|motivo| panic!("{motivo}"));
        let abiertas = copias.hijos.len();
        for hijo in &mut copias.hijos {
            let _ = hijo.kill();
            let _ = hijo.wait();
        }
        assert_eq!(abiertas, 1);
        assert!(copias.aviso.unwrap().starts_with("Sin opciones. Solo se abrieron 1 de 2 copias. falló"));
    }

    /// Un intérprete del sistema hace de juego: escribe con qué opciones lo abrieron.
    #[test]
    fn each_copy_receives_the_options_accepted_for_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let (juego, datos) = (dir.path().join("Mi juego"), dir.path().join("datos"));
        let exe = juego.join("juego.exe");
        std::fs::create_dir(&juego).unwrap();
        let (interprete, primero, aqui) = if cfg!(windows) {
            (PathBuf::from(std::env::var_os("ComSpec").unwrap()), r#""/D", "/C""#, "%APPDATA%")
        } else {
            (PathBuf::from("/bin/sh"), r#""-c""#, "$APPDATA")
        };
        std::fs::copy(interprete, &exe).unwrap();
        let texto = format!(
            r#"formato = 1
id = "prueba"
version = "1.0.0"
autor = "TesselGG"
licencia = "CC0-1.0"
permisos = ["opciones", "separar-partidas"]
partidas = "separadas"
argumentos = [{primero}, "echo {{x}},{{y}} {{ancho}}x{{alto}} {{jugador}}/{{jugadores}} {aqui} > copia{{jugador}}.txt"]

[nombre]
en = "Test"
es = "Prueba"

[juego]
programa = "juego.exe"
jugadores = [2, 4]
"#
        );
        let handler = Handler::parse(&texto).unwrap();
        let listo = plan(&handler, &juego, 2).unwrap();
        let con = |jugadores| Reparto { jugadores, carpeta: Some(datos.clone()) };
        let aceptadas = |jugadores| opciones(Idioma::Es, &con(jugadores), Some(&juego), Some(&exe));
        // Agregarlo o verlo no basta: solo cuenta lo aplicado.
        assert_eq!(aceptadas(2), Ok((None, None)));
        apply(&listo, &Carpetas::en(&datos).respaldos).unwrap();

        let copias = abrir_copias(Idioma::Es, "juego", "Juego", &con(2), Some(pantallas()), aceptadas(2).unwrap(), |args, entorno| {
            let abierto = super::super::open_game(
                "Juego",
                &tessel_core::scanners::GameSource::LocalCustom,
                Some(&juego),
                Some(&exe),
                None,
                "",
                args,
                entorno,
            );
            abierto.map(|(hijo, _)| hijo.unwrap())
        })
        .unwrap_or_else(|motivo| panic!("{motivo}"));
        assert_eq!((copias.hijos.len(), copias.aviso), (2, None));
        for mut hijo in copias.hijos {
            assert!(hijo.wait().unwrap().success());
        }
        let salida = |n| std::fs::read_to_string(juego.join(format!("copia{n}.txt"))).unwrap().trim().to_owned();
        // El primero guarda donde siempre; el segundo, en su carpeta.
        assert!(salida(1).starts_with("0,0 960x1080 1/2") && !salida(1).contains("jugador-"));
        assert!(salida(2).starts_with("960,0 960x1080 2/2") && salida(2).contains("jugador-2"));
        assert!(datos.join("partidas/prueba/jugador-2/Documents").is_dir());

        let abiertas = Cell::new(0);
        let abrir = || aceptadas(3).and_then(|opciones| {
            abrir_copias(Idioma::Es, "juego", "Juego", &con(3), Some(pantallas()), opciones, |args, entorno| {
                abiertas.set(abiertas.get() + 1);
                assert!(args.is_empty() && entorno.is_empty());
                std::process::Command::new(&exe)
                    .args(if cfg!(windows) { ["/C", "exit"] } else { ["-c", "exit"] })
                    .spawn().map_err(|error| error.to_string())
            })
        });
        let error = abrir().err().unwrap();
        assert_eq!(abiertas.get(), 0);
        assert!(error.contains("para 2 jugadores y ahora son 3") && error.contains("deshazlo"));

        let store = Carpetas::en(&datos).respaldos;
        tessel_handlers::apply::undo(&juego, &store, false).unwrap();
        let texto = texto.replace(", \"separar-partidas\"", "").replace("partidas = \"separadas\"", "");
        let handler = Handler::parse(&texto).unwrap();
        apply(&plan(&handler, &juego, 2).unwrap(), &store).unwrap();
        let copias = abrir().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(copias.hijos.len(), 3);
        assert!(copias.aviso.unwrap().contains("para 2 jugadores y ahora son 3"));
        for mut hijo in copias.hijos {
            assert!(hijo.wait().unwrap().success());
        }
    }

    #[test]
    fn a_game_without_its_own_program_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("juego.exe");
        assert!(sin_programa(Idioma::Es, "Juego", "Steam", Some(&exe)).unwrap_err().contains("desde Steam"));
        std::fs::write(&exe, b"x").unwrap();
        assert!(sin_programa(Idioma::Es, "Juego", "Steam", Some(&exe)).is_ok());
        assert!(sin_programa(Idioma::Es, "Juego", "Steam", None).is_err());
    }
}
