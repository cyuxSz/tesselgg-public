//! Los handlers que el usuario agregó y lo que hay aplicado en sus juegos. Aquí se lee y se escribe en
//! disco; la pantalla lo llama siempre desde otro hilo.

use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

use tessel_core::{safe_store::write_atomic_with, security::resolve_confined_path};
use tessel_handlers::{
    catalog::CatalogError,
    apply::{Applied, ApplyError, Away, all_applied, away_backups, damaged_backups},
    format::{Handler, MAX_BYTES, Rejected},
    moved::{Candidate, Known, Leftover, candidates, leftover},
};

/// Los que se leen, como mucho.
const MAX_HANDLERS: usize = 200;
/// Lo que se enseña de cada cambio, por lado.
const MAX_LINES: usize = 12;

#[derive(Clone, Debug)]
pub struct Carpetas {
    guardados: PathBuf,
    pub respaldos: PathBuf,
    /// Las carpetas de la biblioteca, donde buscar un juego que se movió.
    pub conocidas: Vec<Known>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallo {
    Rechazado(Rejected),
    Juego(ApplyError),
    Disco(String),
    /// Ya hay tantos guardados como se leen.
    Lleno(usize),
    Catalogo(CatalogError),
}

impl From<std::io::Error> for Fallo {
    fn from(error: std::io::Error) -> Self {
        Self::Disco(error.to_string())
    }
}

#[derive(Default, Debug)]
pub struct Lista {
    pub handlers: Vec<Handler>,
    /// Archivos que ya no se aceptan y respaldos dañados, y por qué.
    pub rotos: Vec<(String, Fallo)>,
    /// Carpeta de cada juego y qué tiene aplicado.
    pub aplicados: Vec<(PathBuf, Applied)>,
    /// Respaldos de juegos que ya no están en su carpeta.
    pub lejos: Vec<Lejos>,
}

/// Un respaldo sin su juego y dónde puede estar ahora.
#[derive(Debug)]
pub struct Lejos {
    pub respaldo: Away,
    pub candidatas: Vec<Candidate>,
    /// Lo que se borraría si se quita. Ausente si el juego puede seguir en alguna parte.
    pub sobrante: Option<Leftover>,
}

fn leer_uno(file: &Path) -> Result<(Vec<u8>, Handler), Fallo> {
    // «archivo.txt:oculto» es otro contenido escondido en el mismo archivo, y Windows quita los puntos y
    // espacios del final. Las carpetas las eligió el usuario: pueden ser enlaces suyos.
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if name.contains(':') || name.ends_with(['.', ' ']) {
        return Err(Fallo::Disco(std::io::Error::from(ErrorKind::InvalidFilename).to_string()));
    }
    let mut raw = Vec::new();
    fs::File::open(file)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut raw)?;
    let text = std::str::from_utf8(&raw)
        .map_err(|error| Fallo::Rechazado(Rejected::Unreadable(error.to_string())))?;
    let handler = Handler::parse(text).map_err(Fallo::Rechazado)?;
    Ok((raw, handler))
}

fn solo_toml(entradas: fs::ReadDir) -> impl Iterator<Item = PathBuf> {
    entradas
        .filter_map(|entrada| Some(entrada.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
}

impl Carpetas {
    pub fn en(datos: &Path) -> Self {
        Self { guardados: datos.join("handlers"), respaldos: datos.join("respaldos-handlers"), conocidas: Vec::new() }
    }

    fn archivo(&self, id: &str) -> PathBuf {
        self.guardados.join(format!("{}.toml", id.to_lowercase()))
    }

    pub fn leer(&self) -> Result<Lista, Fallo> {
        let mut lista = Lista {
            aplicados: all_applied(&self.respaldos).map_err(Fallo::Juego)?,
            lejos: away_backups(&self.respaldos)
                .map_err(Fallo::Juego)?
                .into_iter()
                .map(|respaldo| Lejos {
                    candidatas: candidates(&respaldo, &self.conocidas, &self.respaldos),
                    sobrante: leftover(&respaldo, &self.conocidas, &self.respaldos).ok().flatten(),
                    respaldo,
                })
                .collect(),
            // Se dice su carpeta: los originales pueden seguir dentro.
            rotos: damaged_backups(&self.respaldos)
                .map_err(Fallo::Juego)?
                .iter()
                .map(|dir| (legible(dir), Fallo::Juego(ApplyError::DamagedBackup)))
                .collect(),
            ..Lista::default()
        };
        let entradas = match fs::read_dir(&self.guardados) {
            Ok(entradas) => entradas,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(lista),
            Err(error) => return Err(error.into()),
        };
        let mut archivos: Vec<PathBuf> = solo_toml(entradas).collect();
        archivos.sort();
        for path in archivos.into_iter().take(MAX_HANDLERS) {
            match leer_uno(&path) {
                // Con otro nombre de archivo no se podría quitar ni reemplazar.
                Ok((_, handler)) if self.archivo(handler.id()) == path => lista.handlers.push(handler),
                Ok(_) => {}
                Err(fallo) => {
                    let nombre = path.file_name().unwrap_or_default().to_string_lossy();
                    lista.rotos.push((nombre.into_owned(), fallo));
                }
            }
        }
        Ok(lista)
    }

    /// Comprueba un archivo y guarda una copia. Uno con el mismo id se reemplaza.
    pub fn agregar(&self, file: &Path) -> Result<Handler, Fallo> {
        let (raw, handler) = leer_uno(file)?;
        self.guardar(&raw, handler)
    }

    /// Lo mismo con uno ya comprobado, tal como está escrito.
    pub fn guardar(&self, raw: &[u8], handler: Handler) -> Result<Handler, Fallo> {
        fs::create_dir_all(&self.guardados)?;
        let archivo = self.archivo(handler.id());
        // Uno de más se guardaría sin salir nunca en la lista.
        if !archivo.exists() && solo_toml(fs::read_dir(&self.guardados)?).count() >= MAX_HANDLERS {
            return Err(Fallo::Lleno(MAX_HANDLERS));
        }
        write_atomic_with(&archivo, |out| Ok(out.write_all(raw)?))
            .map_err(|error| Fallo::Disco(error.root_cause().to_string()))?;
        Ok(handler)
    }

    /// Lo aplicado en los juegos sigue ahí y se puede deshacer.
    pub fn quitar(&self, id: &str) -> Result<(), Fallo> {
        Ok(fs::remove_file(self.archivo(id))?)
    }
}

/// Los juegos que tienen el programa de un handler.
pub fn compatibles(juegos: Vec<(String, PathBuf)>, program: &str) -> Vec<(String, PathBuf)> {
    juegos.into_iter()
        .filter(|(_, dir)| {
            // La carpeta del juego puede ser un enlace del usuario; lo que hay dentro, no.
            let dir = fs::canonicalize(dir);
            dir.is_ok_and(|dir| resolve_confined_path(&dir, program).is_ok_and(|file| file.is_file()))
        })
        .collect()
}

/// Una ruta como la escribe Windows, sin el prefijo de las rutas completas.
pub fn legible(path: &Path) -> String {
    let path = path.to_string_lossy();
    path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
}

/// El nombre de la carpeta de un juego.
pub fn nombre_de_carpeta(path: &Path) -> String {
    path.file_name().map_or_else(|| legible(path), |name| name.to_string_lossy().into_owned())
}

/// Lo que miden unos archivos, para leerlo.
pub fn tamano(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.1} KB", bytes as f64 / 1024.),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

/// Las líneas que cambian en un archivo.
#[derive(Debug, PartialEq, Eq)]
pub struct Diferencia {
    pub antes: Vec<String>,
    pub despues: Vec<String>,
    /// Las que no caben, contando los dos lados.
    pub mas: usize,
}

/// La marca del salto se añade al mostrar la línea: el archivo puede traer una flecha escrita.
fn lineas(texto: &str, marcar: bool) -> Vec<(&str, bool)> {
    let mut lineas: Vec<_> = texto.lines().map(|linea| (linea, false)).collect();
    if marcar && texto.ends_with('\n') && let Some(ultima) = lineas.last_mut() {
        ultima.1 = true;
    }
    lineas
}

pub fn diferencia(antes: &str, despues: &str) -> Diferencia {
    let marcar = !antes.is_empty() && !despues.is_empty() && antes.ends_with('\n') != despues.ends_with('\n');
    let (a, b) = (lineas(antes, marcar), lineas(despues, marcar));
    let (a, b): (Vec<_>, Vec<_>) = if a.len() == b.len() {
        a.into_iter().zip(b).filter(|(a, b)| a != b).unzip()
    } else {
        let inicio = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
        let (a, b) = (&a[inicio..], &b[inicio..]);
        let fin = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
        (a[..a.len() - fin].to_vec(), b[..b.len() - fin].to_vec())
    };
    let mas = a.len().saturating_sub(MAX_LINES) + b.len().saturating_sub(MAX_LINES);
    let corta = |lineas: Vec<(&str, bool)>| {
        lineas.into_iter().take(MAX_LINES)
            .map(|(texto, salto)| if salto { format!("{texto}↵") } else { texto.to_owned() })
            .collect()
    };
    Diferencia { antes: corta(a), despues: corta(b), mas }
}

#[cfg(test)]
#[path = "../../tessel-handlers/src/pruebas_rutas.rs"]
mod pruebas_rutas;

#[cfg(test)]
mod tests {
    use super::*;
    use tessel_handlers::apply::{apply, plan};

    const EJEMPLO: &str = include_str!("../../tessel-handlers/ejemplos/configuracion-local.toml");

    #[test]
    fn a_handler_is_checked_copied_replaced_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let carpetas = Carpetas::en(&dir.path().join("datos"));
        let vacia = carpetas.leer().unwrap();
        assert!(vacia.handlers.is_empty() && vacia.rotos.is_empty() && vacia.aplicados.is_empty());

        let file = dir.path().join("de fuera.toml");
        fs::write(&file, EJEMPLO).unwrap();
        carpetas.agregar(&file).unwrap();
        fs::write(&file, EJEMPLO.replace("1.0.0", "1.1.0")).unwrap();
        carpetas.agregar(&file).unwrap();
        let lista = carpetas.leer().unwrap();
        assert_eq!(lista.handlers.len(), 1);
        assert_eq!(lista.handlers[0].version(), "1.1.0");

        // Uno que no sirve no se guarda ni toca el que había.
        for &ruta in pruebas_rutas::RUTAS.iter().chain(&["../red.cfg"]) {
            for original in ["configuracion-local", "bin/juego.exe", "config/video.ini", "config/red.cfg", "config/tessel.txt"] {
                fs::write(&file, EJEMPLO.replace(original, ruta)).unwrap();
                assert!(matches!(carpetas.agregar(&file), Err(Fallo::Rechazado(Rejected::Problems(_)))),
                    "{original} por {ruta}");
            }
        }
        fs::write(&file, vec![b'#'; MAX_BYTES + 1]).unwrap();
        assert_eq!(carpetas.agregar(&file).unwrap_err(), Fallo::Rechazado(Rejected::TooBig));
        assert_eq!(carpetas.leer().unwrap().handlers, lista.handlers);

        // Uno dañado se dice y no tapa a los demás.
        fs::write(carpetas.guardados.join("roto.toml"), "nada").unwrap();
        let con_roto = carpetas.leer().unwrap();
        assert_eq!((con_roto.handlers.len(), con_roto.rotos.len()), (1, 1));
        assert_eq!(con_roto.rotos[0].0, "roto.toml");

        carpetas.quitar(lista.handlers[0].id()).unwrap();
        assert!(carpetas.leer().unwrap().handlers.is_empty());
    }

    #[test]
    fn the_chosen_file_cannot_hide_another_content() {
        let dir = tempfile::tempdir().unwrap();
        let carpetas = Carpetas::en(&dir.path().join("datos"));
        let file = dir.path().join("mio.toml");
        fs::write(&file, EJEMPLO).unwrap();
        #[cfg(windows)]
        fs::write(dir.path().join("mio.toml:oculto"), EJEMPLO).unwrap();
        for name in ["mio.toml:oculto", "mio.toml::$DATA", "mio.toml.", "mio.toml "] {
            let bad = Fallo::Disco(std::io::Error::from(ErrorKind::InvalidFilename).to_string());
            assert_eq!(carpetas.agregar(&dir.path().join(name)).unwrap_err(), bad, "{name}");
        }
        assert!(carpetas.leer().unwrap().handlers.is_empty());
        // Una carpeta del usuario que es un enlace, como Documentos en otro disco, sí sirve.
        let otra = tempfile::tempdir().unwrap();
        pruebas_rutas::unir(dir.path(), &otra.path().join("enlace"));
        carpetas.agregar(&otra.path().join("enlace/mio.toml")).unwrap();
        assert_eq!(carpetas.leer().unwrap().handlers.len(), 1);
    }

    #[test]
    fn a_damaged_backup_is_shown_with_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let juego = dir.path().join("juego");
        for folder in ["bin", "config"] {
            fs::create_dir_all(juego.join(folder)).unwrap();
        }
        fs::write(juego.join("bin/juego.exe"), "").unwrap();
        fs::write(juego.join("config/video.ini"), "[Video]\nPantallaCompleta=1\n").unwrap();
        fs::write(juego.join("config/red.cfg"), "max_jugadores 1\n").unwrap();
        let carpetas = Carpetas::en(&dir.path().join("datos"));
        let listo = plan(&Handler::parse(EJEMPLO).unwrap(), &juego, 2).unwrap();
        apply(&listo, &carpetas.respaldos).unwrap();
        assert!(carpetas.leer().unwrap().rotos.is_empty());

        // Movido no está dañado: sale aparte, con la carpeta para la que se hizo.
        let root = juego.canonicalize().unwrap();
        fs::rename(&juego, dir.path().join("otro sitio")).unwrap();
        let lista = carpetas.leer().unwrap();
        assert!(lista.aplicados.is_empty() && lista.rotos.is_empty());
        assert_eq!((lista.lejos.len(), &lista.lejos[0].respaldo.root), (1, &root));
        fs::rename(dir.path().join("otro sitio"), &juego).unwrap();
        assert!(carpetas.leer().unwrap().lejos.is_empty());

        let respaldo = fs::read_dir(&carpetas.respaldos)
            .unwrap()
            .map(|entrada| entrada.unwrap().path())
            .find(|path| path.is_dir())
            .unwrap();
        fs::write(respaldo.join("respaldo.toml"), "roto").unwrap();
        let lista = carpetas.leer().unwrap();
        assert!(lista.aplicados.is_empty());
        assert_eq!(lista.rotos, [(legible(&respaldo), Fallo::Juego(ApplyError::DamagedBackup))]);
    }

    #[test]
    fn only_games_with_the_program_are_offered() {
        let dir = tempfile::tempdir().unwrap();
        let (bueno, otro) = (dir.path().join("bueno"), dir.path().join("otro"));
        fs::create_dir_all(bueno.join("bin")).unwrap();
        fs::create_dir_all(&otro).unwrap();
        fs::write(bueno.join("bin/juego.exe"), "").unwrap();
        pruebas_rutas::unir(&bueno.join("bin"), &otro.join("bin"));
        let enlace = dir.path().join("enlace");
        pruebas_rutas::unir(&bueno, &enlace);
        let bien = [("Bueno".to_owned(), bueno), ("Enlace".to_owned(), enlace)];
        let juegos = bien.iter().cloned().chain([("Otro".to_owned(), otro)]).collect();
        assert_eq!(compatibles(juegos, "bin/juego.exe"), bien);
    }

    #[test]
    fn only_the_lines_that_change_are_shown() {
        let d = diferencia("a\nb\nc\nd\n", "a\nB\nc\nD\n");
        assert_eq!((d.antes, d.despues, d.mas), (vec!["b".into(), "d".into()], vec!["B".into(), "D".into()], 0));
        let d = diferencia("a\nc\n", "a\nb\nc\n");
        assert_eq!((d.antes, d.despues), (vec![], vec!["b".to_owned()]));
        let largo = "x\n".repeat(MAX_LINES + 3);
        let d = diferencia("", &largo);
        assert_eq!((d.despues.len(), d.mas), (MAX_LINES, 3));
    }

    #[test]
    fn a_change_in_the_last_line_break_is_seen() {
        let d = diferencia("a\n", "a↵");
        assert_eq!(d.antes, ["a↵"]);
        assert_eq!(d.despues, ["a↵"]);
        let d = diferencia("a\nb\r\n", "a\nb");
        assert_eq!((d.antes, d.despues), (vec!["b↵".to_owned()], vec!["b".to_owned()]));
    }

    #[test]
    fn one_handler_too_many_is_refused_but_replacing_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let carpetas = Carpetas::en(dir.path());
        let file = dir.path().join("de fuera.toml");
        fs::write(&file, EJEMPLO).unwrap();
        fs::create_dir_all(&carpetas.guardados).unwrap();
        for i in 1..MAX_HANDLERS {
            fs::write(carpetas.guardados.join(format!("a{i}.toml")), "").unwrap();
        }
        carpetas.agregar(&file).unwrap();
        carpetas.agregar(&file).unwrap();
        let id = Handler::parse(EJEMPLO).unwrap().id().to_owned();
        fs::write(&file, EJEMPLO.replace(&id, "uno-mas")).unwrap();
        assert_eq!(carpetas.agregar(&file).unwrap_err(), Fallo::Lleno(MAX_HANDLERS));
    }

    #[test]
    fn sizes_are_easy_to_read() {
        assert_eq!([0, 1023, 1024, 1536, 1_048_576].map(tamano), ["0 B", "1023 B", "1.0 KB", "1.5 KB", "1.0 MB"]);
        assert_eq!(nombre_de_carpeta(Path::new("juegos/Uno")), "Uno");
    }

    #[test]
    fn paths_are_shown_without_the_long_prefix() {
        assert_eq!(legible(Path::new(r"\\?\C:\Juegos\Uno")), r"C:\Juegos\Uno");
        assert_eq!(legible(Path::new("juegos/uno")), "juegos/uno");
    }
}
