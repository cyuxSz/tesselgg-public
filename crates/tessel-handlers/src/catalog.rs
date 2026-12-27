//! El catálogo de handlers: una lista y un archivo por handler, en una dirección fija. Lo que se baja se
//! comprueba con la huella de la lista y con las mismas reglas que un archivo elegido a mano. Bajar uno no
//! lo aplica.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    apply::hash,
    format::{Handler, MAX_BYTES, Name, Rejected, extension, is_portable_path},
};

/// Se decide al compilar. Sin ella, la aplicación no ofrece ningún catálogo.
pub const ADDRESS: Option<&str> = option_env!("TESSELGG_CATALOGO");
pub const INDEX: &str = "catalogo.json";
pub const MAX_INDEX: usize = 2 * 1024 * 1024;
const MAX_LISTED: usize = 5000;
const FORMAT: i64 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub id: String,
    pub version: String,
    #[serde(rename = "autor")]
    pub author: String,
    #[serde(rename = "nombre")]
    pub name: Name,
    #[serde(rename = "programa")]
    pub program: String,
    #[serde(rename = "jugadores")]
    pub players: [u8; 2],
    pub sha256: String,
}

#[derive(Serialize, Deserialize)]
struct Index {
    formato: i64,
    handlers: Vec<Listed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogError {
    /// No se pudo bajar.
    Network(String),
    /// La lista no se entiende o es de una versión más nueva.
    BadIndex,
    /// El archivo no es el que dice la lista.
    Changed,
    Rejected(Rejected),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(error) => write!(f, "No se pudo bajar: {error}"),
            Self::BadIndex => f.write_str("La lista no se entiende"),
            Self::Changed => f.write_str("El archivo no es el que dice la lista"),
            Self::Rejected(rejected) => rejected.fmt(f),
        }
    }
}

impl std::error::Error for CatalogError {}

/// Baja un archivo por su nombre, con un tope de tamaño.
pub trait Fetch {
    fn get(&self, name: &str, max: usize) -> Result<Vec<u8>, String>;
}

fn file_name(id: &str) -> String {
    format!("{}.toml", id.to_lowercase())
}

fn listed(raw: &[u8], handler: &Handler) -> Listed {
    Listed {
        id: handler.id().to_owned(),
        version: handler.version().to_owned(),
        author: handler.author().to_owned(),
        name: handler.name().clone(),
        program: handler.program().to_owned(),
        players: handler.players(),
        sha256: hash(raw),
    }
}

/// La lista. Una entrada que no serviría para bajar nada se salta.
pub fn list(web: &dyn Fetch) -> Result<Vec<Listed>, CatalogError> {
    let raw = web.get(INDEX, MAX_INDEX).map_err(CatalogError::Network)?;
    let index: Index = serde_json::from_slice(&raw).map_err(|_| CatalogError::BadIndex)?;
    if index.formato != FORMAT {
        return Err(CatalogError::BadIndex);
    }
    let good = |one: &Listed| {
        crate::format::valid_id(&one.id)
            && is_portable_path(&one.program)
            && extension(&one.program) == "exe"
            && one.sha256.len() == 64
            && [&one.name.en, &one.name.es, &one.author, &one.version].iter().all(|text| {
                text.len() <= 256 && !text.chars().any(crate::format::hides)
            })
    };
    Ok(index.handlers.into_iter().filter(good).take(MAX_LISTED).collect())
}

/// Baja uno y comprueba que es el de la lista. Devuelve también sus bytes, para guardarlos tal cual.
pub fn download(web: &dyn Fetch, wanted: &Listed) -> Result<(Vec<u8>, Handler), CatalogError> {
    let raw = web.get(&file_name(&wanted.id), MAX_BYTES).map_err(CatalogError::Network)?;
    if hash(&raw) != wanted.sha256 {
        return Err(CatalogError::Changed);
    }
    let unreadable = |error: std::str::Utf8Error| CatalogError::Rejected(Rejected::Unreadable(error.to_string()));
    let handler = Handler::parse(std::str::from_utf8(&raw).map_err(unreadable)?).map_err(CatalogError::Rejected)?;
    // Lo que se enseñó antes de bajarlo tiene que ser verdad.
    if listed(&raw, &handler) != *wanted {
        return Err(CatalogError::Changed);
    }
    Ok((raw, handler))
}

/// La lista para publicar una carpeta de handlers. Devuelve el nombre de cada archivo y la lista.
pub fn publish(files: &[Vec<u8>]) -> Result<(Vec<String>, String), Rejected> {
    if files.len() > MAX_LISTED {
        return Err(Rejected::Unreadable(format!("El catálogo admite hasta {MAX_LISTED} handlers")));
    }
    let mut all = Vec::new();
    for raw in files {
        let text = std::str::from_utf8(raw).map_err(|error| Rejected::Unreadable(error.to_string()))?;
        let handler = Handler::parse(text)?;
        if all.iter().any(|other: &Listed| other.id.eq_ignore_ascii_case(handler.id())) {
            return Err(Rejected::Unreadable(format!("«{}» está repetido", handler.id())));
        }
        all.push(listed(raw, &handler));
    }
    let names = all.iter().map(|one| file_name(&one.id)).collect();
    let index = Index { formato: FORMAT, handlers: all };
    let json = serde_json::to_string_pretty(&index).map_err(|error| Rejected::Unreadable(error.to_string()))?;
    if json.len() > MAX_INDEX {
        return Err(Rejected::Unreadable(format!("El catálogo supera los {MAX_INDEX} bytes")));
    }
    Ok((names, json))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas_rutas;
    use std::collections::BTreeMap;

    struct Folder(BTreeMap<String, Vec<u8>>);

    impl Fetch for Folder {
        fn get(&self, name: &str, max: usize) -> Result<Vec<u8>, String> {
            self.0.get(name).filter(|raw| raw.len() <= max).cloned().ok_or_else(|| "no está".to_owned())
        }
    }

    #[test]
    fn publishing_respects_both_limits() {
        assert!(matches!(publish(&vec![Vec::new(); MAX_LISTED + 1]), Err(Rejected::Unreadable(_))));
        let example = include_str!("../ejemplos/configuracion-local.toml").replace("TesselGG", &"a".repeat(200));
        let files: Vec<_> = (0..MAX_LISTED)
            .map(|n| example.replace("configuracion-local", &format!("juego-{n}")).into_bytes())
            .collect();
        assert!(matches!(publish(&files), Err(Rejected::Unreadable(reason)) if reason.contains("bytes")));
    }

    #[test]
    fn what_is_downloaded_is_what_was_listed() {
        let example = include_bytes!("../ejemplos/configuracion-local.toml").to_vec();
        let (names, index) = publish(&[example.clone()]).unwrap();
        assert!(publish(&[example.clone(), example.clone()]).is_err());
        let mut web = Folder(BTreeMap::from([(INDEX.to_owned(), index.clone().into()), (names[0].clone(), example.clone())]));
        let all = list(&web).unwrap();
        assert_eq!(all.len(), 1);
        let (raw, handler) = download(&web, &all[0]).unwrap();
        assert_eq!((raw, handler.id()), (example.clone(), all[0].id.as_str()));

        for bad in ["../otro.exe", "C:/otro.exe", "bin/otro.dll", "CON.exe"] {
            web.0.insert(INDEX.to_owned(), index.replace(&all[0].program, bad).into());
            assert_eq!(list(&web), Ok(Vec::new()));
        }
        for &bad in pruebas_rutas::RUTAS {
            for from in [&all[0].id, &all[0].program] {
                web.0.insert(INDEX.to_owned(), index.replace(from, bad).into());
                assert_eq!(list(&web), Ok(Vec::new()), "{from} por {bad}");
            }
        }
        web.0.insert(INDEX.to_owned(), index.clone().into());

        // Otra versión, otro contenido o una lista que promete otra cosa: no se guarda nada.
        let mut lying = all[0].clone();
        lying.author = "Otra persona".into();
        assert_eq!(download(&web, &lying).unwrap_err(), CatalogError::Changed);
        web.0.insert(names[0].clone(), [example.as_slice(), b"\n"].concat());
        assert_eq!(download(&web, &all[0]).unwrap_err(), CatalogError::Changed);
        web.0.remove(&names[0]);
        assert!(matches!(download(&web, &all[0]), Err(CatalogError::Network(_))));

        // Una entrada que saldría de la carpeta se salta, y una lista más nueva no se adivina.
        web.0.insert(INDEX.to_owned(), index.replace(&all[0].id, "../otro").into());
        assert_eq!(list(&web), Ok(Vec::new()));
        web.0.insert(INDEX.to_owned(), index.replace("\"formato\": 1", "\"formato\": 2").into());
        assert_eq!(list(&web), Err(CatalogError::BadIndex));
    }
}
