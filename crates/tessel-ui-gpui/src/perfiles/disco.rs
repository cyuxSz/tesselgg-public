//! Todo lo que lee o escribe perfiles. Corre en su propio hilo, nunca al dibujar.

use std::{
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result, bail, ensure};
use flume::{Receiver, Sender};
use tessel_core::{
    profile_migration::open_profiles,
    profiles::{
        ImportChoice, PlayerProfile, ProfileConflict, ProfileIndex, ProfileStore, count_saves,
        export_tesselprofile, export_tesselprofile_new, import_tesselprofile_confirmed,
        import_tesselprofile_safe, list_rollbacks, restore_rollback, rollback_time,
    },
};

use super::{cambiar_boton, mapeo_de, poner_mapeo, ruta_simple, teso_de};
use crate::{
    idioma::{self, Idioma},
    state::{CambioBoton, SeatProfile},
    teso::Teso,
};

pub const EXTENSION: &str = "tesselprofile";

/// Lo que el usuario tenía en los ajustes antes de que hubiera perfiles.
#[derive(Clone, Debug, PartialEq)]
pub struct Adopcion {
    pub teso: Teso,
    pub mapeo: SeatProfile,
}

pub struct Carpetas {
    pub perfiles: PathBuf,
    /// De donde se traen los de versiones anteriores.
    pub anterior: Option<PathBuf>,
    /// `None` si los ajustes no se pudieron leer: se copiarán cuando se pueda.
    pub adopcion: Option<Adopcion>,
}

/// Lo que hay en disco después de cada pedido.
#[derive(Clone, Debug, Default)]
pub struct Foto {
    pub indice: ProfileIndex,
    /// Partidas que un juego guardó durante una importación que no terminó.
    pub recuperadas: Vec<PathBuf>,
    /// Copias de importaciones terminadas que ya se pueden limpiar.
    pub copias: Vec<PathBuf>,
}

/// Un cambio del índice. Se aplica igual en pantalla, al momento, y sobre lo que haya en disco.
#[derive(Clone, Debug, PartialEq)]
pub enum Cambio {
    Crear(Box<PlayerProfile>),
    Renombrar(String, String),
    Elegir(String),
    Mando(String, String),
    Teso(String, Teso),
    Mapeo { id: String, teclado: bool, cambio: CambioBoton },
    Quitar(String),
}

impl Cambio {
    /// Devuelve lo que haya que avisar.
    pub fn aplicar(&self, indice: &mut ProfileIndex, idioma: Idioma) -> Result<Option<String>> {
        let buscar = |indice: &mut ProfileIndex, id: &str| -> Result<usize> {
            let mut perfiles = indice.store.profiles.iter();
            perfiles
                .position(|p| p.id == id)
                .context(idioma::teso::PERFIL_YA_NO_EXISTE.get(idioma))
        };
        match self {
            Self::Crear(perfil) => indice.store.upsert((**perfil).clone()),
            Self::Renombrar(id, nombre) => {
                let i = buscar(indice, id)?;
                indice.store.profiles[i].nickname = nombre.trim().to_owned();
            }
            Self::Mando(id, mando) => {
                let i = buscar(indice, id)?;
                indice.store.profiles[i].preferred_controller = mando.clone();
            }
            Self::Mapeo { id, teclado, cambio } => {
                let i = buscar(indice, id)?;
                cambiar_boton(&mut indice.store.profiles[i], *teclado, cambio)?;
            }
            Self::Teso(id, teso) => {
                let i = buscar(indice, id)?;
                let entendido = |codigo: &str| Teso::desde_codigo(codigo).is_ok();
                if indice.store.profiles[i].set_teso(&teso.codigo(), entendido) {
                    return Ok(Some(
                        idioma::teso::TESO_ANTERIOR_GUARDADO.get(idioma).to_owned(),
                    ));
                }
            }
            Self::Elegir(id) => {
                buscar(indice, id)?;
                indice.active = Some(id.clone());
            }
            Self::Quitar(id) => {
                let i = buscar(indice, id)?;
                ensure!(
                    indice.store.profiles.len() > 1,
                    idioma::teso::MINIMO_UN_PERFIL.get(idioma)
                );
                indice.store.profiles.remove(i);
                indice.active = indice.active_profile().map(|p| p.id.clone());
            }
        }
        Ok(None)
    }
}

/// La primera vez, el Teso y el mapeo de los ajustes pasan al perfil del usuario. Nunca pisan los
/// de un perfil que ya tenga los suyos.
fn adoptar(indice: &mut ProfileIndex, ajustes: &Adopcion, idioma: Idioma) -> Result<()> {
    if indice.active.is_some() {
        return Ok(());
    }
    let nada_que_traer = ajustes.teso == Teso::default() && ajustes.mapeo == SeatProfile::default();
    let ya_traido = |p: &PlayerProfile| {
        teso_de(p).as_ref() == Some(&ajustes.teso) && mapeo_de(p) == ajustes.mapeo
    };
    let sin_datos = |p: &PlayerProfile| !p.extra.contains_key("teso") && !p.has_remaps();
    let sirve = |p: &PlayerProfile| nada_que_traer || sin_datos(p) || ya_traido(p);
    let perfiles = &mut indice.store.profiles;
    if !perfiles.first().is_some_and(sirve) {
        perfiles.push(PlayerProfile::new(idioma::teso::MI_PERFIL.get(idioma), 0));
    }
    let i = if perfiles.first().is_some_and(sirve) { 0 } else { perfiles.len() - 1 };
    if sin_datos(&perfiles[i]) {
        perfiles[i].set_teso(&ajustes.teso.codigo(), |_| true);
        poner_mapeo(&mut perfiles[i], &ajustes.mapeo)?;
    }
    indice.active = Some(perfiles[i].id.clone());
    Ok(())
}

/// Si reemplazar cambiaría un Teso que esta versión no entiende: el motor no los sabe leer. Basta
/// con lo que se enseñó, porque el motor no importa nada si el perfil ya es otro.
fn pierde_teso(visto: &ProfileConflict) -> bool {
    visto.local_profile.as_ref().is_some_and(|local| {
        let nuevo = visto.bundle_profile.extra.get("teso");
        local.teso().is_some()
            && teso_de(local).is_none()
            && nuevo.is_some_and(|nuevo| nuevo.as_str() != local.teso())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Respaldo {
    /// Nombre del archivo dentro de la carpeta del perfil.
    pub archivo: String,
    pub fecha: String,
}

#[derive(Clone, Debug)]
pub enum Pedido {
    Abrir,
    Cambiar(Cambio),
    /// Qué partidas tiene un perfil, antes de quitarlo.
    Contar(String),
    Exportar { id: String, destino: PathBuf },
    /// Sin elección, un perfil que ya existe no se toca y se responde con el conflicto.
    Importar { paquete: PathBuf, eleccion: Option<(ImportChoice, Box<ProfileConflict>)> },
    Respaldos(String),
    Restaurar { id: String, archivo: String },
    /// «Ya la revisé».
    Revisada(PathBuf),
    Limpiar(Vec<PathBuf>),
}

#[derive(Clone, Debug)]
pub enum Resultado {
    /// Avisos de la apertura.
    Abierto(Vec<String>),
    /// Con los avisos de lo que sí se hizo, como apartar un índice dañado: no se repiten.
    NoAbre {
        error: String,
        avisos: Vec<String>,
    },
    /// Con lo que haya que decir.
    Hecho(Option<String>),
    Fallo(String),
    /// Partidas y respaldos de un perfil.
    Cuenta { id: String, cuenta: Result<(usize, usize), String> },
    /// El perfil como quedó guardado.
    Importado(Box<PlayerProfile>),
    Conflicto {
        paquete: PathBuf,
        conflicto: Box<ProfileConflict>,
        /// Partidas que ya hay en esta PC.
        locales: Result<usize, String>,
    },
    Respaldos { id: String, lista: Vec<Respaldo> },
}

#[derive(Clone, Debug)]
pub struct Respuesta {
    /// El número del pedido que responde.
    pub turno: u64,
    /// `None` si ni siquiera se pudo volver a leer.
    pub foto: Option<Foto>,
    pub resultado: Resultado,
}

fn texto(error: &anyhow::Error, idioma: Idioma) -> String {
    ruta_simple(&idioma::errores::formatear_anyhow(idioma, error))
}

impl Carpetas {
    fn foto(&self) -> Result<Foto> {
        // Primero esto: termina de deshacer una importación cortada antes de leer el índice.
        let (_, recuperadas) = ProfileStore::load_with_recovered_saves(&self.perfiles)?;
        Ok(Foto {
            indice: ProfileStore::load_index(&self.perfiles)?,
            recuperadas,
            copias: ProfileStore::kept_copies(&self.perfiles)?,
        })
    }

    /// Deja en `avisos` lo que haya que decir, también si después falla.
    fn abrir(&self, avisos: &mut Vec<String>, idioma: Idioma) -> Result<Foto> {
        let abiertos = open_profiles(&self.perfiles, self.anterior.as_deref())?;
        avisos.extend(
            abiertos
                .typed_notices
                .iter()
                .map(|aviso| ruta_simple(&idioma::errores::aviso_migracion(idioma, aviso))),
        );
        if let Some(ajustes) = &self.adopcion {
            ProfileStore::edit(&self.perfiles, |indice| adoptar(indice, ajustes, idioma))
                .context(idioma::teso::NO_PASAR_TESO_MAPEO.get(idioma))?;
        }
        self.foto()
    }

    pub fn atender(&self, pedido: Pedido, idioma: Idioma) -> (Option<Foto>, Resultado) {
        let resultado = match pedido {
            Pedido::Abrir => {
                let mut avisos = Vec::new();
                return match self.abrir(&mut avisos, idioma) {
                    Ok(foto) => (Some(foto), Resultado::Abierto(avisos)),
                    Err(error) => (
                        None,
                        Resultado::NoAbre {
                            error: texto(&error, idioma),
                            avisos,
                        },
                    ),
                };
            }
            pedido => self
                .hacer(pedido, idioma)
                .unwrap_or_else(|error| Resultado::Fallo(texto(&error, idioma))),
        };
        (self.foto().ok(), resultado)
    }

    fn hacer(&self, pedido: Pedido, idioma: Idioma) -> Result<Resultado> {
        let dir = &self.perfiles;
        Ok(match pedido {
            Pedido::Abrir => bail!(idioma::teso::PERFILES_YA_ABIERTOS.get(idioma)),
            Pedido::Cambiar(cambio) => Resultado::Hecho(
                ProfileStore::edit(dir, |indice| cambio.aplicar(indice, idioma))?.1,
            ),
            Pedido::Contar(id) => {
                let cuenta = count_saves(dir, &id)
                    .and_then(|partidas| Ok((partidas, list_rollbacks(dir, &id)?.len())))
                    .map_err(|error| texto(&error, idioma));
                Resultado::Cuenta { id, cuenta }
            }
            Pedido::Exportar { id, destino } => {
                let (destino, confirmado) = self.destino(destino, idioma)?;
                let store = ProfileStore::load(dir)?;
                let perfil = store
                    .profiles
                    .iter()
                    .find(|p| p.id == id)
                    .context(idioma::teso::PERFIL_YA_NO_EXISTE.get(idioma))?;
                let exportar = if confirmado { export_tesselprofile } else { export_tesselprofile_new };
                let partidas = exportar(dir, perfil, &destino)?;
                let destino_texto = ruta_simple(&destino.display().to_string());
                Resultado::Hecho(Some(idioma::teso::perfil_exportado(
                    idioma,
                    &perfil.nickname,
                    partidas,
                    &destino_texto,
                )))
            }
            Pedido::Importar { paquete, eleccion } => {
                let mut store = ProfileStore::load_after_import_recovery(dir)?;
                let importado = match eleccion {
                    Some((eleccion, visto)) => {
                        ensure!(
                            eleccion != ImportChoice::Replace || !pierde_teso(&visto),
                            idioma::teso::NO_IMPORTA_PIERDE_TESO.get(idioma)
                        );
                        import_tesselprofile_confirmed(dir, &paquete, &mut store, eleccion, &visto)
                    }
                    None => import_tesselprofile_safe(dir, &paquete, &mut store, None),
                };
                match importado {
                    Ok(perfil) => Resultado::Importado(Box::new(perfil)),
                    Err(error) => match error.downcast::<ProfileConflict>() {
                        Ok(conflicto) => Resultado::Conflicto {
                            paquete,
                            locales: count_saves(dir, &conflicto.id)
                                .map_err(|e| texto(&e, idioma)),
                            conflicto: Box::new(conflicto),
                        },
                        Err(error) => {
                            return Err(error.context(idioma::teso::NO_SE_IMPORTO.get(idioma)));
                        }
                    },
                }
            }
            Pedido::Respaldos(id) => {
                let rutas = list_rollbacks(dir, &id)?;
                let lista = rutas.iter().filter_map(|ruta| {
                    Some(Respaldo {
                        archivo: ruta.file_name()?.to_str()?.to_owned(),
                        fecha: fecha(rollback_time(ruta)?, idioma),
                    })
                });
                Resultado::Respaldos { lista: lista.collect(), id }
            }
            Pedido::Restaurar { id, archivo } => {
                let store = ProfileStore::load_after_import_recovery(dir)?;
                let partidas = restore_rollback(dir, &id, &archivo, &store)?;
                Resultado::Hecho(Some(idioma::teso::respaldo_restaurado(idioma, partidas)))
            }
            Pedido::Revisada(partida) => {
                ProfileStore::dismiss_recovered_save(dir, &partida)?;
                Resultado::Hecho(Some(idioma::teso::REVISADA_OK.get(idioma).to_owned()))
            }
            Pedido::Limpiar(copias) => {
                let borradas = ProfileStore::clean_kept_copies(dir, &copias)?;
                Resultado::Hecho(Some(idioma::teso::copias_borradas(idioma, borradas)))
            }
        })
    }

    /// Completa la extensión y dice si el selector ya preguntó por ese nombre exacto: solo entonces
    /// se puede reemplazar. Nunca deja escribir dentro de la carpeta de perfiles.
    fn destino(&self, elegido: PathBuf, idioma: Idioma) -> Result<(PathBuf, bool)> {
        let con_extension = elegido.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
        let destino = if con_extension {
            elegido
        } else {
            let mut nombre = elegido
                .file_name()
                .context(idioma::teso::FALTA_NOMBRE_ARCHIVO.get(idioma))?
                .to_owned();
            nombre.push(format!(".{EXTENSION}"));
            elegido.with_file_name(nombre)
        };
        let carpeta = destino.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let carpeta = carpeta
            .canonicalize()
            .context(idioma::teso::CARPETA_ELEGIDA_NO_EXISTE.get(idioma))?;
        ensure!(
            !carpeta.starts_with(self.perfiles.canonicalize()?),
            idioma::teso::CARPETA_NO_PERFILES.get(idioma)
        );
        Ok((destino, con_extension))
    }
}

/// Fecha y hora de esta PC.
fn fecha(segundos: u64, idioma: Idioma) -> String {
    let momento = i64::try_from(segundos).ok().and_then(|s| jiff::Timestamp::from_second(s).ok());
    momento.map_or_else(
        || idioma::teso::FECHA_DESCONOCIDA.get(idioma).to_owned(),
        |m| m.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%d/%m/%Y %H:%M:%S").to_string(),
    )
}

/// El último cambio que no se guardó y el número de su pedido.
pub(super) type Pendiente = Option<(u64, String)>;

pub(super) enum Mensaje {
    Pedido(u64, Pedido, Idioma),
    /// Contesta cuando ya se atendió todo lo anterior.
    Terminar(Sender<Pendiente>),
}

/// El hilo de los perfiles. Atiende un pedido a la vez y en orden.
pub(super) fn arrancar(carpetas: Carpetas) -> std::io::Result<(Sender<Mensaje>, Receiver<Respuesta>)> {
    let (tx, rx) = flume::unbounded();
    let (respuesta_tx, respuesta_rx) = flume::unbounded();
    thread::Builder::new().name("tessel-perfiles".to_owned()).spawn(move || {
        let mut fallo: Pendiente = None;
        while let Ok(mensaje) = rx.recv() {
            match mensaje {
                Mensaje::Pedido(turno, pedido, idioma) => {
                    let (foto, resultado) = carpetas.atender(pedido, idioma);
                    if let Resultado::Fallo(error) = &resultado {
                        fallo = Some((turno, error.clone()));
                    }
                    let _ = respuesta_tx.send(Respuesta { turno, foto, resultado });
                }
                Mensaje::Terminar(listo) => {
                    let _ = listo.send(fallo.clone());
                }
            }
        }
    })?;
    Ok((tx, respuesta_rx))
}
