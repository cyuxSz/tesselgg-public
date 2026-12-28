//! Solo partidas que se vieron arrancar desde aquí. Si se pierde el fin, queda la fecha.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tessel_core::safe_store::{lock_file, write_atomic_with};

use crate::segundo_plano::Estado;

const FORMATO: u64 = 1;
const ARCHIVO: &str = "historial.json";

pub(crate) fn ahora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Registro {
    pub ultima: u64,
    segundos: u64,
}

impl Registro {
    pub fn horas(&self) -> Option<f32> {
        (self.segundos > 0).then_some(self.segundos as f32 / 3600.)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct EnCurso {
    juego: String,
    inicio: u64,
    // El número de turno vuelve a empezar al abrir otra ventana.
    clave: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Datos {
    formato: u64,
    juegos: HashMap<String, Registro>,
    partida: Option<EnCurso>,
}

impl Default for Datos {
    fn default() -> Self {
        Self { formato: FORMATO, juegos: HashMap::new(), partida: None }
    }
}

impl Datos {
    fn empezar(&mut self, juego: &str, inicio: u64, clave: u64) {
        self.juegos.entry(juego.to_owned()).or_default().ultima = inicio;
        self.partida = Some(EnCurso { juego: juego.to_owned(), inicio, clave });
    }

    fn terminar(&mut self, clave: u64, fin: u64) -> bool {
        let Some(partida) = self.partida.take_if(|p| p.clave == clave) else { return false };
        let registro = self.juegos.entry(partida.juego).or_default();
        registro.ultima = fin.max(partida.inicio);
        registro.segundos = registro.segundos.saturating_add(fin.saturating_sub(partida.inicio));
        true
    }
}

/// La versión se mira antes de interpretar los juegos: el formato siguiente puede cambiarlos.
fn leer(ruta: &Path) -> anyhow::Result<Datos> {
    #[derive(Deserialize)]
    struct Cabecera {
        formato: u64,
    }

    let bytes = match fs::read(ruta) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Datos::default()),
        Err(error) => return Err(error.into()),
    };
    if let Ok(cabecera) = serde_json::from_slice::<Cabecera>(&bytes) {
        anyhow::ensure!(cabecera.formato <= FORMATO, "newer play history");
        if cabecera.formato == FORMATO && let Ok(datos) = serde_json::from_slice(&bytes) {
            return Ok(datos);
        }
    }
    let sufijo = rand::random::<u64>();
    fs::rename(ruta, ruta.with_file_name(format!("historial.danado-{sufijo:016x}.json")))?;
    Ok(Datos::default())
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Historial {
    ruta: Option<PathBuf>,
    datos: Rc<Datos>,
    turno: Option<(u64, u64)>,
    demo: bool,
}

impl Historial {
    pub fn abrir(carpeta: Option<&Path>, demo: bool) -> Self {
        let mut historial = Self { demo, ..Self::default() };
        if !demo {
            historial.ruta = carpeta.map(|dir| dir.join(ARCHIVO));
            historial.actualizar(|_| false);
        }
        historial
    }

    pub fn registro(&self, juego: &str) -> Option<&Registro> {
        self.datos.juegos.get(juego)
    }

    pub fn clave(&self) -> Option<u64> {
        self.turno.map(|(_, clave)| clave)
    }

    pub fn terminar_relevo(&mut self, clave: u64, fin: u64) -> bool {
        self.actualizar(|datos| datos.terminar(clave, fin))
    }

    /// El vigilante guarda el fin aunque la ventana tarde o no se pueda abrir.
    pub fn desde_vigilante(carpeta: &Path, clave: u64, fin: u64) {
        let mut h = Self { ruta: Some(carpeta.join(ARCHIVO)), ..Self::default() };
        h.terminar_relevo(clave, fin);
    }

    /// Jugando puede repetirse al cerrar una copia o al recuperar la pista del juego.
    pub fn aviso(&mut self, turno: u64, juego: &str, estado: Estado, fecha: u64) -> bool {
        if self.demo {
            return false;
        }
        match estado {
            Estado::Jugando if self.turno.is_none_or(|(actual, _)| actual != turno) => {
                let clave = rand::random();
                self.turno = Some((turno, clave));
                self.actualizar(|datos| {
                    datos.empezar(juego, fecha, clave);
                    true
                })
            }
            Estado::Terminado => {
                let Some((_, clave)) = self.turno.take_if(|(actual, _)| *actual == turno) else { return false };
                self.terminar_relevo(clave, fecha)
            }
            _ => false,
        }
    }

    /// El vigilante y la ventana pueden ver el mismo fin. Solo lo suma quien aún encuentra la partida.
    fn actualizar(&mut self, cambio: impl FnOnce(&mut Datos) -> bool) -> bool {
        let turno = self.ruta.as_ref().map(|ruta| -> anyhow::Result<_> {
            let turno = lock_file(&ruta.with_extension("lock"), Duration::from_secs(2))?;
            Ok((turno, leer(ruta)?))
        });
        let _turno = match turno {
            Some(Ok((turno, datos))) => {
                self.datos = Rc::new(datos);
                Some(turno)
            }
            Some(Err(_)) => {
                crate::fallos::anotar("could not read play history, keeping changes in memory");
                self.ruta = None;
                None
            }
            None => None,
        };
        let cambio = cambio(Rc::make_mut(&mut self.datos));
        if cambio && let Some(ruta) = &self.ruta
            && write_atomic_with(ruta, |out| Ok(serde_json::to_writer(out, &*self.datos)?)).is_err()
        {
            crate::fallos::anotar("could not save play history, keeping changes in memory");
            self.ruta = None;
        }
        cambio
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use Estado::{Jugando, Terminado};

    #[test]
    fn suma_dos_partidas_y_al_reabrir_no_duplica_copias_ni_avisos() {
        let carpeta = tempfile::tempdir().unwrap();
        let abrir = || Historial::abrir(Some(carpeta.path()), false);
        let mut h = abrir();
        h.aviso(1, "uno", Jugando, 100);
        h.aviso(1, "uno", Estado::Desconocido, 105);
        h.aviso(1, "uno", Jugando, 110);
        h.aviso(1, "uno", Terminado, 160);
        h.aviso(1, "uno", Terminado, 180);
        let mut h = abrir();
        h.aviso(1, "uno", Jugando, 300);
        h.aviso(1, "uno", Terminado, 390);
        let h = abrir();
        let dato = h.registro("uno").unwrap();
        assert_eq!((dato.ultima, dato.segundos), (390, 150));
    }

    #[test]
    fn el_relevo_conserva_el_inicio_y_solo_un_proceso_suma_el_fin() {
        let carpeta = tempfile::tempdir().unwrap();
        let abrir = || Historial::abrir(Some(carpeta.path()), false);
        let mut h = abrir();
        h.aviso(1, "uno", Jugando, 100);
        let clave = h.clave().unwrap();
        let mut ventana = abrir();
        Historial::desde_vigilante(carpeta.path(), clave, 200);
        assert!(!ventana.terminar_relevo(clave, 300));
        assert_eq!(ventana.registro("uno").unwrap().segundos, 100);

        // Esta vez se pide la ventana a media partida.
        ventana.aviso(1, "uno", Jugando, 400);
        let otra = ventana.clave().unwrap();
        Historial::desde_vigilante(carpeta.path(), clave, 410);
        assert!(abrir().terminar_relevo(otra, 460));
        let h = abrir();
        let dato = h.registro("uno").unwrap();
        assert_eq!((dato.ultima, dato.segundos), (460, 160));
    }

    #[test]
    fn sin_fin_o_con_reloj_atrasado_solo_queda_la_fecha() {
        let carpeta = tempfile::tempdir().unwrap();
        let abrir = || Historial::abrir(Some(carpeta.path()), false);
        abrir().aviso(1, "uno", Jugando, 100);
        let mut h = abrir();
        assert!(!h.aviso(1, "uno", Terminado, 5000));
        assert_eq!(h.registro("uno").unwrap().ultima, 100);
        h.aviso(2, "dos", Jugando, 200);
        h.aviso(2, "dos", Terminado, 100);
        for juego in ["uno", "dos"] {
            assert_eq!(abrir().registro(juego).unwrap().horas(), None);
        }
    }

    #[test]
    fn aparta_el_danado_y_puede_seguir() {
        let carpeta = tempfile::tempdir().unwrap();
        let ruta = carpeta.path().join(ARCHIVO);
        fs::write(&ruta, b"{").unwrap();
        let mut h = Historial::abrir(Some(carpeta.path()), false);
        h.aviso(1, "uno", Jugando, 100);
        assert!(fs::read_dir(carpeta.path()).unwrap().flatten().any(|e| {
            e.file_name().to_string_lossy().starts_with("historial.danado-") && fs::read(e.path()).unwrap() == b"{"
        }));
        assert!(Historial::abrir(Some(carpeta.path()), false).registro("uno").is_some());
    }

    #[test]
    fn no_pisa_un_formato_nuevo_ni_si_aparece_despues_de_abrir() {
        let carpeta = tempfile::tempdir().unwrap();
        let ruta = carpeta.path().join(ARCHIVO);
        let nuevo = br#"{"formato":99,"juegos":"otro formato"}"#;
        let mut h = Historial::abrir(Some(carpeta.path()), false);
        fs::write(&ruta, nuevo).unwrap();
        h.aviso(1, "uno", Jugando, 100);
        Historial::abrir(Some(carpeta.path()), false).aviso(2, "dos", Jugando, 200);
        assert_eq!(fs::read(ruta).unwrap(), nuevo);
    }

    #[test]
    fn la_demo_no_toca_la_carpeta() {
        let carpeta = tempfile::tempdir().unwrap();
        let mut h = Historial::abrir(Some(carpeta.path()), true);
        h.aviso(1, "uno", Jugando, 100);
        h.aviso(1, "uno", Terminado, 200);
        assert!(h.registro("uno").is_none());
        assert_eq!(fs::read_dir(carpeta.path()).unwrap().count(), 0);
    }
}
