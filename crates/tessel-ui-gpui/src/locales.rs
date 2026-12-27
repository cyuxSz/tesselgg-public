//! Carpetas de juegos locales. Las elige quien usa la app y responde por ellas: aquí no se comprueba
//! de dónde salió un juego ni se bloquea ninguno.

use std::path::{Path, PathBuf};

use crate::idioma::{self, Idioma};
use crate::state::ThemeAtmosphereStore;

/// El mismo texto en el aviso, en «Acerca de» y en el README.
pub fn responsabilidad(idioma: Idioma) -> &'static str {
    idioma::biblioteca::LOCAL_RESPONSABILIDAD.get(idioma)
}

/// Recuerda que el aviso se leyó. Sin la casilla marcada no hace nada.
pub fn aceptar(ajustes: &mut ThemeAtmosphereStore, marcada: bool) -> bool {
    ajustes.local_notice_accepted |= marcada;
    marcada
}

/// Agrega una carpeta a la lista, o dice por qué no.
pub fn agregar(ajustes: &mut ThemeAtmosphereStore, carpeta: &Path) -> Result<(), String> {
    let idioma = ajustes.idioma;
    if !ajustes.local_notice_accepted {
        return Err(idioma::biblioteca::LOCAL_LEER_AVISO.get(idioma).to_owned());
    }
    // Los ajustes son texto: una ruta que no lo es no se podría guardar.
    let Some(texto) = carpeta.to_str() else {
        return Err(idioma::biblioteca::LOCAL_NOMBRE_NO_GUARDABLE.get(idioma).to_owned());
    };
    if !carpeta.is_absolute() || !carpeta.is_dir() {
        return Err(idioma::biblioteca::local_carpeta_no_encontrada(idioma, texto));
    }
    if ajustes.local_folders.iter().any(|ya| misma(Path::new(ya), carpeta)) {
        return Err(idioma::biblioteca::LOCAL_YA_EN_LISTA.get(idioma).to_owned());
    }
    ajustes.local_folders.push(texto.to_owned());
    Ok(())
}

/// La saca de la lista. En el disco no cambia nada.
pub fn quitar(ajustes: &mut ThemeAtmosphereStore, carpeta: &str) {
    ajustes.local_folders.retain(|ya| ya != carpeta);
}

pub fn rutas(ajustes: &ThemeAtmosphereStore) -> Vec<PathBuf> {
    ajustes.local_folders.iter().map(PathBuf::from).collect()
}

fn misma(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Lo que se entiende de la lista guardada, y si hubo que descartar algo.
pub fn leer(json: &serde_json::Value) -> (Vec<String>, bool) {
    let Some(lista) = json.as_array() else {
        return (Vec::new(), true);
    };
    let buenas: Vec<String> = lista
        .iter()
        .filter_map(|ruta| ruta.as_str())
        .filter(|ruta| Path::new(ruta).is_absolute())
        .map(str::to_owned)
        .collect();
    let perdidas = buenas.len() != lista.len();
    (buenas, perdidas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{SETTINGS_FILE, load, save};
    use std::fs;

    #[test]
    fn cancelar_no_agrega_nada_y_aceptar_se_recuerda_al_reiniciar() {
        let datos = tempfile::tempdir().unwrap();
        let juegos = tempfile::tempdir().unwrap();
        let mut ajustes = ThemeAtmosphereStore::default();
        // Cancelar, o aceptar sin la casilla, deja todo igual, también al reiniciar.
        assert!(!aceptar(&mut ajustes, false));
        assert!(agregar(&mut ajustes, juegos.path()).is_err());
        assert_eq!(ajustes, ThemeAtmosphereStore::default());
        save(datos.path(), &ajustes).unwrap();
        assert!(!load(datos.path()).theme.local_notice_accepted);

        assert!(aceptar(&mut ajustes, true));
        agregar(&mut ajustes, juegos.path()).unwrap();
        save(datos.path(), &ajustes).unwrap();
        let vuelto = load(datos.path());
        assert!(vuelto.notice.is_none() && vuelto.theme.local_notice_accepted);
        assert_eq!(rutas(&vuelto.theme), [juegos.path()]);
    }

    #[test]
    fn la_lista_acepta_solo_carpetas_que_existen_y_sin_repetir() {
        let raiz = tempfile::tempdir().unwrap();
        let rara = raiz.path().join("Juegos ñ 上海.exe");
        let archivo = raiz.path().join("archivo");
        fs::create_dir(&rara).unwrap();
        fs::write(&archivo, b"").unwrap();
        let mut ajustes = ThemeAtmosphereStore { local_notice_accepted: true, ..Default::default() };
        // Parece un programa, pero es una carpeta. Vacía también vale: los juegos llegan después.
        agregar(&mut ajustes, &rara).unwrap();
        for mala in [archivo, raiz.path().join("no-existe"), PathBuf::new(), PathBuf::from("juegos")] {
            assert!(agregar(&mut ajustes, &mala).is_err(), "{mala:?}");
        }
        // Escrita de otra forma sigue siendo la misma.
        for repetida in [rara.clone(), rara.join("."), rara.join("..").join("Juegos ñ 上海.exe")] {
            assert!(agregar(&mut ajustes, &repetida).is_err(), "{repetida:?}");
        }
        // Una dentro de otra sí se puede.
        agregar(&mut ajustes, raiz.path()).unwrap();
        assert_eq!(ajustes.local_folders.len(), 2);
        quitar(&mut ajustes, rara.to_str().unwrap());
        assert_eq!(rutas(&ajustes), [raiz.path()]);
        assert!(rara.is_dir());
    }

    #[test]
    fn una_lista_danada_conserva_lo_bueno_y_una_copia_del_original() {
        let datos = tempfile::tempdir().unwrap();
        let juegos = tempfile::tempdir().unwrap();
        let buena = juegos.path().to_str().unwrap();
        // Aunque el disco ya no esté, la carpeta sigue en la lista: puede ser uno externo.
        let ausente = juegos.path().join("disco-externo");
        let ausente = ausente.to_str().unwrap();
        for (guardado, quedan, avisa) in [
            (serde_json::json!([buena, ausente]), vec![buena, ausente], false),
            (serde_json::json!([]), vec![], false),
            (serde_json::json!([7, buena, null, "relativa", ""]), vec![buena], true),
            (serde_json::json!("roto"), vec![], true),
        ] {
            let dir = datos.path().join(quedan.len().to_string() + &avisa.to_string());
            save(&dir, &ThemeAtmosphereStore { intensity_pct: 73, ..Default::default() }).unwrap();
            let archivo = dir.join(SETTINGS_FILE);
            let mut json: serde_json::Value =
                serde_json::from_slice(&fs::read(&archivo).unwrap()).unwrap();
            json["local_folders"] = guardado.clone();
            fs::write(&archivo, json.to_string()).unwrap();
            let leido = load(&dir);
            assert_eq!(leido.theme.local_folders, quedan, "{guardado}");
            assert_eq!(leido.theme.intensity_pct, 73);
            assert_eq!(leido.notice.is_some(), avisa, "{guardado}");
            let copias = fs::read_dir(&dir).unwrap().flatten();
            let copias = copias.filter(|e| e.file_name().to_string_lossy().contains("danado")).count();
            assert_eq!(copias, usize::from(avisa), "{guardado}");
        }
    }

    #[test]
    fn el_readme_avisa_lo_mismo() {
        // Está en inglés y más corto. Sin esto, el aviso se podría perder al reescribirlo.
        let readme = include_str!("../../../README.md");
        for parte in ["does not include, download", "You choose", "the right to use"] {
            assert!(readme.contains(parte), "README: {parte}");
            assert!(responsabilidad(Idioma::En).contains(parte), "aplicación: {parte}");
        }
    }
}
