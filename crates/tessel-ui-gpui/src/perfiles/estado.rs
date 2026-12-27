//! Los perfiles tal como se ven: quién está en cada asiento, qué diálogo hay y qué se espera.

use std::{path::PathBuf, time::Duration};

use flume::{Receiver, Sender};
use tessel_core::profiles::{ImportChoice, PlayerProfile, ProfileConflict, ProfileIndex, ProfileStore};

use super::disco::{Cambio, Carpetas, Foto, Mensaje, Pedido, Respaldo, Respuesta, Resultado, arrancar};
use crate::{
    idioma::{self, Idioma, Par},
    teso::{LISTOS, Teso},
};

pub const ASIENTOS: usize = 8;
const ESPERA_AL_CERRAR: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carga {
    /// Esta sesión no guarda nada, así que no hay perfiles.
    SinCarpeta,
    Cargando,
    Lista,
    Fallo(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Dialogo {
    /// Partidas y respaldos del perfil; `None` mientras se cuentan.
    Quitar { id: String, cuenta: Option<Result<(usize, usize), String>> },
    /// Pide cerrar el juego antes de elegir el archivo.
    Importar,
    Conflicto { paquete: PathBuf, conflicto: Box<ProfileConflict>, locales: Result<usize, String> },
    Respaldos { id: String, lista: Option<Vec<Respaldo>> },
    Restaurar { id: String, respaldo: Respaldo },
    Limpiar(Vec<PathBuf>),
}

/// Un «es mi perfil» que falta guardar, con lo que había antes por si no se puede.
struct Eleccion {
    turno: u64,
    id: String,
    activo: Option<String>,
    primero: Option<String>,
    /// El asiento que dejó para pasar al primero.
    dejo: Option<usize>,
}

pub struct PerfilesStore {
    pub carga: Carga,
    pub indice: ProfileIndex,
    /// Perfil de cada asiento. El primero empieza con el del usuario.
    asientos: [Option<String>; ASIENTOS],
    pub recuperadas: Vec<PathBuf>,
    pub copias: Vec<PathBuf>,
    pub dialogo: Option<Dialogo>,
    /// Lo último que pasó y si fue un error.
    pub mensaje: Option<(String, bool)>,
    /// Un trabajo largo en marcha y cómo se llama.
    ocupado: Option<(u64, Par)>,
    /// Dónde están los perfiles, para enseñarlo.
    pub carpeta: Option<PathBuf>,
    idioma: Idioma,
    muestra: bool,
    tx: Option<Sender<Mensaje>>,
    /// Último pedido enviado y última respuesta recibida.
    turno: u64,
    recibido: u64,
    /// Los cambios que no se guardaron, con el número de su pedido.
    fallos: Vec<(u64, String)>,
    /// Falló un cambio y no se pudo volver a leer: lo que se ve puede no estar en disco.
    sin_confirmar: bool,
    elecciones: Vec<Eleccion>,
}

impl PerfilesStore {
    pub fn sin_carpeta() -> Self {
        Self {
            carga: Carga::SinCarpeta,
            indice: ProfileIndex::default(),
            asientos: Default::default(),
            recuperadas: Vec::new(),
            copias: Vec::new(),
            dialogo: None,
            mensaje: None,
            ocupado: None,
            carpeta: None,
            idioma: Idioma::default(),
            muestra: false,
            tx: None,
            turno: 0,
            recibido: 0,
            fallos: Vec::new(),
            sin_confirmar: false,
            elecciones: Vec::new(),
        }
    }

    pub fn set_idioma(&mut self, idioma: Idioma) {
        self.idioma = idioma;
    }

    /// Empieza a abrirlos en otro hilo. Cada respuesta se entrega con `recibir`.
    pub fn abrir(carpetas: Carpetas, idioma: Idioma) -> (Self, Option<Receiver<Respuesta>>) {
        let carpeta = Some(carpetas.perfiles.clone());
        let nuevo = Self { carpeta, idioma, ..Self::sin_carpeta() };
        match arrancar(carpetas) {
            Ok((tx, rx)) => {
                let mut nuevo = Self { tx: Some(tx), ..nuevo };
                nuevo.reintentar();
                (nuevo, Some(rx))
            }
            Err(error) => (Self { carga: Carga::Fallo(error.to_string()), ..nuevo }, None),
        }
    }

    /// Perfiles de muestra; solo con `--demo`.
    pub fn de_muestra(teso: &Teso, idioma: Idioma) -> Self {
        let perfil = |nombre: &str, semilla: u64, teso: &Teso, mando: &str| {
            let mut perfil = PlayerProfile::new(nombre, semilla);
            perfil.id = format!("muestra-{semilla}");
            perfil.set_teso(&teso.codigo(), |_| true);
            perfil.preferred_controller = mando.to_owned();
            perfil
        };
        let mut ana = perfil("Ana", 0, teso, "Teclado y ratón");
        let cambios = [("A".to_owned(), "Saltar".to_owned()), ("X".to_owned(), "Recargar".to_owned())];
        let _ = ana.set_remaps("pad", &cambios.into());
        let profiles = vec![
            ana,
            perfil("Beto", 1, &LISTOS[1].1, "Xbox"),
            perfil("Carla", 2, &LISTOS[4].1, "PlayStation"),
        ];
        let mut asientos: [Option<String>; ASIENTOS] = Default::default();
        asientos[0] = Some(profiles[0].id.clone());
        asientos[1] = Some(profiles[1].id.clone());
        Self {
            carga: Carga::Lista,
            indice: ProfileIndex { active: asientos[0].clone(), store: ProfileStore { profiles } },
            asientos,
            recuperadas: vec![PathBuf::from("muestra/partida-recuperada/saves")],
            copias: vec![PathBuf::from("muestra/copia-1"), PathBuf::from("muestra/copia-2")],
            idioma,
            muestra: true,
            ..Self::sin_carpeta()
        }
    }

    /// Un diálogo con datos de muestra, para las capturas.
    pub fn abrir_muestra(&mut self, cual: &str) {
        let [ana, beto, ..] = self.perfiles() else {
            return;
        };
        if !self.muestra {
            return;
        }
        let respaldo = |fecha: &str| Respaldo { archivo: String::new(), fecha: fecha.to_owned() };
        let id = beto.id.clone();
        self.dialogo = match cual {
            "quitar" => Some(Dialogo::Quitar { id, cuenta: Some(Ok((3, 2))) }),
            "importar" => Some(Dialogo::Importar),
            "conflicto" => {
                let mut otra = ana.clone();
                otra.nickname = idioma::teso::perfil_muestra_portatil(self.idioma, "Ana");
                otra.set_teso(&LISTOS[3].1.codigo(), |_| true);
                Some(Dialogo::Conflicto {
                    paquete: PathBuf::from("ana.tesselprofile"),
                    conflicto: Box::new(ProfileConflict {
                        id: ana.id.clone(),
                        local_nickname: Some(ana.nickname.clone()),
                        local_profile: Some(ana.clone()),
                        bundle_nickname: otra.nickname.clone(),
                        bundle_sha256: [0; 32],
                        bundle_profile: otra,
                        bundle_saves: 5,
                    }),
                    locales: Ok(3),
                })
            }
            "respaldos" => Some(Dialogo::Respaldos {
                id,
                lista: Some(vec![respaldo("14/03/2026 21:40:12"), respaldo("02/03/2026 18:05:51")]),
            }),
            "restaurar" => Some(Dialogo::Restaurar { id, respaldo: respaldo("14/03/2026 21:40:12") }),
            "limpiar" => Some(Dialogo::Limpiar(self.copias.clone())),
            _ => None,
        };
    }

    // ---- Consultas ----

    pub fn lista(&self) -> bool {
        self.carga == Carga::Lista
    }

    pub fn perfiles(&self) -> &[PlayerProfile] {
        &self.indice.store.profiles
    }

    pub fn perfil(&self, id: &str) -> Option<&PlayerProfile> {
        self.perfiles().iter().find(|p| p.id == id)
    }

    pub fn es_muestra(&self) -> bool {
        self.muestra
    }

    /// El perfil del usuario.
    pub fn activo(&self) -> Option<&PlayerProfile> {
        self.indice.active_profile().filter(|_| self.lista())
    }

    pub fn en_asiento(&self, asiento: usize) -> Option<&PlayerProfile> {
        self.perfil(self.asientos.get(asiento)?.as_deref()?)
    }

    pub fn asiento_de(&self, id: &str) -> Option<usize> {
        self.asientos.iter().position(|suyo| suyo.as_deref() == Some(id))
    }

    pub fn asientos(&self) -> &[Option<String>] {
        &self.asientos
    }

    /// Los perfiles que tenían los demás asientos la última vez. Al terminar de leerlos se quitan los
    /// que ya no existan. El primero es siempre el del usuario.
    pub fn recordar_asientos(&mut self, antes: Vec<Option<String>>) {
        for (asiento, antes) in self.asientos.iter_mut().zip(antes).skip(1) {
            *asiento = antes;
        }
        if self.lista() {
            self.revisar_asientos();
        }
    }

    pub fn ocupado(&self, idioma: Idioma) -> Option<&'static str> {
        self.ocupado.map(|(_, que)| que.get(idioma))
    }

    /// Por qué no se puede guardar en un perfil ahora mismo, o `None` si se puede.
    pub fn impedimento(&self, idioma: Idioma) -> Option<&'static str> {
        match self.carga {
            Carga::Lista | Carga::SinCarpeta => None,
            Carga::Cargando => Some(idioma::teso::PERFILES_AUN_ABRIENDO.get(idioma)),
            Carga::Fallo(_) => Some(idioma::teso::PERFILES_NO_ABRIERON_PESTANA.get(idioma)),
        }
    }

    /// Falso si lo que se ve puede no ser lo guardado.
    pub fn confirmado(&self) -> bool {
        !self.sin_confirmar
    }

    /// El último pedido, si aún no tiene respuesta.
    pub fn pendiente(&self) -> Option<u64> {
        (self.recibido < self.turno).then_some(self.turno)
    }

    /// Cómo terminó un cambio, o `None` si todavía se está guardando.
    pub fn como_quedo(&self, turno: u64) -> Option<Result<(), String>> {
        let fallo = self.fallos.iter().find(|(suyo, _)| *suyo == turno);
        (self.recibido >= turno).then(|| fallo.map_or(Ok(()), |(_, error)| Err(error.clone())))
    }

    // ---- Cambios ----

    fn pedir(&mut self, pedido: Pedido) -> bool {
        if self.muestra {
            self.mensaje = Some((idioma::teso::MUESTRA_SIN_GUARDAR.get(self.idioma).to_owned(), false));
            return false;
        }
        let Some(tx) = &self.tx else {
            return false;
        };
        let enviado = tx.send(Mensaje::Pedido(self.turno + 1, pedido, self.idioma)).is_ok();
        if enviado {
            self.turno += 1;
        } else {
            self.mensaje = Some((
                idioma::teso::GUARDADO_PERFILES_DETENIDO.get(self.idioma).to_owned(),
                true,
            ));
        }
        enviado
    }

    /// Un trabajo largo: mientras dura no se empieza otro.
    fn trabajar(&mut self, que: Par, pedido: Pedido) {
        if self.ocupado.is_none() && self.pedir(pedido) {
            self.ocupado = Some((self.turno, que));
        }
    }

    pub fn reintentar(&mut self) {
        if self.pedir(Pedido::Abrir) {
            self.carga = Carga::Cargando;
        }
    }

    /// Se ve al momento y se guarda en el otro hilo. Si no se pudo, vuelve lo que haya en disco.
    pub fn cambiar(&mut self, cambio: Cambio) -> bool {
        if !self.lista() {
            return false;
        }
        let mut indice = self.indice.clone();
        if let Err(error) = cambio.aplicar(&mut indice, self.idioma) {
            self.mensaje = Some((idioma::errores::formatear_anyhow(self.idioma, &error), true));
            return false;
        }
        if !self.muestra && !self.pedir(Pedido::Cambiar(cambio)) {
            return false;
        }
        self.indice = indice;
        self.mensaje = None;
        self.revisar_asientos();
        true
    }

    /// El perfil pasa a ser el del usuario, en el primer asiento. Si estaba en otro, lo deja.
    pub fn elegir(&mut self, id: &str) {
        let antes = self.asiento_de(id).filter(|&asiento| asiento != 0);
        let (activo, primero) = (self.indice.active.clone(), self.asientos[0].clone());
        if self.cambiar(Cambio::Elegir(id.to_owned())) {
            if let Some(turno) = self.pendiente() {
                self.elecciones.push(Eleccion {
                    turno,
                    id: id.to_owned(),
                    activo,
                    primero,
                    dejo: antes,
                });
            }
            if let Some(antes) = antes {
                self.asientos[antes] = None;
                self.mensaje = Some((idioma::teso::paso_de_p_a_p1(self.idioma, antes + 1), false));
            }
            self.asientos[0] = Some(id.to_owned());
        }
    }

    /// Atiende la respuesta de una elección. Si no se guardó, cada uno vuelve a su asiento, salvo lo
    /// que se haya movido después. `leido`: el índice ya es el del disco.
    fn cerrar_eleccion(&mut self, turno: u64, guardada: bool, leido: bool) {
        let Some(i) = self
            .elecciones
            .iter()
            .position(|eleccion| eleccion.turno == turno)
        else {
            return;
        };
        let Eleccion {
            id,
            activo,
            primero,
            dejo,
            ..
        } = self.elecciones.remove(i);
        if guardada {
            return;
        }
        if let Some(siguiente) = self.elecciones.get_mut(i) {
            // Otra elección salió de esta: si también falla, se vuelve a lo de antes de las dos.
            if siguiente.activo.as_ref() == Some(&id) {
                siguiente.activo = activo;
            }
            if siguiente.primero.as_ref() == Some(&id) {
                siguiente.primero = primero;
            }
        } else {
            if !leido {
                self.indice.active = activo;
            }
            if self.asientos[0].as_ref() == Some(&id) {
                // Si mientras tanto se sentó en otro lugar, ahí se queda.
                self.asientos[0] = primero.filter(|suyo| self.asiento_de(suyo).is_none_or(|otro| otro == 0));
            }
        }
        if let Some(asiento) = dejo.filter(|&asiento| self.asientos[asiento].is_none())
            && self.asiento_de(&id).is_none()
        {
            self.asientos[asiento] = Some(id);
        }
    }

    /// Pone un perfil en un asiento, o lo deja sin perfil. Uno que está en otro no se mueve.
    pub fn sentar(&mut self, asiento: usize, id: Option<&str>) -> bool {
        let Some(id) = id else {
            return self.asientos.get_mut(asiento).map(|suyo| *suyo = None).is_some();
        };
        if !self.lista()
            || asiento >= ASIENTOS
            || self.perfil(id).is_none()
            || self.asiento_de(id).is_some_and(|otro| otro != asiento)
        {
            return false;
        }
        if asiento == 0 {
            self.elegir(id);
        } else {
            self.asientos[asiento] = Some(id.to_owned());
        }
        self.asiento_de(id) == Some(asiento)
    }

    /// Crea uno con un nombre libre y devuelve su identificador.
    pub fn crear(&mut self) -> Option<String> {
        let libre = (self.perfiles().len() + 1..)
            .map(|n| idioma::teso::jugador_n(self.idioma, n))
            .find(|nombre| self.perfiles().iter().all(|p| p.nickname != *nombre))?;
        let perfil = PlayerProfile::new(libre, self.perfiles().len() as u64);
        let id = perfil.id.clone();
        self.cambiar(Cambio::Crear(Box::new(perfil))).then_some(id)
    }

    pub fn preguntar_quitar(&mut self, id: &str) {
        if self.pedir(Pedido::Contar(id.to_owned())) {
            self.mensaje = None;
            self.dialogo = Some(Dialogo::Quitar { id: id.to_owned(), cuenta: None });
        }
    }

    pub fn ver_respaldos(&mut self, id: &str) {
        if self.pedir(Pedido::Respaldos(id.to_owned())) {
            self.mensaje = None;
            self.dialogo = Some(Dialogo::Respaldos { id: id.to_owned(), lista: None });
        }
    }

    pub fn exportar(&mut self, id: String, destino: PathBuf) {
        self.trabajar(idioma::teso::EXPORTANDO, Pedido::Exportar { id, destino });
    }

    pub fn importar(&mut self, paquete: PathBuf) {
        self.dialogo = None;
        self.mensaje = None;
        self.trabajar(idioma::teso::IMPORTANDO, Pedido::Importar { paquete, eleccion: None });
    }

    /// Acepta el diálogo abierto. En un conflicto hace falta decir qué hacer.
    pub fn confirmar(&mut self, eleccion: Option<ImportChoice>) {
        // Mientras hay otro trabajo, la pregunta sigue a la vista.
        if self.ocupado.is_some() {
            return;
        }
        self.mensaje = None;
        match (self.dialogo.take(), eleccion) {
            // Sin haber contado sus partidas no se quita.
            (Some(Dialogo::Quitar { id, cuenta: Some(_) }), _) => {
                self.cambiar(Cambio::Quitar(id));
            }
            (Some(Dialogo::Conflicto { paquete, conflicto, .. }), Some(eleccion)) => {
                let eleccion = Some((eleccion, conflicto));
                self.trabajar(idioma::teso::IMPORTANDO, Pedido::Importar { paquete, eleccion });
            }
            (Some(Dialogo::Restaurar { id, respaldo }), _) => {
                self.trabajar(
                    idioma::teso::RESTAURANDO,
                    Pedido::Restaurar { id, archivo: respaldo.archivo },
                );
            }
            (Some(Dialogo::Limpiar(copias)), _) => {
                self.trabajar(idioma::teso::LIMPIANDO, Pedido::Limpiar(copias));
            }
            (otro, _) => self.dialogo = otro,
        }
    }

    /// Cierra el diálogo sin hacer nada. Falso si no había.
    pub fn cancelar(&mut self) -> bool {
        match self.dialogo.take() {
            None => return false,
            // De la confirmación se vuelve a la lista.
            Some(Dialogo::Restaurar { id, .. }) => self.ver_respaldos(&id),
            Some(Dialogo::Conflicto { .. }) => {
                self.mensaje = Some((
                    idioma::teso::IMPORTACION_CANCELADA.get(self.idioma).to_owned(),
                    false,
                ));
            }
            Some(_) => {}
        }
        true
    }

    pub fn ya_la_revise(&mut self, partida: PathBuf) {
        self.trabajar(idioma::teso::GUARDANDO, Pedido::Revisada(partida));
    }

    // ---- Respuestas ----

    /// Aplica una respuesta y devuelve lo que hay que avisar fuera de la pantalla de perfiles.
    pub fn recibir(&mut self, respuesta: Respuesta) -> Option<String> {
        let Respuesta { turno, foto, resultado } = respuesta;
        self.recibido = turno;
        self.ocupado.take_if(|(suyo, _)| *suyo == turno);
        // Si después se pidió otro cambio, esta foto todavía no lo tiene.
        let hay_foto = foto.is_some();
        let leido = hay_foto && turno == self.turno;
        if let Some(Foto { indice, recuperadas, copias }) = foto {
            self.recuperadas = recuperadas;
            self.copias = copias;
            if leido {
                self.indice = indice;
                self.sin_confirmar = false;
            }
        }
        let fallo = matches!(resultado, Resultado::Fallo(_));
        self.sin_confirmar |= fallo && !leido;
        self.cerrar_eleccion(turno, !fallo, leido);
        let mut aviso = None;
        match resultado {
            Resultado::Abierto(mut avisos) => {
                self.carga = Carga::Lista;
                self.mensaje = None;
                self.asientos[0] = self.indice.active_profile().map(|p| p.id.clone());
                if !self.recuperadas.is_empty() {
                    avisos.push(
                        idioma::teso::AVISO_PARTIDA_RECUPERADA.get(self.idioma).to_owned(),
                    );
                }
                aviso = (!avisos.is_empty()).then(|| avisos.join("\n"));
            }
            Resultado::NoAbre { error, mut avisos } => {
                avisos.push(idioma::teso::perfiles_no_se_pudieron_abrir_aviso(
                    self.idioma,
                    &error,
                ));
                aviso = Some(avisos.join("\n"));
                self.carga = Carga::Fallo(error);
            }
            Resultado::Hecho(texto) => {
                if let Some(texto) = texto {
                    self.mensaje = Some((texto, false));
                }
            }
            Resultado::Fallo(error) => {
                // Puede llegar con la pantalla de perfiles cerrada, como al cambiar un mapeo.
                aviso = Some(idioma::teso::perfiles_prefijo_error(self.idioma, &error));
                self.fallos.push((turno, error.clone()));
                self.mensaje = Some((error, true));
                if let Some(Dialogo::Respaldos { lista: None, .. }) = self.dialogo {
                    self.dialogo = None;
                }
            }
            Resultado::Cuenta { id, cuenta: nueva } => {
                if let Some(Dialogo::Quitar { id: suyo, cuenta }) = &mut self.dialogo
                    && *suyo == id
                {
                    *cuenta = Some(nueva);
                }
            }
            Resultado::Respaldos { id, lista: nueva } => {
                if let Some(Dialogo::Respaldos { id: suyo, lista }) = &mut self.dialogo
                    && *suyo == id
                {
                    *lista = Some(nueva);
                }
            }
            Resultado::Importado(perfil) => {
                self.mensaje = Some((
                    idioma::teso::perfil_se_importo(self.idioma, &perfil.nickname),
                    false,
                ));
                // Ya está en disco, aunque no se haya podido volver a leer la lista. Con lista, lo que
                // falta es un cambio posterior de ese mismo perfil: no se tapa con lo importado.
                if !leido && !(hay_foto && self.perfil(&perfil.id).is_some()) {
                    self.indice.store.upsert(*perfil);
                }
            }
            Resultado::Conflicto { paquete, conflicto, locales } => {
                self.dialogo = Some(Dialogo::Conflicto { paquete, conflicto, locales });
            }
        }
        self.revisar_asientos();
        aviso
    }

    /// Un perfil que ya no está deja su asiento. En el primero queda el del usuario.
    fn revisar_asientos(&mut self) {
        let falta = |este: &Self, asiento: usize| {
            este.asientos[asiento].as_deref().is_some_and(|id| este.perfil(id).is_none())
        };
        for asiento in 1..ASIENTOS {
            if falta(self, asiento) {
                self.asientos[asiento] = None;
            }
        }
        if falta(self, 0) {
            let activo = self.indice.active_profile().map(|p| p.id.clone());
            if let Some(otro) = activo.as_deref().and_then(|id| self.asiento_de(id)) {
                self.asientos[otro] = None;
            }
            self.asientos[0] = activo;
        }
    }

    /// Al cerrar: espera a que se guarde lo pendiente y dice si algo que no se vio falló.
    pub fn terminar(&self) -> Result<(), String> {
        let Some(tx) = self.tx.as_ref().filter(|_| self.recibido < self.turno) else {
            return Ok(());
        };
        let (listo, hecho) = flume::bounded(1);
        let _ = tx.send(Mensaje::Terminar(listo));
        match hecho.recv_timeout(ESPERA_AL_CERRAR) {
            Ok(Some((turno, error))) if turno > self.recibido => {
                Err(idioma::teso::cambio_perfil_no_guardado(self.idioma, &error))
            }
            Ok(_) => Ok(()),
            Err(_) => Err(idioma::teso::PERFILES_AUN_GUARDANDO.get(self.idioma).to_owned()),
        }
    }
}
