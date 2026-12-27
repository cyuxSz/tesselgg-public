//! La carpeta `ambientes` del usuario: leerla, crearla y duplicar en ella.

use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use super::{
    Ambiente, AmbienteId, Catalogo, Danado, MAX_ID, carpeta::Carpeta, catalogo, instalar,
};
use crate::idioma::{self, Idioma};

const CARPETA: &str = "ambientes";
const MAX_BYTES: u64 = 64 * 1024;
const MAX_ARCHIVOS: usize = 200;
/// Contando lo que no es un ambiente. Con más, la carpeta no se usa.
const MAX_ENTRADAS: usize = 5_000;

/// Dónde van los ambientes del usuario dentro de los datos de la app.
pub fn carpeta(datos: &Path) -> PathBuf {
    datos.join(CARPETA)
}

static MI_CARPETA: OnceLock<PathBuf> = OnceLock::new();

/// Fija la carpeta de esta sesión. Sin ella solo hay ambientes de fábrica.
pub fn usar_carpeta(dir: PathBuf) {
    let _ = MI_CARPETA.set(dir);
}

pub fn mi_carpeta() -> Option<&'static Path> {
    MI_CARPETA.get().map(PathBuf::as_path)
}

/// Vuelve a leer la carpeta y deja lo leído para toda la app.
pub fn recargar(idioma: Idioma) -> Arc<Catalogo> {
    instalar(cargar(mi_carpeta(), idioma));
    catalogo()
}

fn leer_archivo(carpeta: &Carpeta, nombre: &OsStr, idioma: Idioma) -> Result<String, String> {
    let no_se_pudo =
        |error: io::Error| idioma::ajustes::amb_no_se_pudo_leer(idioma, &error.to_string());
    let grande = || idioma::ajustes::AMB_PESA_MAS_64.get(idioma).to_owned();
    let archivo = carpeta.leer(nombre, idioma)?;
    if archivo.metadata().map_err(no_se_pudo)?.len() > MAX_BYTES {
        return Err(grande());
    }
    // El tope se repite al leer: el archivo puede crecer entre medias.
    let mut bytes = Vec::new();
    archivo
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(no_se_pudo)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(grande());
    }
    String::from_utf8(bytes).map_err(|error| {
        let antes = &error.as_bytes()[..error.utf8_error().valid_up_to()];
        let linea = antes.iter().filter(|b| **b == b'\n').count() + 1;
        idioma::ajustes::amb_no_es_utf8(idioma, linea)
    })
}

/// Nombres `.toml` de la carpeta, en orden.
fn nombres_toml(carpeta: &Carpeta, idioma: Idioma) -> Result<Vec<OsString>, String> {
    let mut nombres = carpeta
        .nombres(MAX_ENTRADAS)
        .map_err(|error| idioma::ajustes::amb_no_se_pudo_leer_entera(idioma, &error.to_string()))?;
    if nombres.len() > MAX_ENTRADAS {
        return Err(idioma::ajustes::amb_demasiadas_entradas(idioma, MAX_ENTRADAS));
    }
    nombres.retain(|nombre| {
        Path::new(nombre)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
    });
    nombres.sort();
    Ok(nombres)
}

/// Los de fábrica y los de `dir`. Nada de la carpeta puede hacerla fallar: lo que no sirve queda
/// en `danados` con su motivo.
pub fn cargar(dir: Option<&Path>, idioma: Idioma) -> Catalogo {
    let mut catalogo = Catalogo::de_fabrica();
    let Some(dir) = dir else { return catalogo };
    let leida = Carpeta::abrir(dir, idioma).and_then(|abierta| match abierta {
        Some(carpeta) => nombres_toml(&carpeta, idioma).map(|nombres| Some((carpeta, nombres))),
        None => Ok(None),
    });
    let (carpeta, nombres) = match leida {
        Ok(Some(leida)) => leida,
        Ok(None) => return catalogo,
        Err(error) => {
            catalogo.danados.push(Danado {
                archivo: CARPETA.to_owned(),
                error,
            });
            return catalogo;
        }
    };
    sumar(&mut catalogo, &carpeta, &nombres, idioma);
    catalogo
}

/// Lee los archivos de la carpeta y los suma al catálogo.
fn sumar(catalogo: &mut Catalogo, carpeta: &Carpeta, nombres: &[OsString], idioma: Idioma) {
    if nombres.len() > MAX_ARCHIVOS {
        catalogo.danados.push(Danado {
            archivo: CARPETA.to_owned(),
            error: idioma::ajustes::amb_tope_archivos(
                idioma,
                nombres.len(),
                MAX_ARCHIVOS,
                nombres.len() - MAX_ARCHIVOS,
            ),
        });
    }
    for nombre in nombres.iter().take(MAX_ARCHIVOS) {
        let leido = leer_archivo(carpeta, nombre, idioma)
            .and_then(|toml| Ambiente::leer(&toml, idioma))
            .and_then(|ambiente| {
                let id = ambiente.id().as_str();
                match catalogo.dueno(id) {
                    None => Ok(ambiente),
                    Some(otro) if otro.de_fabrica => {
                        Err(idioma::ajustes::amb_id_de_fabrica(idioma, id))
                    }
                    Some(_) => Err(idioma::ajustes::amb_id_repetido(idioma, id)),
                }
            });
        match leido {
            Ok(mut ambiente) => {
                ambiente.archivo = nombre.to_string_lossy().into_owned();
                catalogo.ambientes.push(ambiente);
            }
            Err(error) => catalogo.danados.push(Danado {
                archivo: nombre.to_string_lossy().into_owned(),
                error,
            }),
        }
    }
}

/// Crea la carpeta si falta y la abre comprobada: un enlace en su sitio se rechaza.
fn asegurar(dir: &Path, idioma: Idioma) -> Result<Carpeta, String> {
    let abrir = || {
        Carpeta::abrir(dir, idioma)
            .map_err(|error| idioma::ajustes::amb_carpeta_error(idioma, &error))
    };
    if let Some(carpeta) = abrir()? {
        return Ok(carpeta);
    }
    fs::create_dir_all(dir)
        .map_err(|error| idioma::ajustes::amb_crear_carpeta_error(idioma, &error.to_string()))?;
    abrir()?.ok_or_else(|| idioma::ajustes::AMB_CARPETA_DESAPARECIO.get(idioma).to_owned())
}

/// Deja la carpeta lista para enseñarla en el explorador de archivos.
pub fn preparar(dir: &Path, idioma: Idioma) -> Result<(), String> {
    asegurar(dir, idioma).map(drop)
}

fn nombre_de_copia(id: &AmbienteId) -> String {
    format!("{}.toml", id.as_str())
}

/// Si la copia recién hecha es la que quedó en el catálogo. Otro archivo pudo llegar a la vez con su
/// mismo id, o la carpeta llenarse.
pub fn copia_lista(catalogo: &Catalogo, id: &AmbienteId) -> bool {
    catalogo
        .buscar(id)
        .is_some_and(|ambiente| ambiente.archivo == nombre_de_copia(id))
}

/// Guarda una copia editable con un id y un archivo nuevos. Nunca pisa nada.
pub fn duplicar(
    dir: &Path,
    catalogo: &Catalogo,
    id: &AmbienteId,
    idioma: Idioma,
) -> Result<AmbienteId, String> {
    let ambiente = catalogo
        .buscar(id)
        .ok_or_else(|| idioma::ajustes::AMB_YA_NO_ESTA.get(idioma).to_owned())?;
    let carpeta = asegurar(dir, idioma)?;
    let ocupados = nombres_toml(&carpeta, idioma)
        .map_err(|error| idioma::ajustes::amb_carpeta_error(idioma, &error))?;
    if ocupados.len() >= MAX_ARCHIVOS {
        return Err(idioma::ajustes::amb_ya_hay_maximo(idioma, MAX_ARCHIVOS));
    }
    // Los ids se miran ahora en la carpeta: el catálogo puede ser de antes de que llegara un archivo.
    let mut actual = Catalogo::de_fabrica();
    sumar(&mut actual, &carpeta, &ocupados, idioma);
    // Puede haber tantos ids ocupados en la carpeta de ahora como en el catálogo de antes.
    for numero in 1..=2 * MAX_ARCHIVOS + 1 {
        let cola = if numero == 1 {
            "-copia".to_owned()
        } else {
            format!("-copia-{numero}")
        };
        let base = id.as_str();
        let base = &base[..base.len().min(MAX_ID - cola.len())];
        let nuevo = AmbienteId::new(&format!("{base}{cola}"))?;
        // Los que se cargaron antes siguen ocupados aunque su archivo no se pueda leer ahora.
        if actual.dueno(nuevo.as_str()).or_else(|| catalogo.dueno(nuevo.as_str())).is_some() {
            continue;
        }
        let nombre = OsString::from(nombre_de_copia(&nuevo));
        let mut archivo = match carpeta.crear(&nombre) {
            Ok(archivo) => archivo,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(idioma::ajustes::amb_duplicar_error(idioma, &error.to_string()));
            }
        };
        let guardado = ambiente.copia(nuevo.clone(), idioma).and_then(|texto| {
            archivo
                .write_all(texto.as_bytes())
                .and_then(|()| archivo.sync_all())
                .map_err(|error| error.to_string())
        });
        if let Err(error) = guardado {
            let _ = carpeta.descartar(&nombre, archivo);
            return Err(idioma::ajustes::amb_duplicar_error(idioma, &error));
        }
        return Ok(nuevo);
    }
    Err(idioma::ajustes::AMB_SIN_NOMBRE_LIBRE.get(idioma).to_owned())
}
