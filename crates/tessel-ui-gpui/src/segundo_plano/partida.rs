//! Cuándo empezó y cuándo terminó un juego, a partir de lo que se ve cada vez que se mira.
//! Es lógica pura: el reloj y los procesos llegan de fuera.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tessel_win32_ffi::process_list::{FileTime, ProcessInfo};

/// Un programa que se cierra antes solo abría otro, o falló al empezar.
pub const CONFIRMAR: Duration = Duration::from_secs(3);
/// Un lanzador puede cerrarse un momento antes de que aparezca lo que abrió.
pub const GRACIA: Duration = Duration::from_secs(5);
/// Da tiempo a que la tienda arranque y prepare el juego.
pub const PLAZO: Duration = Duration::from_secs(120);

/// Lo que se ve al mirar una vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vista {
    Corre,
    NoCorre,
    NoSeSabe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    Esperando,
    /// Se vio algo del juego y ya no queda nada, sin que llegara a contar como abierto. Se sigue mirando:
    /// un lanzador puede cerrarse y su juego tardar.
    SeCerro,
    Jugando,
    /// Estaba abierto y ya no hay forma de saber si sigue.
    Desconocido,
    Terminado,
    /// No empezó en un plazo razonable.
    NoEmpezo,
}

impl Estado {
    /// Ya no hace falta seguir mirando.
    pub fn es_final(self) -> bool {
        matches!(self, Self::Terminado | Self::NoEmpezo)
    }
}

#[derive(Debug)]
pub struct Partida {
    inicio: Instant,
    estado: Estado,
    /// Desde cuándo se ve lo que haría cambiar de estado.
    desde: Option<Instant>,
    /// Ya se vio algo del juego, aunque se cerrara enseguida.
    visto: bool,
    /// Desde cuándo no queda nada de lo que se vio antes de que contara como abierto.
    vacio: Option<Instant>,
}

impl Partida {
    pub fn new(ahora: Instant) -> Self {
        Self { inicio: ahora, estado: Estado::Esperando, desde: None, visto: false, vacio: None }
    }

    /// La de un juego que ya se sabe que está abierto.
    pub fn en_marcha(ahora: Instant) -> Self {
        Self { inicio: ahora, estado: Estado::Jugando, desde: None, visto: true, vacio: None }
    }

    pub fn estado(&self) -> Estado {
        self.estado
    }

    /// Apunta lo visto y devuelve el estado solo si cambió.
    pub fn ver(&mut self, vista: Vista, ahora: Instant) -> Option<Estado> {
        let esperando = matches!(self.estado, Estado::Esperando | Estado::SeCerro);
        if esperando && vista != Vista::NoCorre {
            // Lo que se cuenta sin nada abierto vuelve a empezar.
            self.vacio = None;
        }
        self.visto |= vista == Vista::Corre;
        let mut dura = |plazo| {
            let desde = *self.desde.get_or_insert(ahora);
            ahora.saturating_duration_since(desde) >= plazo
        };
        let nuevo = match (self.estado, vista) {
            (Estado::Esperando | Estado::SeCerro, Vista::Corre) if dura(CONFIRMAR) => Estado::Jugando,
            (Estado::Esperando | Estado::SeCerro, Vista::Corre) => return None,
            (Estado::Esperando | Estado::SeCerro, _) => {
                self.desde = None;
                if ahora.saturating_duration_since(self.inicio) >= PLAZO {
                    Estado::NoEmpezo
                } else if self.visto && vista == Vista::NoCorre {
                    let vacio = *self.vacio.get_or_insert(ahora);
                    if ahora.saturating_duration_since(vacio) < GRACIA {
                        return None;
                    }
                    Estado::SeCerro
                } else {
                    return None;
                }
            }
            (Estado::Jugando | Estado::Desconocido, Vista::NoCorre) if dura(GRACIA) => Estado::Terminado,
            (Estado::Jugando | Estado::Desconocido, Vista::NoCorre) => return None,
            (Estado::Jugando | Estado::Desconocido, Vista::Corre) => Estado::Jugando,
            (Estado::Jugando | Estado::Desconocido, Vista::NoSeSabe) => Estado::Desconocido,
            (Estado::Terminado | Estado::NoEmpezo, _) => return None,
        };
        self.desde = None;
        let cambio = nuevo != self.estado;
        self.estado = nuevo;
        cambio.then_some(nuevo)
    }
}

/// Programas que un juego puede abrir y que siguen abiertos después: no son el juego.
const AJENOS: [&str; 14] = [
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "galaxyclient.exe",
    "galaxyclient helper.exe",
    "battle.net.exe",
    "explorer.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
];

/// Un proceso del juego. Si termina, otro puede heredar su número.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Miembro {
    creado: Option<FileTime>,
    /// Lo más tarde que pudo terminar: cuando se vio que ya no estaba o cuando nació el que heredó su
    /// número.
    fin: Option<FileTime>,
    /// De qué copia es, si se abrió una por jugador. Desde cero.
    #[serde(default)]
    jugador: Option<u8>,
}

/// Los procesos de un juego: el que se abrió, los que abren ellos y los de su carpeta.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Familia {
    carpeta: Option<PathBuf>,
    /// Lo que ya estaba abierto antes de lanzarlo no es de esta partida.
    antes: HashSet<(u32, Option<FileTime>)>,
    miembros: HashMap<u32, Miembro>,
}

impl Familia {
    /// `carpeta` es la de instalación, ya sin enlaces. Una unidad entera no distingue nada.
    pub fn new(carpeta: Option<PathBuf>, antes: Option<&HashMap<u32, ProcessInfo>>) -> Self {
        Self {
            carpeta: carpeta.filter(|carpeta| carpeta.is_absolute() && carpeta.parent().is_some()),
            antes: antes.into_iter().flat_map(HashMap::values).map(|p| (p.pid, p.started)).collect(),
            miembros: HashMap::new(),
        }
    }

    /// Apunta el programa que se acaba de abrir: así cuenta lo que abra aunque se cierre antes de la
    /// primera mirada.
    pub fn registrar(&mut self, pid: u32, creado: Option<FileTime>) {
        self.miembros.insert(pid, Miembro { creado, fin: None, jugador: None });
    }

    /// Ese programa, y lo que abra, es la copia de este jugador.
    pub fn es_de(&mut self, pid: u32, jugador: u8) {
        if let Some(miembro) = self.miembros.get_mut(&pid) {
            miembro.jugador = Some(jugador);
        }
    }

    pub fn jugador(&self, pid: u32) -> Option<u8> {
        self.miembros.get(&pid)?.jugador
    }

    pub fn tiene_carpeta(&self) -> bool {
        self.carpeta.is_some()
    }

    /// Los procesos del juego que seguían abiertos la última vez que se miró.
    pub fn abiertos(&self) -> Vec<u32> {
        self.miembros.iter().filter(|(_, miembro)| miembro.fin.is_none()).map(|(pid, _)| *pid).collect()
    }

    /// Si queda algún proceso del juego. `propios` son los que abrimos, mientras siguen abiertos.
    pub fn mirar(
        &mut self,
        propios: &[u32],
        procesos: Option<&HashMap<u32, ProcessInfo>>,
        ahora: FileTime,
    ) -> Vista {
        let Some(procesos) = procesos else {
            return if !propios.is_empty() { Vista::Corre } else { Vista::NoSeSabe };
        };
        for (pid, miembro) in &mut self.miembros {
            let actual = procesos.get(pid);
            let sigue = actual.is_some_and(|p| p.started == miembro.creado);
            if !sigue && !propios.contains(pid) {
                let tope = actual.and_then(|otro| otro.started).map_or(ahora, |nace| nace.min(ahora));
                miembro.fin = Some(miembro.fin.map_or(tope, |fin| fin.min(tope)));
            }
        }
        // El orden de la lista no dice nada: se repite hasta que no aparece ninguno más.
        loop {
            let nuevos: Vec<_> = procesos
                .values()
                .filter(|p| self.miembros.get(&p.pid).is_none_or(|m| m.fin.is_some()))
                .filter(|p| self.es_del_juego(p, propios))
                .map(|p| (p.pid, Miembro { creado: p.started, fin: None, jugador: None }))
                .collect();
            if nuevos.is_empty() {
                break;
            }
            self.miembros.extend(nuevos);
        }
        // Lo que abre una copia es del mismo jugador. También se repite: el padre pudo salir después.
        loop {
            let suyos: Vec<_> = self
                .miembros
                .iter()
                .filter(|(_, miembro)| miembro.fin.is_none() && miembro.jugador.is_none())
                .filter_map(|(pid, _)| Some((*pid, self.padre(procesos.get(pid)?)?.jugador?)))
                .collect();
            if suyos.is_empty() {
                break;
            }
            for (pid, jugador) in suyos {
                self.es_de(pid, jugador);
            }
        }
        if !propios.is_empty() || self.miembros.values().any(|m| m.fin.is_none()) {
            Vista::Corre
        } else {
            Vista::NoCorre
        }
    }

    fn es_del_juego(&self, proceso: &ProcessInfo, propios: &[u32]) -> bool {
        if propios.contains(&proceso.pid) {
            return true;
        }
        if proceso.pid == std::process::id() || self.antes.contains(&(proceso.pid, proceso.started)) {
            return false;
        }
        if let (Some(carpeta), Some(ruta)) = (&self.carpeta, &proceso.path)
            && esta_dentro(carpeta, ruta)
        {
            return true;
        }
        if AJENOS.iter().any(|ajeno| proceso.name.eq_ignore_ascii_case(ajeno)) {
            return false;
        }
        self.padre(proceso).is_some()
    }

    /// Quien lo abrió, si es del juego. Pudo terminar, y su número ser ahora de otro que no tiene que ver.
    fn padre(&self, proceso: &ProcessInfo) -> Option<&Miembro> {
        self.miembros.get(&proceso.parent).filter(|padre| match (proceso.started, padre.fin) {
            (_, None) => proceso.started >= padre.creado || proceso.started.is_none(),
            (Some(creado), Some(fin)) => padre.creado.is_none_or(|p| creado >= p) && creado <= fin,
            (None, Some(_)) => false,
        })
    }
}

/// Compara sin mirar el disco. Windows no distingue mayúsculas en las rutas.
pub(super) fn esta_dentro(carpeta: &Path, ruta: &Path) -> bool {
    let mut partes = ruta.components();
    let igual = carpeta.components().all(|una| {
        partes.next().is_some_and(|otra| {
            let (una, otra) = (una.as_os_str(), otra.as_os_str());
            una == otra
                || cfg!(windows) && una.to_string_lossy().to_lowercase() == otra.to_string_lossy().to_lowercase()
        })
    });
    igual && partes.next().is_some()
}

/// Lo que Steam publica de un juego: si está abierto Steam, y si dice que el juego corre.
pub fn vista_de_steam(steam_abierto: Option<bool>, dice_que_corre: Option<bool>) -> Vista {
    match (steam_abierto, dice_que_corre) {
        // Cerrado o caído no actualiza lo que dejó escrito.
        (Some(true), Some(true)) => Vista::Corre,
        (Some(true), Some(false)) => Vista::NoCorre,
        _ => Vista::NoSeSabe,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mira una vez por segundo y devuelve los cambios con el segundo en que ocurrieron.
    fn correr(vistas: impl IntoIterator<Item = Vista>) -> Vec<(u64, Estado)> {
        let inicio = Instant::now();
        let mut partida = Partida::new(inicio);
        (0..)
            .zip(vistas)
            .filter_map(|(s, vista)| Some((s, partida.ver(vista, inicio + Duration::from_secs(s))?)))
            .collect()
    }

    fn varias(partes: &[(Vista, usize)]) -> Vec<Vista> {
        partes.iter().flat_map(|(vista, veces)| vec![*vista; *veces]).collect()
    }

    use Vista::{Corre, NoCorre, NoSeSabe};

    #[test]
    fn a_game_starts_once_confirmed_and_ends_after_the_grace() {
        assert_eq!(
            correr(varias(&[(Corre, 60), (NoCorre, 20)])),
            [(3, Estado::Jugando), (65, Estado::Terminado)]
        );
        // La tienda tarda en abrirlo.
        assert_eq!(correr(varias(&[(NoSeSabe, 20), (NoCorre, 30), (Corre, 5)])), [(53, Estado::Jugando)]);
    }

    #[test]
    fn a_game_that_never_starts_is_given_up() {
        for nada in [NoCorre, NoSeSabe] {
            assert_eq!(correr(vec![nada; 300]), [(PLAZO.as_secs(), Estado::NoEmpezo)]);
        }
        // Se cierra al empezar, una y otra vez: tampoco cuenta.
        let falla = varias(&[(Corre, 2), (NoCorre, 3)]).repeat(40);
        assert_eq!(correr(falla), [(PLAZO.as_secs() + 2, Estado::NoEmpezo)]);
    }

    #[test]
    fn a_gap_between_launcher_and_game_is_not_the_end() {
        let vistas = varias(&[(Corre, 30), (NoCorre, 4), (Corre, 30), (NoCorre, 4), (Corre, 5)]);
        assert_eq!(correr(vistas), [(3, Estado::Jugando)]);
        // Uno que solo abre a otro y se cierra enseguida: se avisa, y se espera al de verdad.
        let vistas = varias(&[(Corre, 1), (NoCorre, 15), (Corre, 10)]);
        assert_eq!(correr(vistas), [(6, Estado::SeCerro), (19, Estado::Jugando)]);
    }

    #[test]
    fn a_game_that_closes_as_it_starts_is_told_soon_and_once() {
        // Se dice a los cinco segundos sin nada, y el plazo entero sigue corriendo.
        assert_eq!(
            correr(varias(&[(Corre, 2), (NoCorre, 300)])),
            [(2 + GRACIA.as_secs(), Estado::SeCerro), (PLAZO.as_secs(), Estado::NoEmpezo)]
        );
        // Una duda en medio reinicia la cuenta, y un hueco más corto no dice nada.
        let vistas = varias(&[(Corre, 1), (NoCorre, 4), (NoSeSabe, 1), (NoCorre, 4), (Corre, 5)]);
        assert_eq!(correr(vistas), [(13, Estado::Jugando)]);
        // Se intenta otra vez y vuelve a cerrarse: no se repite.
        let vistas = varias(&[(Corre, 1), (NoCorre, 10), (Corre, 2), (NoCorre, 10)]);
        assert_eq!(correr(vistas), [(6, Estado::SeCerro)]);
    }

    #[test]
    fn a_slow_game_is_never_taken_for_one_that_failed() {
        // La tienda aún no abrió nada: solo se espera.
        for nada in [NoCorre, NoSeSabe] {
            assert_eq!(correr(varias(&[(nada, 110), (Corre, 10)])), [(113, Estado::Jugando)]);
        }
        // Carga despacio, pero su programa está ahí.
        assert_eq!(correr(vec![Corre; 300]), [(3, Estado::Jugando)]);
    }

    #[test]
    fn what_cannot_be_known_is_never_the_end() {
        assert_eq!(
            correr(varias(&[(Corre, 10), (NoSeSabe, 5000)])),
            [(3, Estado::Jugando), (10, Estado::Desconocido)]
        );
        // Si luego se vuelve a saber, sigue el curso normal.
        assert_eq!(
            correr(varias(&[(Corre, 10), (NoSeSabe, 10), (Corre, 10), (NoSeSabe, 10), (NoCorre, 10)])),
            [
                (3, Estado::Jugando),
                (10, Estado::Desconocido),
                (20, Estado::Jugando),
                (30, Estado::Desconocido),
                (45, Estado::Terminado),
            ]
        );
        // Una duda en medio reinicia la cuenta del final.
        let vistas = varias(&[(Corre, 10), (NoCorre, 4), (NoSeSabe, 1), (NoCorre, 4)]);
        assert_eq!(correr(vistas).last(), Some(&(14, Estado::Desconocido)));
    }

    #[test]
    fn steam_is_only_believed_while_it_is_open() {
        assert_eq!(vista_de_steam(Some(true), Some(true)), Corre);
        assert_eq!(vista_de_steam(Some(true), Some(false)), NoCorre);
        assert_eq!(vista_de_steam(Some(true), None), NoSeSabe);
        for abierto in [Some(false), None] {
            for dice in [Some(true), Some(false), None] {
                assert_eq!(vista_de_steam(abierto, dice), NoSeSabe);
            }
        }
    }

    const JUEGO: &str = if cfg!(windows) { r"C:\Juegos\Uno" } else { "/juegos/Uno" };

    fn proceso(pid: u32, parent: u32, creado: u64, ruta: &str) -> ProcessInfo {
        let ruta = PathBuf::from(ruta);
        ProcessInfo {
            pid,
            parent,
            name: ruta.file_name().unwrap().to_string_lossy().into_owned(),
            started: Some(creado),
            path: Some(ruta),
        }
    }

    fn en_carpeta(nombre: &str) -> String {
        Path::new(JUEGO).join(nombre).to_string_lossy().into_owned()
    }

    fn lista(procesos: &[ProcessInfo]) -> HashMap<u32, ProcessInfo> {
        procesos.iter().map(|p| (p.pid, p.clone())).collect()
    }

    fn familia(antes: &[ProcessInfo]) -> Familia {
        Familia::new(Some(JUEGO.into()), Some(&lista(antes)))
    }

    #[test]
    fn a_launcher_that_closes_leaves_its_game_running() {
        let mut f = familia(&[]);
        let lanzador = proceso(10, 1, 100, &en_carpeta("lanzador.exe"));
        // El juego vive en otra carpeta y se abre a través de uno intermedio.
        let medio = proceso(11, 10, 110, "/otra/medio.exe");
        let juego = proceso(12, 11, 120, "/otra/juego.exe");
        assert_eq!(f.mirar(&[10], Some(&lista(&[lanzador, medio, juego.clone()])), 200), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[juego.clone()])), 300), Corre);
        // El número del intermedio pasa a otro programa, que abre lo suyo.
        let otro = proceso(11, 1, 350, "/otra/ajeno.exe");
        let hijo = proceso(13, 11, 360, "/otra/hijo.exe");
        assert_eq!(f.mirar(&[], Some(&lista(&[juego, otro.clone(), hijo.clone()])), 400), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[otro, hijo])), 500), NoCorre);
    }

    #[test]
    fn a_child_born_just_before_its_parent_ended_still_counts() {
        let mut f = familia(&[]);
        assert_eq!(f.mirar(&[10], Some(&lista(&[proceso(10, 1, 100, "/x/l.exe")])), 200), Corre);
        // Entre una mirada y otra abrió el juego y se cerró.
        assert_eq!(f.mirar(&[], Some(&lista(&[proceso(12, 10, 210, "/x/j.exe")])), 300), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[])), 400), NoCorre);
    }

    #[test]
    fn a_launcher_gone_before_the_first_look_still_counts() {
        let juego = proceso(12, 10, 110, "/x/j.exe");
        let mut f = familia(&[]);
        f.registrar(10, Some(100));
        assert_eq!(f.mirar(&[], Some(&lista(&[juego.clone()])), 200), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[])), 300), NoCorre);
        // Sin apuntarlo no se sabría de quién es.
        assert_eq!(familia(&[]).mirar(&[], Some(&lista(&[juego])), 200), NoCorre);
    }

    #[test]
    fn children_of_whoever_inherits_the_number_are_not_the_game() {
        let mut f = familia(&[]);
        assert_eq!(f.mirar(&[10], Some(&lista(&[proceso(10, 1, 100, "/x/l.exe")])), 200), Corre);
        // Todo pasa entre dos miradas: el lanzador abre el juego, se cierra y otro hereda su número.
        let juego = proceso(12, 10, 210, "/x/j.exe");
        let otro = proceso(10, 1, 220, "/otra/ajeno.exe");
        let hijo = proceso(13, 10, 230, "/otra/hijo.exe");
        assert_eq!(f.mirar(&[], Some(&lista(&[juego, otro.clone(), hijo.clone()])), 300), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[otro, hijo])), 400), NoCorre);
    }

    #[test]
    fn a_store_game_is_found_by_its_folder() {
        let vieja = proceso(5, 1, 50, &en_carpeta("servicio.exe"));
        let tienda = proceso(6, 1, 60, "/tienda/EpicGamesLauncher.exe");
        let mut f = familia(&[vieja.clone(), tienda.clone()]);
        // Lo que ya estaba abierto no es el juego recién lanzado.
        assert_eq!(f.mirar(&[], Some(&lista(&[vieja.clone(), tienda.clone()])), 100), NoCorre);
        let vecino = proceso(7, 6, 105, &format!("{JUEGO} 2/juego.exe"));
        assert_eq!(f.mirar(&[], Some(&lista(&[vieja.clone(), vecino.clone()])), 110), NoCorre);
        let juego = proceso(8, 6, 120, &en_carpeta("bin/juego.exe"));
        assert_eq!(f.mirar(&[], Some(&lista(&[vieja.clone(), vecino, juego])), 130), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[vieja, tienda])), 200), NoCorre);
        // El mismo número que uno de antes, pero más nuevo, sí cuenta.
        assert_eq!(f.mirar(&[], Some(&lista(&[proceso(5, 1, 250, &en_carpeta("j.exe"))])), 300), Corre);
    }

    #[test]
    fn stores_and_browsers_opened_by_the_game_do_not_keep_it_open() {
        let mut f = familia(&[]);
        let juego = proceso(10, 1, 100, &en_carpeta("j.exe"));
        let steam = proceso(11, 10, 110, "/steam/Steam.exe");
        let suyo = proceso(12, 11, 115, "/steam/otro.exe");
        let web = proceso(13, 10, 120, "/web/msedge.exe");
        let fuera = [steam, suyo, web];
        let todos: Vec<_> = fuera.iter().cloned().chain([juego]).collect();
        assert_eq!(f.mirar(&[10], Some(&lista(&todos)), 200), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&fuera)), 300), NoCorre);
    }

    #[test]
    fn hidden_details_are_not_invented() {
        // Sin lista solo se sabe del que abrimos.
        let mut f = familia(&[]);
        assert_eq!(f.mirar(&[10], None, 100), Corre);
        assert_eq!(f.mirar(&[], None, 200), NoSeSabe);
        // Windows no deja ver la ruta del juego, pero lo abrió el nuestro.
        let mut f = familia(&[]);
        let propio = proceso(10, 1, 100, "/x/l.exe");
        let mut oculto = proceso(11, 10, 110, "/x/j.exe");
        (oculto.started, oculto.path) = (None, None);
        assert_eq!(f.mirar(&[10], Some(&lista(&[propio, oculto.clone()])), 200), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[oculto])), 300), Corre);
        assert_eq!(f.mirar(&[], Some(&lista(&[])), 400), NoCorre);
    }

    #[test]
    fn a_folder_that_says_nothing_is_not_used() {
        let raiz = if cfg!(windows) { r"C:\" } else { "/" };
        for carpeta in [raiz, "", "relativa"] {
            assert!(!Familia::new(Some(carpeta.into()), None).tiene_carpeta(), "{carpeta}");
        }
        assert!(familia(&[]).tiene_carpeta());
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_ignore_case() {
        assert!(esta_dentro(Path::new(r"C:\Juegos\Ñandú"), Path::new(r"c:\juegos\ÑANDÚ\bin\j.exe")));
        assert!(!esta_dentro(Path::new(r"C:\Juegos\Uno"), Path::new(r"C:\Juegos\Uno")));
        assert!(!esta_dentro(Path::new(r"C:\Juegos\Uno"), Path::new(r"C:\Juegos")));
    }

    #[test]
    fn what_a_copy_opens_belongs_to_its_player() {
        let proceso = |pid, parent, started| {
            let info = ProcessInfo { pid, parent, name: "juego.exe".into(), started: Some(started), path: None };
            (pid, info)
        };
        let mut f = Familia::default();
        for (jugador, pid) in [(0, 10), (1, 20)] {
            f.registrar(pid, Some(100));
            f.es_de(pid, jugador);
        }
        // La primera abrió otro que abrió la ventana. El último nació antes que su supuesto padre.
        let procesos = HashMap::from([
            proceso(10, 1, 100),
            proceso(12, 11, 300),
            proceso(11, 10, 200),
            proceso(20, 1, 100),
            proceso(30, 20, 50),
        ]);
        f.mirar(&[], Some(&procesos), 400);
        assert_eq!([10, 11, 12, 20, 30].map(|pid| f.jugador(pid)), [Some(0), Some(0), Some(0), Some(1), None]);
    }
}
