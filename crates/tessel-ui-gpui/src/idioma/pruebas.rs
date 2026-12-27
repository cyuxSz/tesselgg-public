use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tessel_core::{
    portable_mode::PortableModeError,
    profile_migration::{MigrationError, MigrationNotice},
    profiles::ProfileError,
    safe_store::{DamagedFileNotice, SafeStoreError},
    split_screen::{Side, SplitOpenNotice, SplitStoreError},
    zip_guard::ZipGuardError,
};

use super::{
    Idioma, Par, ajustes, amigos, biblioteca, crear, dividida, errores, general, handlers, mandos, mods, partida, sala, secciones, tablero, teso,
};

fn comprobar_ambos(nombre: &str, f: impl Fn(Idioma) -> String, parametros: &[&str]) {
    let en = f(Idioma::En);
    let es = f(Idioma::Es);
    assert!(!en.trim().is_empty(), "{nombre}: versión en inglés vacía");
    assert!(!es.trim().is_empty(), "{nombre}: versión en español vacía");
    for param in parametros {
        assert!(
            en.contains(param),
            "{nombre} (En): falta el parámetro {param:?} en {en:?}"
        );
        assert!(
            es.contains(param),
            "{nombre} (Es): falta el parámetro {param:?} en {es:?}"
        );
    }
}

#[test]
fn catalogo_estatico_no_tiene_textos_vacios() {
    let grupos: &[(&str, &[(&str, Par)])] = &[
        ("general", general::TODOS_PARES),
        ("ajustes", ajustes::TODOS_PARES),
        ("amigos", amigos::TODOS_PARES),
        ("biblioteca", biblioteca::TODOS_PARES),
        ("dividida", dividida::TODOS_PARES),
        ("crear", crear::TODOS_PARES),
        ("handlers", handlers::TODOS_PARES),
        ("mandos", mandos::TODOS_PARES),
        ("mods", mods::TODOS_PARES),
        ("partida", partida::TODOS_PARES),
        ("sala", sala::TODOS_PARES),
        ("secciones", secciones::TODOS_PARES),
        ("tablero", tablero::TODOS_PARES),
        ("teso", teso::TODOS_PARES),
    ];

    let mut total = 0usize;
    for (modulo, lista) in grupos {
        assert!(!lista.is_empty(), "{modulo}: lista TODOS_PARES vacía");
        for (clave, par) in *lista {
            assert!(
                !par.en.trim().is_empty(),
                "{modulo}::{clave}: falta traducción en inglés"
            );
            assert!(
                !par.es.trim().is_empty(),
                "{modulo}::{clave}: falta traducción en español"
            );
            assert_eq!(par.get(Idioma::En), par.en);
            assert_eq!(par.get(Idioma::Es), par.es);
            total += 1;
        }
    }
    assert!(total >= 200, "se esperaban al menos 200 entradas, hay {total}");
}

#[test]
fn catalogo_funciones_conservan_parametros_y_plurales_en_ambos_idiomas() {
    let a = "__PARAM_A__";
    let b = "__PARAM_B__";
    let c = "__PARAM_C__";

    // general
    comprobar_ambos("general::juego_en_tablero", |i| general::juego_en_tablero(i, a), &[a]);
    comprobar_ambos(
        "general::sesion_temporal_sin_carpeta",
        |i| general::sesion_temporal_sin_carpeta(i, a),
        &[a],
    );
    comprobar_ambos(
        "general::no_se_pudieron_leer_mandos",
        |i| general::no_se_pudieron_leer_mandos(i, a),
        &[a],
    );

    // ajustes
    for low in [false, true] {
        comprobar_ambos(
            "ajustes::ambiente_autor",
            |i| ajustes::ambiente_autor(i, a, low),
            &[a],
        );
    }
    comprobar_ambos(
        "ajustes::ambiente_cuesta_leerlo",
        |i| ajustes::ambiente_cuesta_leerlo(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::ambiente_no_se_puede_usar",
        |i| ajustes::ambiente_no_se_puede_usar(i, a),
        &[a],
    );
    for usable in [false, true] {
        comprobar_ambos(
            "ajustes::ambiente_copia_creada",
            |i| ajustes::ambiente_copia_creada(i, a, usable),
            &[a],
        );
    }
    comprobar_ambos(
        "ajustes::ajustes_error_leer_mapeo",
        |i| ajustes::ajustes_error_leer_mapeo(i, a),
        &[a],
    );
    comprobar_ambos("ajustes::ajustes_error_leer", |i| ajustes::ajustes_error_leer(i, a), &[a]);
    comprobar_ambos(
        "ajustes::ajustes_danados_apartados",
        |i| ajustes::ajustes_danados_apartados(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::ajustes_danados_no_apartados",
        |i| ajustes::ajustes_danados_no_apartados(i, a),
        &[a],
    );
    for part in [
        ajustes::ParteDanada::Mapeos,
        ajustes::ParteDanada::Locales,
        ajustes::ParteDanada::Ambos,
    ] {
        comprobar_ambos(
            "ajustes::ajustes_parte_danada_apartada",
            |i| ajustes::ajustes_parte_danada_apartada(i, part, a),
            &[a],
        );
        comprobar_ambos(
            "ajustes::ajustes_parte_danada_no_copiada",
            |i| ajustes::ajustes_parte_danada_no_copiada(i, part, a),
            &[a],
        );
    }
    comprobar_ambos(
        "ajustes::ajustes_error_guardar",
        |i| ajustes::ajustes_error_guardar(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::ajustes_con_portadas_apagadas",
        |i| ajustes::ajustes_con_portadas_apagadas(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::ajustes_aviso_cierre",
        |i| ajustes::ajustes_aviso_cierre(i, a),
        &[a],
    );
    comprobar_ambos("ajustes::amb_id_invalido", |i| ajustes::amb_id_invalido(i, 42), &["42"]);
    comprobar_ambos(
        "ajustes::amb_entero_rango",
        |i| ajustes::amb_entero_rango(i, 99, 10, 50),
        &["99", "10", "50"],
    );
    comprobar_ambos(
        "ajustes::amb_grosor_rango",
        |i| ajustes::amb_grosor_rango(i, 5.5),
        &["5.5"],
    );
    comprobar_ambos("ajustes::amb_texto_invalido", |i| ajustes::amb_texto_invalido(i, 64), &["64"]);
    comprobar_ambos(
        "ajustes::amb_muchos_idiomas",
        |i| ajustes::amb_muchos_idiomas(i, 12),
        &["12"],
    );
    comprobar_ambos(
        "ajustes::amb_idioma_invalido",
        |i| ajustes::amb_idioma_invalido(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::amb_nombre_error",
        |i| ajustes::amb_nombre_error(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "ajustes::amb_formato_invalido",
        |i| ajustes::amb_formato_invalido(i, 3),
        &["3"],
    );
    comprobar_ambos(
        "ajustes::amb_falta_formato",
        |i| ajustes::amb_falta_formato(i, 3),
        &["3"],
    );
    for oscuro in [false, true] {
        comprobar_ambos(
            "ajustes::amb_aviso_contraste",
            |i| ajustes::amb_aviso_contraste(i, oscuro, a, b, 2.3, 4.5),
            &[a, b, "2.3", "4.5"],
        );
    }
    comprobar_ambos(
        "ajustes::amb_linea_campo(Some)",
        |i| ajustes::amb_linea_campo(i, 17, Some(a), b),
        &["17", a, b],
    );
    comprobar_ambos(
        "ajustes::amb_linea_campo(None)",
        |i| ajustes::amb_linea_campo(i, 17, None, b),
        &["17", b],
    );
    comprobar_ambos("ajustes::amb_falta_elegido", |i| ajustes::amb_falta_elegido(i, a), &[a]);
    comprobar_ambos("ajustes::amb_no_se_pudo_leer", |i| ajustes::amb_no_se_pudo_leer(i, a), &[a]);
    comprobar_ambos(
        "ajustes::amb_no_se_pudo_abrir",
        |i| ajustes::amb_no_se_pudo_abrir(i, a),
        &[a],
    );
    comprobar_ambos("ajustes::amb_no_es_utf8", |i| ajustes::amb_no_es_utf8(i, 9), &["9"]);
    comprobar_ambos(
        "ajustes::amb_no_se_pudo_leer_entera",
        |i| ajustes::amb_no_se_pudo_leer_entera(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::amb_demasiadas_entradas",
        |i| ajustes::amb_demasiadas_entradas(i, 5000),
        &["5000"],
    );
    comprobar_ambos(
        "ajustes::amb_tope_archivos",
        |i| ajustes::amb_tope_archivos(i, 70, 50, 20),
        &["70", "50", "20"],
    );
    comprobar_ambos("ajustes::amb_id_de_fabrica", |i| ajustes::amb_id_de_fabrica(i, a), &[a]);
    comprobar_ambos("ajustes::amb_id_repetido", |i| ajustes::amb_id_repetido(i, a), &[a]);
    comprobar_ambos("ajustes::amb_carpeta_error", |i| ajustes::amb_carpeta_error(i, a), &[a]);
    comprobar_ambos(
        "ajustes::amb_crear_carpeta_error",
        |i| ajustes::amb_crear_carpeta_error(i, a),
        &[a],
    );
    comprobar_ambos(
        "ajustes::amb_ya_hay_maximo",
        |i| ajustes::amb_ya_hay_maximo(i, 50),
        &["50"],
    );
    comprobar_ambos("ajustes::amb_duplicar_error", |i| ajustes::amb_duplicar_error(i, a), &[a]);

    // biblioteca
    for n in [0, 1, 5] {
        let s = n.to_string();
        comprobar_ambos("biblioteca::conteo_juegos", |i| biblioteca::conteo_juegos(i, n), &[&s]);
        comprobar_ambos(
            "biblioteca::conteo_resultados",
            |i| biblioteca::conteo_resultados(i, n),
            &[&s],
        );
        comprobar_ambos(
            "biblioteca::juegos_y_mandos_detectados",
            |i| biblioteca::juegos_y_mandos_detectados(i, n, n),
            &[&s],
        );
    }
    assert_ne!(biblioteca::conteo_juegos(Idioma::En, 1), biblioteca::conteo_juegos(Idioma::En, 2));
    assert_ne!(biblioteca::conteo_juegos(Idioma::Es, 1), biblioteca::conteo_juegos(Idioma::Es, 2));
    comprobar_ambos(
        "biblioteca::ver_todos_con_conteo",
        |i| biblioteca::ver_todos_con_conteo(i, 18),
        &["18"],
    );
    for cloud in [false, true] {
        comprobar_ambos(
            "biblioteca::tarjeta_aria",
            |i| biblioteca::tarjeta_aria(i, a, b, cloud),
            &[a, b],
        );
    }
    comprobar_ambos(
        "biblioteca::coleccion_auto_defecto",
        |i| biblioteca::coleccion_auto_defecto(i, 4),
        &["4"],
    );
    comprobar_ambos(
        "biblioteca::coleccion_guardada",
        |i| biblioteca::coleccion_guardada(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::no_se_pudieron_guardar_colecciones",
        |i| biblioteca::no_se_pudieron_guardar_colecciones(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::coleccion_aplicada",
        |i| biblioteca::coleccion_aplicada(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::local_carpeta_no_encontrada",
        |i| biblioteca::local_carpeta_no_encontrada(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::local_quitar_carpeta",
        |i| biblioteca::local_quitar_carpeta(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::local_selector_error",
        |i| biblioteca::local_selector_error(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::local_carpeta_agregada(0)",
        |i| biblioteca::local_carpeta_agregada(i, a, 0),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::local_carpeta_agregada(1)",
        |i| biblioteca::local_carpeta_agregada(i, a, 1),
        &[a, "1"],
    );
    comprobar_ambos(
        "biblioteca::local_carpeta_agregada(7)",
        |i| biblioteca::local_carpeta_agregada(i, a, 7),
        &[a, "7"],
    );
    comprobar_ambos(
        "biblioteca::col_no_se_pueden_leer",
        |i| biblioteca::col_no_se_pueden_leer(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_siguen_apartadas",
        |i| biblioteca::col_siguen_apartadas(i, a),
        &[a],
    );
    comprobar_ambos("biblioteca::col_se_apartaron", |i| biblioteca::col_se_apartaron(i, a), &[a]);
    comprobar_ambos(
        "biblioteca::col_tampoco_lista_nueva",
        |i| biblioteca::col_tampoco_lista_nueva(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "biblioteca::col_bloqueadas_aviso",
        |i| biblioteca::col_bloqueadas_aviso(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_bloqueadas_destino",
        |i| biblioteca::col_bloqueadas_destino(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_motivo_no_abrir",
        |i| biblioteca::col_motivo_no_abrir(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_motivo_no_apartar",
        |i| biblioteca::col_motivo_no_apartar(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_motivo_no_leer",
        |i| biblioteca::col_motivo_no_leer(i, a),
        &[a],
    );
    for n in [1, 3] {
        let s = n.to_string();
        comprobar_ambos(
            "biblioteca::col_copiadas",
            |i| biblioteca::col_copiadas(i, n, a),
            &[&s, a],
        );
    }
    comprobar_ambos(
        "biblioteca::col_no_copiadas",
        |i| biblioteca::col_no_copiadas(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "biblioteca::col_origen_danadas",
        |i| biblioteca::col_origen_danadas(i, a),
        &[a],
    );
    comprobar_ambos(
        "biblioteca::col_origen_no_leidas",
        |i| biblioteca::col_origen_no_leidas(i, a, b),
        &[a, b],
    );

    // dividida
    comprobar_ambos(
        "dividida::no_se_guardo_juego",
        |i| dividida::no_se_guardo_juego(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "dividida::no_se_guardo_sigue_aqui",
        |i| dividida::no_se_guardo_sigue_aqui(i, a),
        &[a],
    );
    for (primary, wide) in [(true, true), (true, false), (false, true)] {
        comprobar_ambos(
            "dividida::titulo_pantalla",
            |i| dividida::titulo_pantalla(i, 2, primary, wide),
            &["2"],
        );
    }
    comprobar_ambos("dividida::cambiar_con", |i| dividida::cambiar_con(i, a), &[a]);
    comprobar_ambos("dividida::poner_al_lado_de", |i| dividida::poner_al_lado_de(i, a), &[a]);
    comprobar_ambos(
        "dividida::pantalla_con_tamano",
        |i| dividida::pantalla_con_tamano(i, 2, 1920, 1080),
        &["2", "1920", "1080"],
    );
    comprobar_ambos("dividida::tomaste_a", |i| dividida::tomaste_a(i, a), &[a]);
    comprobar_ambos("dividida::cambiar_a_con", |i| dividida::cambiar_a_con(i, a), &[a]);
    comprobar_ambos("dividida::pasar_a_pantalla", |i| dividida::pasar_a_pantalla(i, a), &[a]);
    comprobar_ambos("dividida::poner_a_al_lado", |i| dividida::poner_a_al_lado(i, a), &[a]);
    comprobar_ambos(
        "dividida::poner_a_al_lado_de",
        |i| dividida::poner_a_al_lado_de(i, a, b),
        &[a, b],
    );
    comprobar_ambos("dividida::lleva_a_otra_zona", |i| dividida::lleva_a_otra_zona(i, a), &[a]);
    comprobar_ambos(
        "dividida::cambia_de_sitio_con",
        |i| dividida::cambia_de_sitio_con(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "dividida::pasa_a_la_pantalla",
        |i| dividida::pasa_a_la_pantalla(i, a, 3),
        &[a, "3"],
    );
    for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        comprobar_ambos(
            "dividida::queda_al_lado_de",
            |i| dividida::queda_al_lado_de(i, a, side, b),
            &[a, b],
        );
    }
    comprobar_ambos(
        "dividida::zona_en_pantalla_aria",
        |i| dividida::zona_en_pantalla_aria(i, a, 2),
        &[a, "2"],
    );
    comprobar_ambos(
        "dividida::mover_borde_mando",
        |i| dividida::mover_borde_mando(i, a, b),
        &[a, b],
    );
    comprobar_ambos("dividida::borde_en_guia(Some)", |i| dividida::borde_en_guia(i, Some(a)), &[a]);
    comprobar_ambos("dividida::borde_en_guia(None)", |i| dividida::borde_en_guia(i, None), &[]);

    // mandos
    comprobar_ambos(
        "mandos::pregunta_mismo_mando",
        |i| mandos::pregunta_mismo_mando(i, 3, a, b),
        &["P3", a, b],
    );
    comprobar_ambos("mandos::teclado_en_uso", |i| mandos::teclado_en_uso(i, 4), &["P4"]);
    for n in [0, 1, 3] {
        let esperado: Vec<String> = if n == 0 { vec![] } else { vec![n.to_string()] };
        let refs: Vec<&str> = esperado.iter().map(String::as_str).collect();
        comprobar_ambos(
            "mandos::resumen_perfil_propio",
            |i| mandos::resumen_perfil_propio(i, n),
            &refs,
        );
        comprobar_ambos(
            "mandos::resumen_sin_perfil",
            |i| mandos::resumen_sin_perfil(i, n),
            &refs,
        );
    }
    comprobar_ambos("mandos::boton_generico", |i| mandos::boton_generico(i, a), &[a]);
    comprobar_ambos("mandos::lab_titulo", |i| mandos::lab_titulo(i, 2), &["P2"]);
    for single in [false, true] {
        comprobar_ambos(
            "mandos::lab_ayuda_sofa",
            |i| mandos::lab_ayuda_sofa(i, single, a, b),
            &[a, b],
        );
    }
    comprobar_ambos("mandos::lab_ayuda_simple", |i| mandos::lab_ayuda_simple(i).to_owned(), &[]);
    comprobar_ambos("mandos::usar_mando_n", |i| mandos::usar_mando_n(i, 5), &["5"]);
    assert_eq!(mandos::etiqueta_accion(Idioma::En, "Confirmar"), "Confirm");
    assert_eq!(mandos::etiqueta_accion(Idioma::Es, "Confirmar"), "Confirmar");
    assert_eq!(mandos::etiqueta_accion(Idioma::En, a), a);

    // secciones
    comprobar_ambos(
        "secciones::solicitud_muestra_enviada",
        |i| secciones::solicitud_muestra_enviada(i, a),
        &[a],
    );
    comprobar_ambos(
        "secciones::handlers_resumen",
        |i| secciones::handlers_resumen(i, 5, 3),
        &["5", "3"],
    );
    comprobar_ambos(
        "secciones::mods_resumen",
        |i| secciones::mods_resumen(i, 6, 4),
        &["6", "4"],
    );
    comprobar_ambos(
        "secciones::juega_actividad",
        |i| secciones::juega_actividad(i, a),
        &[a],
    );
    for n in [0, 1, 3] {
        let esperado: Vec<String> = if n == 0 { vec![] } else { vec![n.to_string()] };
        let refs: Vec<&str> = esperado.iter().map(String::as_str).collect();
        comprobar_ambos(
            "secciones::doctor_hallazgos_pendientes",
            |i| secciones::doctor_hallazgos_pendientes(i, n),
            &refs,
        );
    }

    // tablero
    for n in [1, 4] {
        let s = n.to_string();
        comprobar_ambos("tablero::conteo_jugadores", |i| tablero::conteo_jugadores(i, n), &[&s]);
        comprobar_ambos(
            "tablero::para_jugadores_revisa",
            |i| tablero::para_jugadores_revisa(i, n),
            &[&s],
        );
    }
    comprobar_ambos("tablero::error_con_mensaje", |i| tablero::error_con_mensaje(i, a), &[a]);
    for asientos in [&[1][..], &[1, 2], &[0, 1, 2]] {
        comprobar_ambos(
            "tablero::jugadores_sin_mando",
            |i| tablero::jugadores_sin_mando(i, asientos),
            &["P2"],
        );
    }
    assert!(tablero::jugadores_sin_mando(Idioma::Es, &[0, 1, 2]).starts_with("P1, P2 y P3 no tienen"));
    assert!(tablero::jugadores_sin_mando(Idioma::En, &[3]).starts_with("P4 has no"));
    comprobar_ambos("tablero::no_se_pudo_lanzar", |i| tablero::no_se_pudo_lanzar(i, a), &[a]);
    comprobar_ambos(
        "tablero::abriendo_tienda_instalar",
        |i| tablero::abriendo_tienda_instalar(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::no_se_pudo_abrir_tienda",
        |i| tablero::no_se_pudo_abrir_tienda(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::elige_programa_de_juego",
        |i| tablero::elige_programa_de_juego(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "tablero::selector_archivos_error",
        |i| tablero::selector_archivos_error(i, a),
        &[a],
    );
    comprobar_ambos("tablero::no_instalado_en", |i| tablero::no_instalado_en(i, a), &[a]);
    for n in [0, 1, 3] {
        let s = n.to_string();
        comprobar_ambos(
            "tablero::mandos_conectados",
            |i| tablero::mandos_conectados(i, n),
            &[&s],
        );
        comprobar_ambos("tablero::conteo_votos", |i| tablero::conteo_votos(i, n), &[&s]);
    }
    comprobar_ambos("tablero::perfil_activo", |i| tablero::perfil_activo(i, a), &[a]);
    comprobar_ambos(
        "tablero::perfil_de_asiento",
        |i| tablero::perfil_de_asiento(i, 2, a),
        &["P2", a],
    );
    comprobar_ambos(
        "tablero::perfil_en_asiento",
        |i| tablero::perfil_en_asiento(i, a, 3),
        &[a, "P3"],
    );
    comprobar_ambos(
        "tablero::desvincular_dispositivo",
        |i| tablero::desvincular_dispositivo(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::clic_para_desvincular",
        |i| tablero::clic_para_desvincular(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::asiento_pista_vincular",
        |i| tablero::asiento_pista_vincular(i, 2),
        &["P2"],
    );
    for threads in [1, 4] {
        let t = threads.to_string();
        comprobar_ambos(
            "tablero::resumen_recursos",
            |i| tablero::resumen_recursos(i, 8, threads, a),
            &["8", &t, a],
        );
    }
    comprobar_ambos("tablero::compatibles_conteo", |i| tablero::compatibles_conteo(i, 9), &["9"]);
    for options in [1, 4] {
        let o = options.to_string();
        comprobar_ambos(
            "tablero::cara_y_opciones",
            |i| tablero::cara_y_opciones(i, 6, options),
            &["6", &o],
        );
    }
    comprobar_ambos(
        "tablero::detalle_juego_instalado",
        |i| tablero::detalle_juego_instalado(i, a, b),
        &[a, b],
    );
    comprobar_ambos("tablero::turno_de", |i| tablero::turno_de(i, 2), &["P2"]);
    comprobar_ambos(
        "tablero::paso_votacion",
        |i| tablero::paso_votacion(i, 2, 5),
        &["2", "5"],
    );
    comprobar_ambos(
        "tablero::empate_entre_juegos",
        |i| tablero::empate_entre_juegos(i, 3),
        &["3"],
    );
    comprobar_ambos(
        "tablero::empate_votos_cada_uno",
        |i| tablero::empate_votos_cada_uno(i, 2),
        &["2"],
    );
    comprobar_ambos(
        "tablero::votos_de_total",
        |i| tablero::votos_de_total(i, 3, 5),
        &["3", "5"],
    );
    comprobar_ambos(
        "tablero::resuelto_por_dado",
        |i| tablero::resuelto_por_dado(i, 2, 4),
        &["2", "4"],
    );
    comprobar_ambos(
        "tablero::bridge_escaneo_error",
        |i| tablero::bridge_escaneo_error(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::bridge_caratula_guardar_error",
        |i| tablero::bridge_caratula_guardar_error(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::bridge_portadas_ajenas",
        |i| tablero::bridge_portadas_ajenas(i, 3),
        &["3"],
    );
    comprobar_ambos(
        "tablero::bridge_abrio_instalar",
        |i| tablero::bridge_abrio_instalar(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "tablero::bridge_no_pudo_instalar",
        |i| tablero::bridge_no_pudo_instalar(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "tablero::bridge_fuera_de_carpeta",
        |i| tablero::bridge_fuera_de_carpeta(i, a, b),
        &[a, b],
    );
    comprobar_ambos(
        "tablero::bridge_no_comprobar_programa",
        |i| tablero::bridge_no_comprobar_programa(i, a, b),
        &[a, b],
    );
    comprobar_ambos("tablero::bridge_lanzo_ok", |i| tablero::bridge_lanzo_ok(i, a), &[a]);
    comprobar_ambos("tablero::bridge_no_lanzo", |i| tablero::bridge_no_lanzo(i, a, b), &[a, b]);
    comprobar_ambos(
        "tablero::bridge_no_lanzo_steam_id",
        |i| tablero::bridge_no_lanzo_steam_id(i, a),
        &[a],
    );
    comprobar_ambos("tablero::bridge_abrio_steam", |i| tablero::bridge_abrio_steam(i, a), &[a]);
    comprobar_ambos(
        "tablero::bridge_no_lanzo_epic_id",
        |i| tablero::bridge_no_lanzo_epic_id(i, a),
        &[a],
    );
    comprobar_ambos("tablero::bridge_abrio_epic", |i| tablero::bridge_abrio_epic(i, a), &[a]);
    comprobar_ambos(
        "tablero::bridge_no_lanzo_gog_id",
        |i| tablero::bridge_no_lanzo_gog_id(i, a),
        &[a],
    );
    comprobar_ambos("tablero::bridge_abrio_gog", |i| tablero::bridge_abrio_gog(i, a), &[a]);
    comprobar_ambos(
        "tablero::bridge_sin_ejecutable",
        |i| tablero::bridge_sin_ejecutable(i, a),
        &[a],
    );
    comprobar_ambos(
        "tablero::bridge_programa_no_dentro",
        |i| tablero::bridge_programa_no_dentro(i, a),
        &[a],
    );
    comprobar_ambos("tablero::bridge_exe_no_leer", |i| tablero::bridge_exe_no_leer(i, a), &[a]);
    comprobar_ambos(
        "tablero::bridge_no_abrir_lanzador",
        |i| tablero::bridge_no_abrir_lanzador(i, a),
        &[a],
    );

    // teso
    comprobar_ambos("teso::cod_prefijo_invalido", |i| teso::cod_prefijo_invalido(i, a), &[a]);
    comprobar_ambos(
        "teso::cod_version_desconocida",
        |i| teso::cod_version_desconocida(i, 7),
        &["7"],
    );
    comprobar_ambos("teso::teso_no_se_guardo", |i| teso::teso_no_se_guardo(i, a), &[a]);
    comprobar_ambos("teso::en_tu_teso", |i| teso::en_tu_teso(i, 3, 12), &["3", "12"]);
    comprobar_ambos("teso::animales_a_px", |i| teso::animales_a_px(i, 64), &["64"]);
    for n in [0, 1, 3] {
        let s = n.to_string();
        comprobar_ambos("teso::archivos_de_partida", |i| teso::archivos_de_partida(i, n), &[&s]);
        comprobar_ambos("teso::conteo_respaldos", |i| teso::conteo_respaldos(i, n), &[&s]);
        comprobar_ambos("teso::copias_conservadas", |i| teso::copias_conservadas(i, n), &[&s]);
        comprobar_ambos("teso::copias_borradas", |i| teso::copias_borradas(i, n), &[&s]);
        comprobar_ambos("teso::borrar_n_copias", |i| teso::borrar_n_copias(i, n), &[&s]);
        let esperado: Vec<String> = if n == 0 { vec![] } else { vec![n.to_string()] };
        let refs: Vec<&str> = esperado.iter().map(String::as_str).collect();
        comprobar_ambos("teso::mapeo_resumen", |i| teso::mapeo_resumen(i, n), &refs);
    }
    comprobar_ambos(
        "teso::no_se_borra_nada_carpeta",
        |i| teso::no_se_borra_nada_carpeta(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::tiene_partidas_y_respaldos",
        |i| teso::tiene_partidas_y_respaldos(i, 2, 3, a),
        &["2", "3", a],
    );
    comprobar_ambos(
        "teso::no_comprobar_partidas",
        |i| teso::no_comprobar_partidas(i, a, b),
        &[a, b],
    );
    comprobar_ambos("teso::no_se_encuentra_ruta", |i| teso::no_se_encuentra_ruta(i, a), &[a]);
    comprobar_ambos(
        "teso::partida_recuperada_desc",
        |i| teso::partida_recuperada_desc(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::perfil_activo_y_asiento",
        |i| teso::perfil_activo_y_asiento(i, 2),
        &["P2"],
    );
    comprobar_ambos("teso::perfil_en_p", |i| teso::perfil_en_p(i, 3), &["P3"]);
    comprobar_ambos(
        "teso::mapeo_se_cambia_en_mandos",
        |i| teso::mapeo_se_cambia_en_mandos(i, a),
        &[a],
    );
    comprobar_ambos("teso::quitar_a_perfil", |i| teso::quitar_a_perfil(i, a), &[a]);
    comprobar_ambos("teso::no_contar_partidas", |i| teso::no_contar_partidas(i, a), &[a]);
    comprobar_ambos("teso::reemplazar_perfil", |i| teso::reemplazar_perfil(i, a), &[a]);
    comprobar_ambos("teso::respaldos_de", |i| teso::respaldos_de(i, a), &[a]);
    comprobar_ambos(
        "teso::volver_al_respaldo_del",
        |i| teso::volver_al_respaldo_del(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::restaurar_respaldo_desc",
        |i| teso::restaurar_respaldo_desc(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::perfil_exportado",
        |i| teso::perfil_exportado(i, a, 2, b),
        &[a, "2", b],
    );
    comprobar_ambos("teso::respaldo_restaurado", |i| teso::respaldo_restaurado(i, 3), &["3"]);
    comprobar_ambos("teso::paso_de_p_a_p1", |i| teso::paso_de_p_a_p1(i, 4), &["P4", "P1"]);
    comprobar_ambos("teso::jugador_n", |i| teso::jugador_n(i, 5), &["5"]);
    comprobar_ambos(
        "teso::perfiles_no_se_pudieron_abrir_aviso",
        |i| teso::perfiles_no_se_pudieron_abrir_aviso(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::perfiles_prefijo_error",
        |i| teso::perfiles_prefijo_error(i, a),
        &[a],
    );
    comprobar_ambos("teso::perfil_se_importo", |i| teso::perfil_se_importo(i, a), &[a]);
    comprobar_ambos(
        "teso::cambio_perfil_no_guardado",
        |i| teso::cambio_perfil_no_guardado(i, a),
        &[a],
    );
    comprobar_ambos(
        "teso::perfil_muestra_portatil",
        |i| teso::perfil_muestra_portatil(i, a),
        &[a],
    );
    assert_eq!(teso::etiqueta_mando_preferido(Idioma::En, "Teclado y ratón"), "Keyboard & mouse");
    assert_eq!(teso::etiqueta_mando_preferido(Idioma::Es, "Teclado y ratón"), "Teclado y ratón");
    assert_eq!(teso::etiqueta_mando_preferido(Idioma::En, c), c);

    // errores de tessel-core
    let damaged = DamagedFileNotice {
        file: PathBuf::from(a),
        aside: PathBuf::from(b),
    };
    comprobar_ambos("errores::archivo_danado", |i| errores::archivo_danado(i, &damaged), &[a, b]);
    for notice in [
        MigrationNotice::Copied(PathBuf::from(a)),
        MigrationNotice::BothHaveData(PathBuf::from(a)),
        MigrationNotice::Untrusted(PathBuf::from(a)),
    ] {
        comprobar_ambos("errores::aviso_migracion", |i| errores::aviso_migracion(i, &notice), &[a]);
    }
    comprobar_ambos(
        "errores::aviso_migracion(DamagedIndex)",
        |i| errores::aviso_migracion(i, &MigrationNotice::DamagedIndex(damaged.clone())),
        &[a, b],
    );
    comprobar_ambos(
        "errores::aviso_apertura_dividida(Damaged)",
        |i| errores::aviso_apertura_dividida(i, &SplitOpenNotice::Damaged(damaged.clone())),
        &[a, b],
    );
    comprobar_ambos(
        "errores::aviso_apertura_dividida(SomeDamaged)",
        |i| {
            errores::aviso_apertura_dividida(i, &SplitOpenNotice::SomeDamaged(damaged.clone()))
        },
        &[a, b],
    );
    comprobar_ambos(
        "errores::aviso_apertura_dividida(ReadFailed)",
        |i| {
            errores::aviso_apertura_dividida(
                i,
                &SplitOpenNotice::ReadFailed(anyhow::Error::new(SplitStoreError::NewerFormat)),
            )
        },
        &[],
    );

    for (err, params) in [
        (SafeStoreError::LockIsSymlink(PathBuf::from(a)), vec![a]),
        (SafeStoreError::LockBusy, vec![]),
        (SafeStoreError::CreateDirFailed(PathBuf::from(a)), vec![a]),
        (SafeStoreError::CheckFileFailed(PathBuf::from(a)), vec![a]),
        (SafeStoreError::AlreadyExists(PathBuf::from(a)), vec![a]),
        (SafeStoreError::SaveOverSymlink(PathBuf::from(a)), vec![a]),
        (SafeStoreError::PrepareSaveFailed(PathBuf::from(a)), vec![a]),
        (SafeStoreError::SaveFailed(PathBuf::from(a)), vec![a]),
        (SafeStoreError::ReadFailed(PathBuf::from(a)), vec![a]),
        (SafeStoreError::MissingFileName, vec![]),
        (SafeStoreError::SetAsideFailed(PathBuf::from(a)), vec![a]),
    ] {
        comprobar_ambos("errores::safe_store", |i| errores::safe_store(i, &err), &params);
    }

    for err in [SplitStoreError::TemporarySession, SplitStoreError::NewerFormat] {
        comprobar_ambos("errores::split_store", |i| errores::split_store(i, &err), &[]);
    }
    comprobar_ambos(
        "errores::portable_mode",
        |i| errores::portable_mode(i, &PortableModeError::MissingUserDataDir),
        &[],
    );

    for (err, params) in [
        (ZipGuardError::TooManySaveFiles { name: a.into(), max_files: 32 }, vec![a, "32"]),
        (
            ZipGuardError::EntryTooLarge { name: a.into(), size: 900, max_entry_bytes: 500 },
            vec![a, "900", "500"],
        ),
        (
            ZipGuardError::TotalTooLarge { name: a.into(), total: 2000, max_total_bytes: 1000 },
            vec![a, "2000", "1000"],
        ),
        (ZipGuardError::TooManyEntries, vec![]),
        (ZipGuardError::OverlappingCheckFailed, vec![]),
        (ZipGuardError::OverlappingEntries, vec![]),
        (ZipGuardError::ReadEntryNameFailed, vec![]),
        (ZipGuardError::SymlinkForbidden, vec![]),
        (ZipGuardError::ZipSlip(a.into()), vec![a]),
        (ZipGuardError::InvalidPath, vec![]),
        (ZipGuardError::ZipBombBlocked, vec![]),
        (ZipGuardError::PathEscape, vec![]),
        (ZipGuardError::ExtractionCapExceeded, vec![]),
    ] {
        comprobar_ambos("errores::zip_guard", |i| errores::zip_guard(i, &err), &params);
    }

    for (err, params) in [
        (MigrationError::ReadDirFailed(PathBuf::from(a)), vec![a]),
        (MigrationError::NoParentDir, vec![]),
        (MigrationError::CreateParentFailed(PathBuf::from(a)), vec![a]),
        (MigrationError::CopyInProgress, vec![]),
        (MigrationError::LegacyNotLocalDir, vec![]),
        (MigrationError::LegacyNotDir, vec![]),
        (MigrationError::LegacyInUse, vec![]),
        (MigrationError::PartialNotLocalDir, vec![]),
        (MigrationError::RemovePartialFailed, vec![]),
        (MigrationError::CopyFailed, vec![]),
        (MigrationError::VerifyFailed, vec![]),
        (MigrationError::TargetNotLocalDir, vec![]),
        (MigrationError::PublishFailed, vec![]),
    ] {
        comprobar_ambos("errores::migracion", |i| errores::migracion(i, &err), &params);
    }

    for (err, params) in [
        (ProfileError::NewerFieldWouldBeLost(a.into()), vec![a]),
        (ProfileError::NewerRemaps, vec![]),
        (ProfileError::IndexParseFailed, vec![]),
        (ProfileError::DeleteCopyFailed(PathBuf::from(a)), vec![a]),
        (ProfileError::IncompleteBundleMissingSave(a.into()), vec![a]),
        (ProfileError::NonLocalPath(PathBuf::from(a)), vec![a]),
        (ProfileError::UnexpectedFileType(PathBuf::from(a)), vec![a]),
        (ProfileError::MissingSave(PathBuf::from(a)), vec![a]),
        (ProfileError::SavesDirNotLocal(PathBuf::from(a)), vec![a]),
        (ProfileError::SaveNotOrdinary(PathBuf::from(a)), vec![a]),
        (ProfileError::SaveNameUnsupported(PathBuf::from(a)), vec![a]),
        (
            ProfileError::ImportStoppedPendingRecovery {
                cause: Arc::new(anyhow::anyhow!(a)),
                undo: Arc::new(anyhow::anyhow!(b)),
            },
            vec![a, b],
        ),
        (ProfileError::ImportRolledBackWithSave(PathBuf::from(a)), vec![a]),
        (ProfileError::AmbiguousRestoreState(a.into()), vec![a]),
        (ProfileError::AmbiguousRestoreCopy(a.into()), vec![a]),
        (ProfileError::UnexpectedState(a.into()), vec![a]),
    ] {
        comprobar_ambos("errores::perfil", |i| errores::perfil(i, &err), &params);
    }

    let io_wrapped = io::Error::other(SafeStoreError::LockBusy);
    assert_ne!(
        errores::formatear_io(Idioma::En, &io_wrapped),
        errores::formatear_io(Idioma::Es, &io_wrapped)
    );
    let anyhow_wrapped = anyhow::Error::new(ProfileError::NewerRemaps);
    assert_ne!(
        errores::formatear_anyhow(Idioma::En, &anyhow_wrapped),
        errores::formatear_anyhow(Idioma::Es, &anyhow_wrapped)
    );
}

#[test]
fn split_screen_launches_are_told_in_both_languages() {
    use tessel_core::split_screen::placement::Status;
    let cada = |nombre, f: &dyn Fn(Idioma) -> String, parametros: &[&str]| comprobar_ambos(nombre, f, parametros);
    for estado in [Status::Missing, Status::Closed, Status::NoScreen, Status::Refused, Status::Moved] {
        let problemas = [(estado, vec![0, 1, 3])];
        cada("ventanas", &|i| dividida::ventanas_con_problema(i, &problemas), &["1, 2", "4"]);
    }
    cada("partidas", &|i| dividida::sin_carpeta_de_partidas(i, "abc"), &["abc"]);
    cada("no lanzó", &|i| dividida::no_se_lanzo_dividida(i, "Uno", "abc"), &["Uno", "abc"]);
    cada("tienda", &|i| dividida::solo_desde_tienda(i, "Steam"), &["Steam"]);
    cada("copias", &|i| dividida::copias_abiertas(i, 2, 5, "abc"), &["2", "5", "abc"]);
    cada("lanzado", &|i| dividida::lanzado_dividida(i, "Uno", 3), &["Uno", "3"]);
    cada("sin programa", &|i| dividida::sin_programa_que_abrir(i, "Uno"), &["Uno"]);
    let varios = [(Status::Missing, vec![1, 2]), (Status::Closed, vec![3])];
    assert!(
        dividida::ventanas_con_problema(Idioma::Es, &varios)
            .starts_with("Jugadores 2 y 3: no apareció su ventana. Jugador 4: el juego se cerró")
    );
    assert!(
        dividida::ventanas_con_problema(Idioma::En, &varios)
            .starts_with("Players 2 and 3: the window did not appear. Player 4: the game closed")
    );
}

#[test]
fn an_error_with_a_cause_is_translated_too() {
    // Leer una carpeta como archivo falla en todos los sistemas, con la causa debajo.
    let raiz = tempfile::tempdir().unwrap();
    let carpeta = raiz.path().to_path_buf();
    let error = tessel_core::safe_store::load_toml::<std::collections::BTreeMap<String, String>>(&carpeta)
        .err()
        .expect("una carpeta no se lee como archivo");
    let ruta = carpeta.display();
    let en = errores::formatear_anyhow(Idioma::En, &error);
    let es = errores::formatear_anyhow(Idioma::Es, &error);
    assert!(en.starts_with(&format!("Cannot read {ruta}: ")), "{en}");
    assert!(es.starts_with(&format!("No se puede leer {ruta}: ")), "{es}");
    assert_eq!(es, format!("{error:#}"));
}

/// Excepciones justificadas de literales con grafía o palabras en español fuera de `idioma/`:
/// - Claves persistidas en disco (`ajustes.json` / `profile.toml`) que se traducen al dibujarse.
/// - IDs internos de elementos GPUI (no se muestran al usuario).
/// - Nombres propios o títulos de juegos de muestra (la spec indica no traducirlos).
const EXCEPCIONES_ESPANOL: &[(&str, &str)] = &[
    // Claves de acción persistidas en disco (traducidas en UI con `etiqueta_accion`)
    ("views/controller_lab.rs", "Confirmar"),
    ("views/controller_lab.rs", "Cancelar"),
    ("views/controller_lab.rs", "Acción 1"),
    ("views/controller_lab.rs", "Acción 2"),
    ("views/controller_lab.rs", "Menú"),
    ("views/controller_lab.rs", "Disparo"),
    ("views/controller_lab.rs", "Pausa"),
    ("views/controller_lab.rs", "Apuntar"),
    ("views/controller_lab.rs", "Movimiento"),
    ("views/controller_lab.rs", "Cámara"),
    ("views/controller_lab.rs", "Izquierda"),
    ("views/controller_lab.rs", "Derecha"),
    ("views/controller_lab.rs", "Avanzar"),
    ("views/controller_lab.rs", "Retroceder"),
    ("views/controller_lab.rs", "Correr"),
    ("views/controller_lab.rs", "Saltar"),
    ("views/controller_lab.rs", "Interactuar"),
    ("views/controller_lab.rs", "Desplazar"),
    // Fila ilustrativa de teclas de un teclado físico
    ("views/controller_lab.rs", "Caps A S D F G H J K L Ñ"),
    // Claves de mando preferido persistidas en perfil (traducidas con `etiqueta_mando_preferido`)
    ("views/teso/perfiles.rs", "Teclado y ratón"),
    ("views/teso/perfiles.rs", "Genérico"),
    ("perfiles/estado.rs", "Teclado y ratón"),
    ("perfiles/estado.rs", "Saltar"),
    ("perfiles/estado.rs", "Recargar"),
    // IDs internos de botones de la barra lateral (el texto visible viene de `idioma::general`)
    ("views/shell.rs", "Bibliotecas"),
    ("views/shell.rs", "Amigos"),
    ("views/shell.rs", "Mandos"),
    // Títulos de juegos de muestra y nombres propios de amigos de muestra
    ("state/mod.rs", "Café de Medianoche"),
    ("views/u7_data.rs", "Sofía Vega"),
    ("views/u7_data.rs", "Diego Ríos"),
    ("views/u7_data.rs", "Camila Méndez"),
];

fn recopilar_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("leer carpeta src") {
        let path = entry.expect("entrada src").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "idioma") {
                continue;
            }
            recopilar_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && path.file_name().is_none_or(|n| n != "pruebas.rs")
        {
            out.push(path);
        }
    }
}

fn extraer_literales(linea: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = linea.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        // Saltar literales de carácter ('a', '\'', '"') para no confundir '"'.
        if bytes[i] == b'\'' {
            if bytes.get(i + 1) == Some(&b'\\') && bytes.get(i + 3) == Some(&b'\'') {
                i += 4;
                continue;
            }
            if let Some(rest) = linea.get(i + 1..)
                && let Some(ch) = rest.chars().next()
            {
                let next = i + 1 + ch.len_utf8();
                if bytes.get(next) == Some(&b'\'') {
                    i = next + 1;
                    continue;
                }
            }
        }
        if bytes[i] == b'"' {
            let mut literal = String::new();
            let mut escape = false;
            i += 1;
            let rest = &linea[i..];
            let mut consumed = 0;
            for ch in rest.chars() {
                consumed += ch.len_utf8();
                if escape {
                    literal.push(ch);
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == '"' {
                    break;
                } else {
                    literal.push(ch);
                }
            }
            i += consumed;
            out.push(literal);
            continue;
        }
        if let Some(ch) = linea[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn es_identificador_interno(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.' | '/'))
}

fn parece_espanol_visible(s: &str) -> bool {
    if es_identificador_interno(s) {
        return false;
    }
    if s.chars()
        .any(|c| matches!(c, 'á' | 'é' | 'í' | 'ó' | 'ú' | 'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'ñ' | 'Ñ' | 'ü' | 'Ü' | '¿' | '¡' | '«' | '»'))
    {
        return true;
    }
    const PALABRAS_UI: &[&str] = &[
        "Guardar",
        "Cancelar",
        "Abrir",
        "Cerrar",
        "Volver",
        "Jugador",
        "Jugadores",
        "Mandos",
        "Ajustes",
        "Biblioteca",
        "Bibliotecas",
        "Perfiles",
        "No se ",
        "No hay ",
        "Elige ",
        "Pulsa ",
        "Arrastra",
        "Haz clic",
        "Confirmar",
        "Restablecer",
        "Escaneando",
        "Conectado",
        "Desconectado",
        "Sin registro",
        "Sin verificar",
        "Teclado",
    ];
    PALABRAS_UI.iter().any(|palabra| s.contains(palabra))
}

#[test]
fn sin_cadenas_visibles_en_espanol_fuera_de_idioma() {
    let src_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut archivos = Vec::new();
    recopilar_rs(&src_root, &mut archivos);
    archivos.sort();

    let mut hallazgos = Vec::new();
    for archivo in archivos {
        let rel = archivo
            .strip_prefix(&src_root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let contenido = fs::read_to_string(&archivo).expect("leer archivo rs");
        // Sangría del elemento que solo existe en las pruebas. Lo que sigue después sí se revisa.
        let mut solo_pruebas: Option<usize> = None;
        for (idx, linea) in contenido.lines().enumerate() {
            let trimmed = linea.trim_start();
            let sangria = linea.len() - trimmed.len();
            if let Some(suya) = solo_pruebas {
                let cierra = trimmed.starts_with('}') || trimmed.ends_with([';', ',']);
                if sangria == suya && cierra && !trimmed.starts_with('#') {
                    solo_pruebas = None;
                }
                continue;
            }
            if trimmed.starts_with("#[cfg(test)]") || trimmed.starts_with("#[cfg(all(test,") {
                solo_pruebas = Some(sangria);
                continue;
            }
            if trimmed.starts_with("//") {
                continue;
            }
            // Registros internos y aserciones de desarrollador no son texto visible.
            if trimmed.contains("eprintln!(")
                || trimmed.contains("println!(")
                || trimmed.contains(".expect(")
                || trimmed.contains("panic!(")
                || trimmed.contains("debug_assert")
            {
                continue;
            }
            for literal in extraer_literales(linea) {
                if parece_espanol_visible(&literal)
                    && !EXCEPCIONES_ESPANOL.contains(&(rel.as_str(), literal.as_str()))
                {
                    hallazgos.push(format!("{rel}:{}: {literal:?}", idx + 1));
                }
            }
        }
    }

    assert!(
        hallazgos.is_empty(),
        "Quedan cadenas visibles en español fuera de idioma/:\n{}",
        hallazgos.join("\n")
    );
}

#[test]
fn handler_messages_are_told_in_both_languages() {
    use crate::handlers::Fallo;
    use tessel_handlers::{
        apply::ApplyError,
        format::{Handler, Permission},
        moved::FileState,
    };

    let a = "__PARAM_A__";
    for permission in [Permission::Options, Permission::ChangeFiles, Permission::CreateFiles, Permission::SeparateSaves] {
        comprobar_ambos("handlers::permiso", |i| handlers::permiso(i, permission).to_owned(), &[]);
    }
    comprobar_ambos("handlers::ficha", |i| handlers::ficha(i, "1.2.3", a, "CC0", [2, 8]), &["1.2.3", a, "CC0", "2–8"]);
    comprobar_ambos("handlers::ningun_juego", |i| handlers::ningun_juego(i, a), &[a]);
    comprobar_ambos("handlers::mas_lineas", |i| handlers::mas_lineas(i, 3), &["3"]);
    comprobar_ambos("handlers::agregado", |i| handlers::agregado(i, a), &[a]);
    comprobar_ambos("handlers::cambiaron_despues", |i| handlers::cambiaron_despues(i, &[a.to_owned()]), &[a]);
    comprobar_ambos("handlers::opciones_aplicadas", |i| handlers::opciones_aplicadas(i, 3, &[a.to_owned()]), &["3", a]);
    for files in [1, 3] {
        let count = files.to_string();
        comprobar_ambos("handlers::borrar_respaldo", |i| handlers::borrar_respaldo(i, a, files, "1.5 KB"), &[a, &count, "1.5 KB"]);
    }
    comprobar_ambos("handlers::de_una_a_otra", |i| handlers::de_una_a_otra(i, a, "__PARAM_B__"), &[a, "__PARAM_B__"]);
    for state in [FileState::AsLeft, FileState::Original, FileState::Changed, FileState::Missing] {
        comprobar_ambos("handlers::estado", |i| handlers::estado(i, a, state), &[a]);
    }
    comprobar_ambos("handlers::lejos", |i| handlers::lejos(i, a, "__PARAM_B__"), &[a, "__PARAM_B__"]);
    let otros = Fallo::Juego(ApplyError::OtherPlayers { accepted: 4, now: 2 });
    comprobar_ambos("handlers::sin_separar", |i| handlers::sin_separar(i, &otros), &["4", "2"]);
    comprobar_ambos("handlers::sin_opciones", |i| handlers::sin_opciones(i, &otros), &["4", "2"]);
    let failed = || ApplyError::Failed { path: a.into(), error: "disk".into() };
    for error in [
        ApplyError::NoProgram(a.into()),
        ApplyError::MissingFile(a.into()),
        ApplyError::AlreadyApplied(a.into()),
        ApplyError::OtherProgram(a.into()),
        ApplyError::Incomplete(a.into()),
        failed(),
        ApplyError::NotRestored(Box::new(failed())),
    ] {
        comprobar_ambos("handlers::fallo", |i| handlers::fallo(i, &Fallo::Juego(error.clone())), &[a]);
    }
    comprobar_ambos("handlers::fallo", |i| handlers::fallo(i, &Fallo::Juego(ApplyError::NotThisGame)), &[]);
    comprobar_ambos("handlers::fallo", |i| handlers::fallo(i, &Fallo::Disco(a.into())), &[a]);
    comprobar_ambos("handlers::fallo", |i| handlers::fallo(i, &Fallo::Lleno(200)), &["200"]);
    let ejemplo = include_str!("../../../tessel-handlers/ejemplos/configuracion-local.toml");
    let roto = ejemplo.replace("1.0.0", "uno").replace("config/red.cfg", "../red.cfg");
    let rejected = Handler::parse(&roto).unwrap_err();
    comprobar_ambos("handlers::fallo", |i| handlers::fallo(i, &Fallo::Rechazado(rejected.clone())), &["version: ", "\n"]);
}

#[test]
fn los_textos_de_crear_un_handler_estan_en_los_dos_idiomas() {
    let [a, b, c, d] = ["__UNO__", "__DOS__", "__TRES__", "__CUATRO__"];
    comprobar_ambos("crear::motor", |i| crear::motor(i, a), &[a]);
    comprobar_ambos("crear::ajuste", |i| crear::ajuste(i, a, b, c, d), &[a, b, c, d]);
    comprobar_ambos("crear::del_catalogo", |i| crear::del_catalogo(i, a, b, c), &[a, b, c]);
    comprobar_ambos("crear::cuantos", |i| crear::cuantos(i, 3, 41), &["3", "41"]);
    comprobar_ambos("crear::TECLADOS_GUIA", |i| crear::TECLADOS_GUIA.get(i).to_owned(), &["Alt+Tab"]);
    comprobar_ambos("crear::sin_teclados", |i| crear::sin_teclados(i, a), &[a]);
    use tessel_handlers::catalog::CatalogError;
    for error in [CatalogError::Network(a.into()), CatalogError::BadIndex, CatalogError::Changed] {
        comprobar_ambos("handlers::catalogo", |i| handlers::fallo(i, &crate::handlers::Fallo::Catalogo(error.clone())), &[]);
    }
}

#[test]
fn los_textos_de_los_mods_estan_en_los_dos_idiomas() {
    for activo in [true, false] {
        comprobar_ambos("mods::cambiar", |i| mods::cambiar(i, "Zelda 42", activo), &["Zelda 42"]);
    }
}

#[test]
fn los_textos_de_la_partida_estan_en_los_dos_idiomas() {
    use tessel_net::streaming::StreamError;
    let a = "Zelda 42";
    comprobar_ambos("partida::mando", |i| partida::mando(i, 3), &["3"]);
    comprobar_ambos("partida::partida_de", |i| partida::partida_de(i, a), &[a]);
    comprobar_ambos("partida::miran", |i| partida::miran(i, &[]), &[]);
    comprobar_ambos("partida::miran", |i| partida::miran(i, &[a, "Beto"]), &[a, "Beto"]);
    for error in [
        StreamError::NotSupported,
        StreamError::AntiCheat(None),
        StreamError::NoWindow,
        StreamError::AlreadySharing,
    ] {
        comprobar_ambos("partida::fallo", |i| partida::fallo(i, &error), &[]);
    }
    let error = StreamError::AntiCheat(Some("BattlEye"));
    comprobar_ambos("partida::fallo", |i| partida::fallo(i, &error), &["BattlEye"]);
    comprobar_ambos("partida::fallo", |i| partida::fallo(i, &StreamError::Failed(a.into())), &[a]);
}

#[test]
fn los_textos_de_amigos_estan_en_los_dos_idiomas() {
    use tessel_net::online::OnlineError;
    let a = "__PARAM_A__";
    for error in [OnlineError::BadCode, OnlineError::Yourself, OnlineError::TooMany, OnlineError::InUse] {
        comprobar_ambos("amigos::fallo", |i| amigos::fallo(i, &error), &[]);
        assert_ne!(amigos::fallo(Idioma::En, &error), amigos::fallo(Idioma::Es, &error));
    }
    comprobar_ambos("amigos::fallo", |i| amigos::fallo(i, &OnlineError::Failed(a.into())), &[a]);
    comprobar_ambos("amigos::fallo", |i| amigos::fallo(i, &OnlineError::Damaged(a.into())), &[a]);
    comprobar_ambos("amigos::sin_nombre", |i| amigos::sin_nombre(i, a), &[a]);
    comprobar_ambos("amigos::cuantos", |i| amigos::cuantos(i, 3, 8), &["3", "8"]);
}

#[test]
fn los_textos_de_la_sala_estan_en_los_dos_idiomas() {
    use tessel_net::room::{End, RoomError};
    let a = "__PARAM_A__";
    comprobar_ambos("sala::sala_de", |i| sala::sala_de(i, a), &[a]);
    comprobar_ambos("sala::cuantos", |i| sala::cuantos(i, 3, 8), &["3", "8"]);
    for fin in [End::Closed, End::Lost] {
        comprobar_ambos("sala::fin", |i| sala::fin(i, fin).to_owned(), &[]);
    }
    for error in [
        RoomError::BadCode,
        RoomError::NotLocal,
        RoomError::Unreachable,
        RoomError::Refused,
        RoomError::Full,
        RoomError::OtherVersion,
    ] {
        comprobar_ambos("sala::fallo", |i| sala::fallo(i, &error), &[]);
        assert_ne!(sala::fallo(Idioma::En, &error), sala::fallo(Idioma::Es, &error));
    }
    comprobar_ambos("sala::fallo", |i| sala::fallo(i, &RoomError::Failed(a.into())), &[a]);
}

#[test]
fn recursos_y_avisos_en_ambos_idiomas() {
    comprobar_ambos("secciones::capacidad", |i| secciones::capacidad(i, 8 << 30, Some(2 << 30)), &["8.0 GB", "2.0 GB"]);
    comprobar_ambos("secciones::espacio", |i| secciones::espacio(i, 5 << 30, 1 << 30), &["5.0 GB", "1.0 GB"]);
    comprobar_ambos("tablero::aviso_memoria", |i| {
        tablero::aviso_memoria(i, 3, Some(2 << 30), Some(1 << 30)).unwrap()
    }, &["3", "2.0 GB", "RAM", "1.0 GB", "VRAM"]);
    for idioma in Idioma::ALL {
        assert!(tablero::aviso_memoria(idioma, 3, None, None).is_none());
    }
}
