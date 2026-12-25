use std::{collections::BTreeSet, fs, path::Path};

use super::{
    carga::{carpeta, copia_lista},
    carpeta::Carpeta,
    contraste::{TEXTO, Tintas, contraste, luminancia},
    *,
};
use crate::idioma::Idioma;
use crate::views::theme::mix;

fn cargar(dir: Option<&Path>) -> Catalogo {
    super::carga::cargar(dir, Idioma::Es)
}

fn preparar(dir: &Path) -> Result<(), String> {
    super::carga::preparar(dir, Idioma::Es)
}

fn duplicar(dir: &Path, catalogo: &Catalogo, id: &AmbienteId) -> Result<AmbienteId, String> {
    super::carga::duplicar(dir, catalogo, id, Idioma::Es)
}

const GUIA: &str = include_str!("../../../../docs/ambientes.md");

/// El primer bloque TOML de la guía: el ejemplo completo.
fn ejemplo() -> String {
    let guia = GUIA.replace("\r\n", "\n");
    let (_, resto) = guia
        .split_once("```toml\n")
        .expect("la guía trae un ejemplo");
    resto
        .split_once("```")
        .expect("el ejemplo se cierra")
        .0
        .to_owned()
}

/// El ejemplo con la línea de `campo` cambiada, y el número de esa línea.
fn cambiar(campo: &str, nueva: &str) -> (String, usize) {
    let base = ejemplo();
    let posicion = base
        .lines()
        .position(|l| l.split_once('=').is_some_and(|(c, _)| c.trim() == campo))
        .unwrap_or_else(|| panic!("falta {campo}"));
    let lineas: Vec<_> = base
        .lines()
        .enumerate()
        .map(|(i, linea)| if i == posicion { nueva } else { linea })
        .collect();
    (lineas.join("\n"), posicion + 1)
}

fn con_id(id: &str) -> String {
    cambiar("id", &format!("id = \"{id}\"")).0
}

fn error(toml: &str) -> String {
    match Ambiente::leer(toml, Idioma::Es) {
        Ok(_) => panic!("se aceptó:\n{toml}"),
        Err(error) => error,
    }
}

fn textos(p: &ThemePalette) -> [u32; 6] {
    [p.ink, p.ink_muted, p.accent_text, p.ok, p.warn, p.danger]
}

#[test]
fn the_guide_example_is_valid_and_readable() {
    let ambiente = Ambiente::leer(&ejemplo(), Idioma::Es).unwrap();
    assert!(ambiente.avisos.is_empty(), "{:?}", ambiente.avisos);
    assert_eq!(ambiente.variantes().count(), 2);
}

#[test]
fn the_guide_lists_every_choice() {
    fn falta<T: Serialize>(opciones: &[T]) -> Vec<String> {
        opciones
            .iter()
            .map(|opcion| serde_json::to_value(opcion).unwrap())
            .map(|valor| format!("`{}`", valor.as_str().unwrap()))
            .filter(|opcion| !GUIA.contains(opcion))
            .collect()
    }
    let faltan = [
        falta(Trazo::TODAS),
        falta(Esquinas::TODAS),
        falta(Sombra::TODAS),
        falta(Textura::TODAS),
        falta(Adorno::TODAS),
        falta(Fondo::TODAS),
        falta(Movimiento::TODAS),
    ]
    .concat();
    assert!(faltan.is_empty(), "{faltan:?}");
}

#[test]
fn the_fourteen_are_the_known_ids_in_order() {
    let catalogo = Catalogo::de_fabrica();
    let nombres: Vec<_> = catalogo
        .ambientes
        .iter()
        .map(|a| (a.id().as_str(), a.nombre(Idioma::Es)))
        .collect();
    assert_eq!(
        nombres,
        [
            ("Estandar", "Estándar"),
            ("RetroTv", "Retro TV"),
            ("Solarpunk", "Solarpunk"),
            ("Cyberpunk", "Cyberpunk"),
            ("Anime", "Anime"),
            ("Vaporwave", "Vaporwave"),
            ("FosforoVerde", "Fósforo verde"),
            ("HoraDorada", "Hora dorada"),
            ("PlanoTecnico", "Plano técnico"),
            ("Serigrafia", "Serigrafía"),
            ("AuroraBoreal", "Aurora boreal"),
            ("Celuloide", "Celuloide"),
            ("ConsolaPortatil", "Consola portátil"),
            ("TintaJaponesa", "Tinta japonesa"),
        ]
    );
    // Cada uno tiene su propia escena y su propio remate.
    let distintos = |f: fn(&Estilo) -> String| {
        let vistos: BTreeSet<_> = catalogo
            .ambientes
            .iter()
            .map(|a| f(&a.datos.estilo))
            .collect();
        vistos.len()
    };
    assert_eq!(distintos(|e| format!("{:?}", e.fondo)), 14);
    assert_eq!(distintos(|e| format!("{:?}", e.adorno)), 14);
}

#[test]
fn factory_contrast_is_enough_in_every_variant() {
    assert!((contraste(0x000000, 0xFFFFFF) - 21.).abs() < 0.01);
    for ambiente in Catalogo::de_fabrica().ambientes {
        assert!(
            ambiente.avisos.is_empty(),
            "{}: {:?}",
            ambiente.nombre(Idioma::Es),
            ambiente.avisos
        );
    }
}

#[test]
fn inks_never_lower_the_contrast_in_any_mixture() {
    let brillantes = [
        0xFF0000, 0x00FF00, 0x0000FF, 0xFFFFFF, 0x000000, 0xFFE000, 0x00E0FF,
    ];
    for ambiente in Catalogo::de_fabrica().ambientes {
        for oscuro in ambiente.variantes() {
            let p = ambiente.paleta(oscuro);
            for base in [p.bg, p.surface] {
                let tintas = Tintas::new(base, &p);
                let colores = brillantes.map(|color| tintas.tinta(color, 1.));
                for a in colores {
                    for b in colores.into_iter().chain([base]) {
                        for t in [0., 0.25, 0.5, 0.75] {
                            let fondo = mix(a, b, t);
                            for texto in textos(&p) {
                                assert!(
                                    contraste(texto, fondo) >= TEXTO,
                                    "{} {fondo:06x}",
                                    ambiente.nombre(Idioma::Es)
                                );
                            }
                        }
                    }
                }
                // Y aun así se ven.
                assert!(
                    colores
                        .iter()
                        .any(|c| (luminancia(*c) - luminancia(base)).abs() > 0.005)
                );
            }
        }
    }
}

#[test]
fn without_a_safe_base_there_are_no_inks() {
    let mut p = Catalogo::de_fabrica().ambientes[0].paleta(false);
    (p.bg, p.surface, p.surface_2, p.mat_bg) = (0xF90000, 0xF90000, 0xF90000, 0xF90000);
    (p.ink, p.ink_muted, p.accent_text) = (0, 0, 0);
    (p.ok, p.warn, p.danger) = (0, 0, 0);
    (p.border, p.accent) = (0x00FF00, 0x00FF00);
    // El texto se lee sobre el fondo, pero a mitad de camino hacia el verde ya no.
    assert!(contraste(0, p.bg) >= TEXTO);
    assert!((1..100).any(|t| contraste(0, mix(p.bg, 0x00FF00, t as f32 / 100.)) < TEXTO));
    let tintas = Tintas::new(p.bg, &p);
    for color in [0x00FF00, 0xFFFFFF, 0x000000, 0x0000FF] {
        for t in [0., 0.3, 1.] {
            assert_eq!(tintas.tinta(color, t), p.bg);
        }
    }
}

#[test]
fn a_copy_never_takes_an_id_that_arrived_after_loading() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = &carpeta(raiz.path());
    preparar(dir).unwrap();
    let viejo = cargar(Some(dir));
    // Llegan después: uno con el id de la primera copia y otro nombre de archivo, uno ilegible y
    // uno con el nombre de archivo de la segunda.
    fs::write(dir.join("otro.toml"), con_id("RetroTv-copia")).unwrap();
    fs::write(dir.join("roto.toml"), "id = ").unwrap();
    fs::write(dir.join("RetroTv-copia-2.toml"), con_id("distinto")).unwrap();
    let nuevo = duplicar(dir, &viejo, &AmbienteId::RETRO_TV).unwrap();
    assert_eq!(nuevo.as_str(), "RetroTv-copia-3");
    let ahora = cargar(Some(dir));
    assert_eq!(ahora.ambientes.len(), 17);
    // Solo el ilegible: nadie perdió su id.
    assert_eq!(ahora.danados.len(), 1);
    assert_eq!(ahora.danados[0].archivo, "roto.toml");
}

#[test]
fn a_copy_is_used_only_if_its_own_file_was_the_one_accepted() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = &carpeta(raiz.path());
    let nuevo = duplicar(dir, &cargar(None), &AmbienteId::RETRO_TV).unwrap();
    assert!(copia_lista(&cargar(Some(dir)), &nuevo));
    // Otro archivo con el mismo id llega antes de recargar, y va primero en la carpeta.
    fs::write(dir.join("A.toml"), con_id(nuevo.as_str())).unwrap();
    let ahora = cargar(Some(dir));
    assert!(ahora.buscar(&nuevo).is_some() && !copia_lista(&ahora, &nuevo));
    assert_eq!(ahora.danados[0].archivo, "RetroTv-copia.toml");
    assert!(!copia_lista(&cargar(None), &nuevo));
}

#[test]
fn a_failed_copy_removes_only_the_file_it_created() {
    let raiz = tempfile::tempdir().unwrap();
    let abierta = Carpeta::abrir(raiz.path(), Idioma::Es).unwrap().unwrap();
    let nombre = "copia.toml".as_ref();
    let mia = abierta.crear(nombre).unwrap();
    abierta.descartar(nombre, mia).unwrap();
    assert!(!raiz.path().join(nombre).exists());
    // A media copia, otro programa la quita y pone la suya.
    let mia = abierta.crear(nombre).unwrap();
    fs::rename(raiz.path().join(nombre), raiz.path().join("aparte")).unwrap();
    fs::write(raiz.path().join(nombre), "ajeno").unwrap();
    let _ = abierta.descartar(nombre, mia);
    assert_eq!(
        fs::read_to_string(raiz.path().join(nombre)).unwrap(),
        "ajeno"
    );
}

#[test]
fn a_folder_full_of_other_things_is_not_read_whole() {
    let raiz = tempfile::tempdir().unwrap();
    for i in 0..5_001 {
        fs::write(raiz.path().join(format!("{i}.txt")), "").unwrap();
    }
    let abierta = Carpeta::abrir(raiz.path(), Idioma::Es).unwrap().unwrap();
    assert!(abierta.nombres(10).unwrap().len() < 5_001);
    let catalogo = cargar(Some(raiz.path()));
    assert_eq!(catalogo.ambientes.len(), 14);
    assert!(catalogo.danados[0].error.contains("más de 5000 archivos"));
    assert!(duplicar(raiz.path(), &catalogo, &AmbienteId::RETRO_TV).is_err());
}

#[test]
fn low_contrast_only_warns() {
    let (toml, _) = cambiar("ink_muted", "ink_muted = \"#808080\"");
    let ambiente = Ambiente::leer(&toml, Idioma::Es).unwrap();
    assert_eq!(ambiente.avisos.len(), 1, "{:?}", ambiente.avisos);
    assert!(ambiente.avisos[0].contains("ink_muted"));
    assert!(ambiente.avisos[0].contains("mínimo 4.5:1"));
}

#[test]
fn bad_files_say_what_to_fix() {
    for (campo, nueva, esperado) in [
        ("grosor", "grosor = 0.9", "fuera de rango"),
        ("grosor", "grosor = 4.1", "fuera de rango"),
        ("grosor", "grosor = nan", "fuera de rango"),
        ("grosor", "grosor = inf", "fuera de rango"),
        ("textura_pct", "textura_pct = 101", "fuera de rango"),
        ("textura_pct", "textura_pct = -1", "fuera de rango"),
        ("fondo_pct", "fondo_pct = 256", "fuera de rango"),
        ("movimiento_s", "movimiento_s = 9", "fuera de rango"),
        ("movimiento_s", "movimiento_s = 121", "fuera de rango"),
        ("textura", "textura = \"foto.png\"", "valor desconocido"),
        ("bg", "bg = \"rojo\"", "#RRGGBB"),
        ("bg", "bg = \"#12345\"", "#RRGGBB"),
        ("bg", "bg = \"#+12345\"", "#RRGGBB"),
        ("bg", "bg = 1184274", "tipo incorrecto"),
        ("id", "id = \"../fuera\"", "id inválido"),
        ("id", "id = \"\"", "id inválido"),
        ("autor", "autor = \"https://ejemplo.org\"", "direcciones"),
        ("autor", "autor = \"C:\\\\fotos\"", "direcciones"),
        ("autor", "autor = \"/etc/passwd\"", "rutas"),
        ("autor", "autor = \"(../fuera)\"", "rutas"),
        ("licencia", "licencia = \"file:/archivo\"", "rutas"),
        ("licencia", "licencia = \"ver ~/licencia\"", "rutas"),
        ("autor", "autor = \"   \"", "texto inválido"),
        ("autor", "autor = \"Ana\"\nimagen = \"x.png\"", "campo desconocido"),
        ("bg", "bg = \"#101010\"\nbg = \"#101010\"", "campo repetido"),
        ("bg", "bg = ", ""),
    ] {
        let (toml, linea) = cambiar(campo, nueva);
        let mensaje = error(&toml);
        assert!(mensaje.contains(esperado), "{nueva}: {mensaje}");
        let linea = linea + nueva.matches('\n').count();
        assert!(
            mensaje.starts_with(&format!("línea {linea}")),
            "{nueva}: {mensaje}"
        );
    }
}

#[test]
fn missing_or_future_parts_are_named() {
    for (campo, nueva, esperado) in [
        ("ink", "", "falta el campo `ink`"),
        ("en", "", "inglés"),
        ("es", "español = \"x\"", "línea"),
        ("es", "es = \"C:/fotos\"", "rutas"),
        ("en", "en = \"a/../b\"", "rutas"),
        ("es", "ESP = \"x\"", "no es un idioma"),
        ("formato", "", "falta el campo «formato»"),
        ("formato", "formato = 2\ncampo_nuevo = 1", "formato = 1"),
        ("formato", "formato = \"1\"", "formato = 1"),
    ] {
        let mensaje = error(&cambiar(campo, nueva).0);
        assert!(mensaje.contains(esperado), "{nueva}: {mensaje}");
    }
    assert!(error("").contains("«formato»"));
    assert!(error("esto no es toml").starts_with("línea 1"));
    let base = ejemplo();
    assert!(error(base.split("[claro]").next().unwrap()).contains("[oscuro]"));
}

#[test]
fn unusual_but_valid_files_are_accepted() {
    let base = ejemplo();
    // Bloc de notas: marca de orden de bytes y saltos de Windows. Y colores en minúscula.
    let notas = base.to_ascii_lowercase().replace('\n', "\r\n");
    Ambiente::leer(&format!("\u{FEFF}{notas}"), Idioma::Es).unwrap();
    for (campo, linea) in [
        ("grosor", "grosor = 1"),
        ("grosor", "grosor = 4.0"),
        ("textura_pct", "textura_pct = 0"),
        ("movimiento_s", "movimiento_s = 120"),
        ("autor", "autor = \"Íñigo / 山田 & Co.\""),
        ("licencia", "licencia = \"MIT/Apache-2.0\""),
        ("es", "pt-BR = \"Exemplo\""),
        ("es", ""),
    ] {
        Ambiente::leer(&cambiar(campo, linea).0, Idioma::Es).unwrap_or_else(|e| panic!("{linea}: {e}"));
    }
    // Una sola variante sirve para los dos modos.
    let solo_claro = Ambiente::leer(base.split("[oscuro]").next().unwrap(), Idioma::Es).unwrap();
    assert_eq!(solo_claro.paleta(true), solo_claro.paleta(false));
}

#[test]
fn a_missing_choice_uses_standard_and_says_so() {
    let catalogo = Catalogo::de_fabrica();
    let perdido = AmbienteId::new("mi-tema").unwrap();
    assert_eq!(catalogo.elegir(&perdido).id(), &AmbienteId::ESTANDAR);
    assert!(catalogo.aviso_si_falta(&perdido, Idioma::Es).unwrap().contains("mi-tema"));
    assert!(catalogo.aviso_si_falta(&AmbienteId::RETRO_TV, Idioma::Es).is_none());
}

#[test]
fn a_damaged_file_never_hides_the_others() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = carpeta(raiz.path());
    // Sin carpeta, o con otra cosa en su sitio, quedan los de fábrica.
    assert_eq!(cargar(Some(&dir)).ambientes.len(), 14);
    assert!(cargar(Some(&dir)).danados.is_empty() && !dir.exists());
    fs::write(&dir, b"").unwrap();
    let catalogo = cargar(Some(&dir));
    assert_eq!((catalogo.ambientes.len(), catalogo.danados.len()), (14, 1));
    fs::remove_file(&dir).unwrap();

    fs::create_dir(&dir).unwrap();
    fs::create_dir(dir.join("carpeta.toml")).unwrap();
    let mut latin = con_id("latin").into_bytes();
    latin.extend(b"# \xF1");
    for (nombre, bytes) in [
        ("a.toml", con_id("mio").into_bytes()),
        ("b.TOML", con_id("otro").into_bytes()),
        ("fabrica.toml", con_id("retrotv").into_bytes()),
        ("latin.toml", latin),
        ("repetido.toml", con_id("MIO").into_bytes()),
        ("vacio.toml", Vec::new()),
        ("notas.txt", b"no se lee".to_vec()),
    ] {
        fs::write(dir.join(nombre), bytes).unwrap();
    }
    let catalogo = cargar(Some(&dir));
    let ids: Vec<_> = catalogo.ambientes[14..]
        .iter()
        .map(|a| a.id().as_str())
        .collect();
    assert_eq!(ids, ["mio", "otro"]);
    let error = |archivo: &str| {
        let danado = catalogo.danados.iter().find(|d| d.archivo == archivo);
        danado.unwrap_or_else(|| panic!("{archivo}")).error.clone()
    };
    assert!(error("carpeta.toml").contains("no es un archivo"));
    assert!(error("fabrica.toml").contains("de fábrica"));
    assert!(error("latin.toml").contains("UTF-8"));
    assert!(error("repetido.toml").contains("otro archivo"));
    assert!(error("vacio.toml").contains("formato"));
    assert_eq!(catalogo.danados.len(), 5);
}

#[test]
fn size_and_count_limits_are_exact() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = raiz.path();
    let rellenar = |id: &str, total: usize| {
        let mut toml = con_id(id);
        toml.push_str("\n#");
        toml.push_str(&"x".repeat(total - toml.len()));
        toml
    };
    fs::write(dir.join("justo.toml"), rellenar("justo", 64 * 1024)).unwrap();
    fs::write(dir.join("pasado.toml"), rellenar("pasado", 64 * 1024 + 1)).unwrap();
    let catalogo = cargar(Some(dir));
    assert_eq!(catalogo.ambientes.len(), 15);
    assert_eq!(catalogo.danados[0].archivo, "pasado.toml");
    assert!(catalogo.danados[0].error.contains("64 KiB"));

    fs::remove_file(dir.join("pasado.toml")).unwrap();
    for i in 0..199 {
        fs::write(dir.join(format!("t{i:03}.toml")), con_id(&format!("t{i}"))).unwrap();
    }
    let catalogo = cargar(Some(dir));
    assert_eq!(catalogo.ambientes.len(), 214);
    assert!(catalogo.danados.is_empty());
    assert!(duplicar(dir, &catalogo, &AmbienteId::RETRO_TV).is_err());

    fs::write(dir.join("zz.toml"), con_id("zz")).unwrap();
    let catalogo = cargar(Some(dir));
    assert_eq!(catalogo.ambientes.len(), 214);
    assert!(catalogo.danados[0].error.contains("201"));
}

#[test]
fn links_are_rejected() {
    #[cfg(unix)]
    let (enlazar, enlazar_dir) = (
        std::os::unix::fs::symlink::<&Path, &Path>,
        std::os::unix::fs::symlink::<&Path, &Path>,
    );
    #[cfg(windows)]
    let (enlazar, enlazar_dir) = (
        std::os::windows::fs::symlink_file::<&Path, &Path>,
        std::os::windows::fs::symlink_dir::<&Path, &Path>,
    );
    let raiz = tempfile::tempdir().unwrap();
    let dir = raiz.path().join("real");
    fs::create_dir(&dir).unwrap();
    let fuera = raiz.path().join("fuera.toml");
    fs::write(&fuera, con_id("fuera")).unwrap();
    if let Err(error) = enlazar(&fuera, &dir.join("enlace.toml")) {
        // Windows pide un permiso especial para crear enlaces.
        assert!(cfg!(windows), "{error}");
        eprintln!("sin permiso para crear enlaces: {error}");
        return;
    }
    let catalogo = cargar(Some(&dir));
    assert_eq!(catalogo.ambientes.len(), 14);
    assert!(catalogo.danados[0].error.contains("enlace"));

    let carpeta = raiz.path().join("carpeta");
    enlazar_dir(&dir, &carpeta).unwrap();
    let catalogo = cargar(Some(&carpeta));
    assert!(catalogo.danados[0].error.contains("la carpeta es un enlace"));
    assert!(duplicar(&carpeta, &catalogo, &AmbienteId::RETRO_TV).is_err());
}

/// Un enlace a carpeta que no pide permisos especiales: en Windows, una unión.
fn unir(destino: &Path, enlace: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(destino, enlace).unwrap();
    #[cfg(windows)]
    {
        let salida = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([enlace, destino])
            .output()
            .unwrap();
        assert!(salida.status.success(), "{salida:?}");
    }
}

#[test]
fn a_linked_folder_is_never_opened_read_or_written() {
    let raiz = tempfile::tempdir().unwrap();
    let real = raiz.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("fuera.toml"), con_id("fuera")).unwrap();
    let enlace = carpeta(raiz.path());
    unir(&real, &enlace);

    let catalogo = cargar(Some(&enlace));
    assert_eq!((catalogo.ambientes.len(), catalogo.danados.len()), (14, 1));
    assert!(catalogo.danados[0].error.contains("enlace"));
    assert!(preparar(&enlace).unwrap_err().contains("enlace"));
    assert!(duplicar(&enlace, &catalogo, &AmbienteId::RETRO_TV).is_err());
    assert_eq!(fs::read_dir(&real).unwrap().count(), 1);

    // Un enlace roto tampoco sirve, ni crea su destino.
    fs::remove_dir_all(&real).unwrap();
    assert!(preparar(&enlace).unwrap_err().contains("enlace"));
    assert!(!real.exists());
}

#[test]
fn a_linked_folder_named_like_a_theme_is_rejected() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = carpeta(raiz.path());
    preparar(&dir).unwrap();
    unir(raiz.path(), &dir.join("enlace.toml"));
    let catalogo = cargar(Some(&dir));
    assert_eq!(catalogo.danados.len(), 1);
    assert!(catalogo.danados[0].error.contains("es un enlace"));
}

#[test]
fn preparing_the_folder_creates_it_or_says_what_is_in_the_way() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = carpeta(&raiz.path().join("datos nuevos"));
    preparar(&dir).unwrap();
    assert!(dir.is_dir());
    preparar(&dir).unwrap();
    fs::remove_dir(&dir).unwrap();
    fs::write(&dir, b"mio").unwrap();
    assert!(preparar(&dir).unwrap_err().contains("no es una carpeta"));
    assert_eq!(fs::read(&dir).unwrap(), b"mio");
}

/// Cambiar la carpeta por un enlace cuando ya está abierta no lleva a leer ni escribir fuera.
#[test]
fn swapping_an_open_folder_does_not_redirect_it() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = carpeta(raiz.path());
    let (fuera, movida) = (raiz.path().join("fuera"), raiz.path().join("movida"));
    fs::create_dir(&fuera).unwrap();
    fs::write(fuera.join("a.toml"), "fuera").unwrap();
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.toml"), "dentro").unwrap();

    let abierta = super::carpeta::Carpeta::abrir(&dir, Idioma::Es).unwrap().unwrap();
    // Windows no deja moverla mientras está abierta; en los demás se mueve, pero no se sigue.
    let cambiada = fs::rename(&dir, &movida).is_ok();
    assert_eq!(cambiada, cfg!(unix));
    if cambiada {
        unir(&fuera, &dir);
    }
    let archivo = abierta.leer("a.toml".as_ref(), Idioma::Es).unwrap();
    assert_eq!(std::io::read_to_string(archivo).unwrap(), "dentro");
    let nuevo = abierta.crear("b.toml".as_ref()).unwrap();
    assert!(!fuera.join("b.toml").exists());
    assert_eq!(abierta.nombres(9).unwrap().len(), 2);
    fs::write(fuera.join("b.toml"), "fuera").unwrap();
    abierta.descartar("b.toml".as_ref(), nuevo).unwrap();
    assert_eq!(abierta.nombres(9).unwrap(), ["a.toml"]);
    assert_eq!(fs::read(fuera.join("b.toml")).unwrap(), b"fuera");
}

/// Lo mismo si lo que cambia es una carpeta de más arriba: abrir la de ambientes no la sujeta.
#[test]
fn swapping_a_linked_parent_does_not_redirect_an_open_folder() {
    let raiz = tempfile::tempdir().unwrap();
    let (buena, mala) = (raiz.path().join("buena"), raiz.path().join("mala"));
    let datos = raiz.path().join("datos");
    for (padre, texto) in [(&buena, "dentro"), (&mala, "fuera")] {
        fs::create_dir_all(carpeta(padre)).unwrap();
        fs::write(carpeta(padre).join("a.toml"), texto).unwrap();
    }
    fs::write(carpeta(&mala).join("solo-fuera.toml"), "fuera").unwrap();
    unir(&buena, &datos);
    let abierta = super::carpeta::Carpeta::abrir(&carpeta(&datos), Idioma::Es);
    let abierta = abierta.unwrap().unwrap();
    // Una unión de Windows se quita como carpeta; un enlace de los demás, como archivo.
    let quitar = if cfg!(windows) {
        fs::remove_dir
    } else {
        fs::remove_file
    };
    quitar(&datos).unwrap();
    unir(&mala, &datos);
    assert!(carpeta(&datos).join("solo-fuera.toml").exists());

    assert_eq!(abierta.nombres(9).unwrap(), ["a.toml"]);
    let archivo = abierta.leer("a.toml".as_ref(), Idioma::Es).unwrap();
    assert_eq!(std::io::read_to_string(archivo).unwrap(), "dentro");
    assert!(abierta.leer("solo-fuera.toml".as_ref(), Idioma::Es).is_err());
    let nuevo = abierta.crear("b.toml".as_ref()).unwrap();
    assert!(carpeta(&buena).join("b.toml").exists());
    assert!(!carpeta(&mala).join("b.toml").exists());
    fs::write(carpeta(&mala).join("b.toml"), "fuera").unwrap();
    abierta.descartar("b.toml".as_ref(), nuevo).unwrap();
    assert!(!carpeta(&buena).join("b.toml").exists());
    assert_eq!(fs::read(carpeta(&mala).join("b.toml")).unwrap(), b"fuera");
}

/// Abrir una tubería sin nadie al otro lado dejaría la app esperando.
#[cfg(unix)]
#[test]
fn a_pipe_is_rejected_without_waiting() {
    let raiz = tempfile::tempdir().unwrap();
    let tuberia = raiz.path().join("tuberia.toml");
    let creada = std::process::Command::new("mkfifo").arg(&tuberia).status();
    assert!(creada.unwrap().success());
    let catalogo = cargar(Some(raiz.path()));
    assert!(catalogo.danados[0].error.contains("no es un archivo"));
}

#[test]
fn a_copy_is_the_same_theme_and_never_overwrites() {
    let raiz = tempfile::tempdir().unwrap();
    let dir = carpeta(raiz.path());
    let fabrica = Catalogo::de_fabrica();
    for original in &fabrica.ambientes {
        let id = duplicar(&dir, &fabrica, original.id()).unwrap();
        let catalogo = cargar(Some(&dir));
        assert!(catalogo.danados.is_empty(), "{:?}", catalogo.danados);
        let copia = catalogo.buscar(&id).unwrap();
        assert!(!copia.de_fabrica && copia.nombre(Idioma::Es).ends_with("(copia)"));
        assert_eq!(copia.paleta(true), original.paleta(true));
        assert_eq!(copia.paleta(false), original.paleta(false));
    }
    // Un archivo ajeno con ese nombre se respeta, aunque esté dañado.
    fs::write(dir.join("Anime-copia-2.toml"), b"mio").unwrap();
    let anime = AmbienteId::new("Anime").unwrap();
    let id = duplicar(&dir, &cargar(Some(&dir)), &anime).unwrap();
    assert_eq!(id.as_str(), "Anime-copia-3");
    assert_eq!(fs::read(dir.join("Anime-copia-2.toml")).unwrap(), b"mio");

    // Con un id del largo máximo también cabe la copia.
    fs::write(dir.join("largo.toml"), con_id(&"a".repeat(40))).unwrap();
    let catalogo = cargar(Some(&dir));
    let largo = AmbienteId::new(&"a".repeat(40)).unwrap();
    let id = duplicar(&dir, &catalogo, &largo).unwrap();
    assert!(cargar(Some(&dir)).buscar(&id).is_some());
}
