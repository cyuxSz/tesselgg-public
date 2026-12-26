//! Siempre en carpetas temporales: nunca los perfiles ni los ajustes de quien prueba.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use flume::Receiver;
use tempfile::TempDir;
use tessel_core::profiles::{ImportChoice, PlayerProfile, ProfileStore, export_tesselprofile};

use super::disco::{Foto, Pedido, Respuesta, Resultado};
use super::*;
use crate::{
    state::{CambioBoton, SeatProfile},
    teso::LISTOS,
};

const INDICE: &str = "profiles.toml";

fn mapeo(boton: &str, accion: &str) -> SeatProfile {
    SeatProfile {
        pad: [(boton.to_owned(), accion.to_owned())].into(),
        keyboard: [("W".to_owned(), "Saltar".to_owned())].into(),
    }
}

fn asignar(id: &str, teclado: bool, boton: &str, accion: &str) -> Cambio {
    let cambio = CambioBoton::Asignar { boton: boton.to_owned(), accion: accion.to_owned() };
    Cambio::Mapeo { id: id.to_owned(), teclado, cambio }
}

fn mio() -> Adopcion {
    Adopcion { teso: LISTOS[2].1.clone(), mapeo: mapeo("A", "Correr") }
}

fn carpetas(raiz: &TempDir, adopcion: Option<Adopcion>) -> Carpetas {
    Carpetas {
        perfiles: raiz.path().join("datos/profiles"),
        anterior: Some(raiz.path().join("anterior")),
        adopcion,
    }
}

fn abrir(carpetas: &Carpetas) -> (Foto, Vec<String>) {
    match carpetas.atender(Pedido::Abrir, crate::idioma::Idioma::Es) {
        (Some(foto), Resultado::Abierto(avisos)) => (foto, avisos),
        (_, otro) => panic!("{otro:?}"),
    }
}

/// La pantalla con su hilo, ya abierta.
struct Mesa {
    store: PerfilesStore,
    respuestas: Receiver<Respuesta>,
    raiz: TempDir,
}

impl Mesa {
    fn nueva() -> Self {
        let raiz = tempfile::tempdir().unwrap();
        let (store, respuestas) =
            PerfilesStore::abrir(carpetas(&raiz, Some(mio())), crate::idioma::Idioma::Es);
        let mut mesa = Self { store, respuestas: respuestas.unwrap(), raiz };
        assert_eq!(mesa.store.carga, Carga::Cargando);
        assert!(
            mesa.store.activo().is_none()
                && mesa.store.impedimento(crate::idioma::Idioma::Es).is_some()
        );
        assert_eq!(mesa.esperar(), None);
        assert!(mesa.store.lista());
        mesa
    }
    fn esperar(&mut self) -> Option<String> {
        let respuesta = self.respuestas.recv_timeout(Duration::from_secs(20)).unwrap();
        self.store.recibir(respuesta)
    }
    fn dir(&self) -> PathBuf {
        self.raiz.path().join("datos/profiles")
    }
    fn id(&self, i: usize) -> String {
        self.store.perfiles()[i].id.clone()
    }
    fn partida(&self, id: &str, datos: &[u8]) -> PathBuf {
        let partidas = self.dir().join(id).join("saves");
        fs::create_dir_all(&partidas).unwrap();
        fs::write(partidas.join("slot"), datos).unwrap();
        partidas.join("slot")
    }
    fn paquete(&self, perfil: &PlayerProfile) -> PathBuf {
        let paquete = self.raiz.path().join("p.tesselprofile");
        export_tesselprofile(&self.dir(), perfil, &paquete).unwrap();
        paquete
    }
    fn en_disco(&self) -> Vec<PlayerProfile> {
        ProfileStore::load(&self.dir()).unwrap().profiles
    }
}

fn indice(dir: &Path) -> Vec<u8> {
    fs::read(dir.join(INDICE)).unwrap()
}

#[test]
fn el_primer_inicio_pasa_el_teso_y_el_mapeo_y_el_segundo_no_repite_nada() {
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    let (foto, avisos) = abrir(&suyas);
    assert!(avisos.is_empty(), "{avisos:?}");
    let yo = foto.indice.active_profile().unwrap().clone();
    assert_eq!((teso_de(&yo), mapeo_de(&yo)), (Some(mio().teso), mio().mapeo));
    assert_eq!(foto.indice.active.as_ref(), Some(&yo.id));

    let antes = indice(&suyas.perfiles);
    // Desde aquí manda el perfil, aunque los ajustes viejos digan otra cosa.
    let otros = Adopcion { teso: LISTOS[4].1.clone(), mapeo: mapeo("B", "Otra") };
    let (foto, _) = abrir(&carpetas(&raiz, Some(otros)));
    assert_eq!(foto.indice.active_profile(), Some(&yo));
    assert_eq!(indice(&suyas.perfiles), antes);
}

#[test]
fn los_perfiles_del_lanzador_anterior_se_conservan() {
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    // El primero no tenía Teso: es el del usuario y recibe el suyo.
    let viejos = vec![PlayerProfile::new("Ana", 0), PlayerProfile::new("Beto", 1)];
    ProfileStore { profiles: viejos.clone() }.save(&suyas.perfiles).unwrap();
    let (foto, _) = abrir(&suyas);
    let ahora = &foto.indice.store.profiles;
    assert_eq!((ahora.len(), ahora[0].nickname.as_str(), &ahora[1]), (2, "Ana", &viejos[1]));
    assert_eq!(teso_de(&ahora[0]), Some(mio().teso));

    // Si ya tenía otro, no se pisa: el del usuario va en uno nuevo.
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    let mut ana = PlayerProfile::new("Ana", 0);
    ana.set_teso(&LISTOS[5].1.codigo(), |_| true);
    ProfileStore { profiles: vec![ana.clone()] }.save(&suyas.perfiles).unwrap();
    let (foto, _) = abrir(&suyas);
    assert_eq!(foto.indice.store.profiles[0], ana);
    let yo = foto.indice.active_profile().unwrap();
    assert_eq!((yo.nickname.as_str(), teso_de(yo)), ("Mi perfil", Some(mio().teso)));
    assert_eq!(abrir(&suyas).0.indice.store.profiles.len(), 2);
}

#[test]
fn sin_poder_leer_los_ajustes_se_espera_para_pasarlos() {
    let raiz = tempfile::tempdir().unwrap();
    let (foto, _) = abrir(&carpetas(&raiz, None));
    assert!(foto.indice.active.is_none() && foto.indice.active_profile().is_some());
    let (foto, _) = abrir(&carpetas(&raiz, Some(mio())));
    assert_eq!(foto.indice.active_profile().and_then(teso_de), Some(mio().teso));
}

#[test]
fn un_indice_danado_se_aparta_y_se_avisa() {
    for danado in [&b"profiles = ["[..], b"\xff\xfe", b"[[profiles]]\nid = 3\n"] {
        let raiz = tempfile::tempdir().unwrap();
        let suyas = carpetas(&raiz, Some(mio()));
        fs::create_dir_all(suyas.perfiles.join("ana/saves")).unwrap();
        fs::write(suyas.perfiles.join(INDICE), danado).unwrap();
        let (foto, avisos) = abrir(&suyas);
        assert!(avisos.len() == 1 && avisos[0].contains("dañado"), "{avisos:?}");
        assert!(!avisos[0].contains(r"\\?\"), "{avisos:?}");
        let aparte = fs::read_dir(&suyas.perfiles)
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().contains("danado"))
            .unwrap();
        assert_eq!(fs::read(aparte).unwrap(), danado);
        // La carpeta con partidas vuelve a tener su perfil.
        assert_eq!(foto.indice.store.profiles[0].id, "ana");
    }
}

#[test]
fn si_no_se_pueden_abrir_no_se_crea_nada_y_se_puede_reintentar() {
    let raiz = tempfile::tempdir().unwrap();
    fs::write(raiz.path().join("datos"), b"").unwrap();
    let (mut store, respuestas) =
        PerfilesStore::abrir(carpetas(&raiz, Some(mio())), crate::idioma::Idioma::Es);
    let respuestas = respuestas.unwrap();
    let esperar = |store: &mut PerfilesStore| {
        store.recibir(respuestas.recv_timeout(Duration::from_secs(20)).unwrap())
    };
    assert!(esperar(&mut store).unwrap().contains("No se pudieron abrir tus perfiles"));
    assert!(
        matches!(store.carga, Carga::Fallo(_))
            && store.impedimento(crate::idioma::Idioma::Es).is_some()
    );
    assert!(!store.cambiar(Cambio::Elegir("x".to_owned())) && store.crear().is_none());
    fs::remove_file(raiz.path().join("datos")).unwrap();
    store.reintentar();
    assert_eq!(esperar(&mut store), None);
    assert!(store.lista() && store.en_asiento(0).is_some());
}

#[test]
fn el_modo_portatil_guarda_junto_al_programa() {
    let raiz = tempfile::tempdir().unwrap();
    let datos = tessel_core::portable_mode::StoragePaths::resolve(raiz.path(), true, None).unwrap();
    let suyas = Carpetas { perfiles: datos.profiles_dir.clone(), anterior: None, adopcion: Some(mio()) };
    abrir(&suyas);
    assert!(raiz.path().join("TesselGG_Data/profiles").join(INDICE).is_file());
    assert_eq!(fs::read_dir(raiz.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn en_windows_se_avisa_de_los_perfiles_anteriores_sin_copiarlos() {
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    let viejo = suyas.anterior.clone().unwrap().join("ana/saves");
    fs::create_dir_all(&viejo).unwrap();
    let (_, avisos) = abrir(&suyas);
    assert!(avisos.len() == 1 && avisos[0].contains("No se copiaron"), "{avisos:?}");
    assert!(viejo.is_dir() && !suyas.perfiles.join("ana").exists());
}

#[test]
fn crear_renombrar_elegir_y_quitar_quedan_guardados() {
    let mut mesa = Mesa::nueva();
    let yo = mesa.id(0);
    let nuevo = mesa.store.crear().unwrap();
    assert_eq!(mesa.store.perfil(&nuevo).unwrap().nickname, "Jugador 3");
    assert!(mesa.store.cambiar(Cambio::Renombrar(nuevo.clone(), "  Carla ".to_owned())));
    assert!(mesa.store.cambiar(Cambio::Mando(nuevo.clone(), "PlayStation".to_owned())));
    assert!(mesa.store.cambiar(Cambio::Teso(nuevo.clone(), LISTOS[1].1.clone())));
    assert!(mesa.store.cambiar(asignar(&nuevo, false, "X", "Lanzar")));
    assert!(mesa.store.cambiar(asignar(&nuevo, true, "W", "Saltar")));
    mesa.store.elegir(&nuevo);
    // La respuesta de un cambio anterior no deshace en pantalla los que siguen.
    for _ in 0..6 {
        mesa.esperar();
        assert_eq!(mesa.store.activo().unwrap().nickname, "Carla");
    }
    mesa.esperar();
    let carla = mesa.store.activo().unwrap().clone();
    assert_eq!((carla.id.as_str(), carla.preferred_controller.as_str()), (nuevo.as_str(), "PlayStation"));
    assert_eq!((teso_de(&carla), mapeo_de(&carla)), (Some(LISTOS[1].1.clone()), mapeo("X", "Lanzar")));
    assert_eq!(mesa.en_disco()[2], carla);
    assert_eq!(ProfileStore::load_index(&mesa.dir()).unwrap().active.as_ref(), Some(&nuevo));

    // Quitar el activo deja sus partidas y pasa al primero.
    let slot = mesa.partida(&nuevo, b"progreso");
    mesa.store.preguntar_quitar(&nuevo);
    // Sin saber todavía si tiene partidas no se quita.
    mesa.store.confirmar(None);
    assert_eq!(mesa.store.perfiles().len(), 3);
    mesa.esperar();
    assert_eq!(mesa.store.dialogo, Some(Dialogo::Quitar { id: nuevo, cuenta: Some(Ok((1, 0))) }));
    assert!(mesa.store.cancelar());
    assert_eq!(mesa.store.perfiles().len(), 3);
    mesa.store.preguntar_quitar(&carla.id);
    mesa.esperar();
    mesa.store.confirmar(None);
    assert_eq!(mesa.esperar(), None);
    assert_eq!((mesa.en_disco().len(), mesa.store.activo().unwrap().id.as_str()), (2, yo.as_str()));
    assert_eq!(mesa.store.asiento_de(&yo), Some(0));
    assert_eq!(fs::read(slot).unwrap(), b"progreso");

    // El último no se puede quitar.
    let otro = mesa.id(1);
    assert!(mesa.store.cambiar(Cambio::Quitar(otro)));
    assert!(!mesa.store.cambiar(Cambio::Quitar(yo)));
    assert!(mesa.store.mensaje.as_ref().unwrap().1);
}

#[test]
fn lo_que_no_se_pudo_guardar_se_deshace_y_se_dice() {
    let mut mesa = Mesa::nueva();
    let antes = mesa.store.perfiles().to_vec();
    assert!(mesa.store.cambiar(Cambio::Renombrar(antes[0].id.clone(), "x".repeat(97))));
    // Al cerrar en este momento también se avisa.
    assert!(mesa.store.terminar().unwrap_err().contains("No se guardó"));
    assert!(mesa.esperar().unwrap().contains("Nombre de perfil inválido"));
    assert_eq!(mesa.store.perfiles(), antes);
    assert_eq!(mesa.store.terminar(), Ok(()));
}

#[test]
fn sin_poder_releer_lo_que_no_se_guardo_no_se_da_por_guardado() {
    let mut mesa = Mesa::nueva();
    let (yo, nuevo) = (mesa.id(0), LISTOS[3].1.clone());
    let bueno = indice(&mesa.dir());
    fs::write(mesa.dir().join(INDICE), b"profiles = [").unwrap();
    assert!(mesa.store.confirmado() && mesa.store.pendiente().is_none());
    assert!(mesa.store.cambiar(Cambio::Teso(yo.clone(), nuevo.clone())));
    let turno = mesa.store.pendiente().unwrap();
    assert_eq!(mesa.store.como_quedo(turno), None);
    assert!(mesa.esperar().is_some());
    assert!(mesa.store.como_quedo(turno).unwrap().is_err() && !mesa.store.confirmado());
    // Arreglado el archivo, guardar lo mismo lo escribe de verdad.
    fs::write(mesa.dir().join(INDICE), bueno).unwrap();
    assert!(mesa.store.cambiar(Cambio::Teso(yo, nuevo.clone())));
    let otra_vez = mesa.store.pendiente().unwrap();
    assert_eq!(mesa.esperar(), None);
    assert_eq!(mesa.store.como_quedo(otra_vez), Some(Ok(())));
    // El primer fallo no se olvida: puede que su pantalla todavía no lo haya mirado.
    assert!(mesa.store.como_quedo(turno).unwrap().is_err() && mesa.store.confirmado());
    assert_eq!(teso_de(&mesa.en_disco()[0]), Some(nuevo));
}

#[test]
fn si_no_se_guarda_quien_es_el_mio_cada_uno_vuelve_a_su_asiento() {
    let mut mesa = Mesa::nueva();
    let (yo, otro) = (mesa.id(0), mesa.id(1));
    let tercero = mesa.store.crear().unwrap();
    mesa.esperar();
    assert!(mesa.store.sentar(3, Some(&otro)));
    let bueno = indice(&mesa.dir());
    let romper = |mesa: &Mesa| fs::write(mesa.dir().join(INDICE), b"profiles = [").unwrap();
    let como_antes = |mesa: &Mesa| {
        assert_eq!(mesa.store.activo().unwrap().id, yo);
        assert_eq!(
            (mesa.store.asiento_de(&yo), mesa.store.asiento_de(&otro)),
            (Some(0), Some(3))
        );
    };
    romper(&mesa);
    mesa.store.elegir(&otro);
    assert_eq!(mesa.store.asiento_de(&otro), Some(0));
    mesa.esperar();
    como_antes(&mesa);
    // Dos seguidas que fallan vuelven a lo de antes de la primera.
    mesa.store.elegir(&otro);
    mesa.store.elegir(&tercero);
    mesa.esperar();
    assert_eq!(mesa.store.asiento_de(&tercero), Some(0));
    mesa.esperar();
    como_antes(&mesa);
    assert_eq!(mesa.store.asiento_de(&tercero), None);
    // Si mientras tanto se dejó P1 sin perfil, así se queda.
    mesa.store.elegir(&otro);
    assert!(mesa.store.sentar(0, None));
    mesa.esperar();
    assert!(mesa.store.en_asiento(0).is_none() && mesa.store.activo().unwrap().id == yo);
    // Si el que estaba en P1 se sentó en otro lugar, ahí se queda.
    assert!(mesa.store.sentar(3, None) && mesa.store.sentar(0, Some(&yo)));
    mesa.esperar();
    mesa.store.elegir(&otro);
    assert!(mesa.store.sentar(2, Some(&yo)));
    mesa.esperar();
    assert_eq!(mesa.store.asiento_de(&yo), Some(2));
    assert!(mesa.store.en_asiento(0).is_none() && mesa.store.activo().unwrap().id == yo);
    fs::write(mesa.dir().join(INDICE), bueno).unwrap();
    mesa.store.elegir(&otro);
    assert_eq!(mesa.esperar(), None);
    assert_eq!(mesa.store.asiento_de(&otro), Some(0));
}

#[test]
fn un_aviso_de_apertura_no_se_pierde_si_despues_falla_algo() {
    let mut store = PerfilesStore::sin_carpeta();
    let resultado = Resultado::NoAbre {
        error: "disco lleno".to_owned(),
        avisos: vec!["Se apartó el índice en «aparte.toml».".to_owned()],
    };
    let aviso = store
        .recibir(Respuesta {
            turno: 0,
            foto: None,
            resultado,
        })
        .unwrap();
    assert!(aviso.contains("aparte.toml") && aviso.contains("disco lleno"));
}

#[test]
fn lo_importado_se_ve_aunque_no_se_pueda_releer_la_lista() {
    let mut mesa = Mesa::nueva();
    let nuevo = PlayerProfile::new("Dana", 7);
    let resultado = Resultado::Importado(Box::new(nuevo.clone()));
    mesa.store.recibir(Respuesta {
        turno: 1,
        foto: None,
        resultado,
    });
    assert_eq!(mesa.store.perfil(&nuevo.id), Some(&nuevo));
}

#[test]
fn lo_importado_no_tapa_un_cambio_posterior_del_mismo_perfil() {
    let mut mesa = Mesa::nueva();
    let mut importado = mesa.store.perfil(&mesa.id(0)).unwrap().clone();
    importado.nickname = "Del archivo".to_owned();
    let foto = Foto { indice: mesa.store.indice.clone(), ..Default::default() };
    assert!(mesa.store.cambiar(Cambio::Renombrar(importado.id.clone(), "Reciente".to_owned())));
    // Responde una importación pedida antes que el nombre nuevo.
    mesa.store.recibir(Respuesta {
        turno: 1,
        foto: Some(foto),
        resultado: Resultado::Importado(Box::new(importado.clone())),
    });
    assert_eq!(mesa.store.perfil(&importado.id).unwrap().nickname, "Reciente");
}

#[test]
fn un_perfil_no_ocupa_dos_asientos() {
    let mut mesa = Mesa::nueva();
    let (yo, otro) = (mesa.id(0), mesa.id(1));
    assert_eq!(mesa.store.asiento_de(&yo), Some(0));
    assert!(!mesa.store.sentar(3, Some(&yo)));
    assert!(mesa.store.sentar(3, Some(&otro)) && !mesa.store.sentar(2, Some(&otro)));
    assert!(!mesa.store.sentar(8, Some(&otro)) && !mesa.store.sentar(1, Some("nadie")));
    // Al elegirlo como propio pasa al primer asiento.
    mesa.store.elegir(&otro);
    assert_eq!((mesa.store.asiento_de(&otro), mesa.store.asiento_de(&yo)), (Some(0), None));
    assert!(mesa.store.en_asiento(3).is_none());
    // Sin perfil también se juega, y el del usuario sigue siendo el mismo.
    assert!(mesa.store.sentar(0, None) && mesa.store.en_asiento(0).is_none());
    assert_eq!(mesa.store.activo().unwrap().id, otro);
}

#[test]
fn un_perfil_que_ya_existe_se_pregunta_y_valen_las_dos_opciones() {
    let mut mesa = Mesa::nueva();
    let id = mesa.id(1);
    let slot = mesa.partida(&id, b"del archivo");
    let mut suyo = mesa.store.perfil(&id).unwrap().clone();
    suyo.nickname = "Del archivo".to_owned();
    let paquete = mesa.paquete(&suyo);
    fs::write(&slot, b"de esta PC").unwrap();
    let antes = indice(&mesa.dir());

    let preguntar = |mesa: &mut Mesa| {
        mesa.store.importar(paquete.clone());
        assert!(mesa.store.ocupado(crate::idioma::Idioma::Es).is_some());
        assert_eq!(mesa.esperar(), None);
        assert!(mesa.store.ocupado(crate::idioma::Idioma::Es).is_none());
        let Some(Dialogo::Conflicto { conflicto, locales, .. }) = &mesa.store.dialogo else {
            panic!("{:?}", mesa.store.dialogo);
        };
        assert_eq!((conflicto.bundle_profile.nickname.as_str(), conflicto.bundle_saves), ("Del archivo", 1));
        assert_eq!(locales, &Ok(1));
    };
    // Cancelar no cambia nada.
    preguntar(&mut mesa);
    mesa.store.confirmar(None);
    assert!(mesa.store.dialogo.is_some() && mesa.store.cancelar());
    assert_eq!((indice(&mesa.dir()), fs::read(&slot).unwrap()), (antes, b"de esta PC".to_vec()));

    preguntar(&mut mesa);
    mesa.store.confirmar(Some(ImportChoice::AddAsNew));
    assert_eq!(mesa.esperar(), None);
    assert_eq!(mesa.store.perfiles().len(), 3);
    assert_eq!(fs::read(&slot).unwrap(), b"de esta PC");
    let nuevo = mesa.dir().join(mesa.id(2)).join("saves/slot");
    assert_eq!(fs::read(nuevo).unwrap(), b"del archivo");

    preguntar(&mut mesa);
    mesa.store.confirmar(Some(ImportChoice::Replace));
    assert_eq!(mesa.esperar(), None);
    assert_eq!((mesa.store.perfiles().len(), fs::read(&slot).unwrap()), (3, b"del archivo".to_vec()));
    assert_eq!(mesa.store.perfil(&id).unwrap().nickname, "Del archivo");
    // El usuario sigue siendo el mismo.
    assert_eq!(mesa.store.asiento_de(&mesa.id(0)), Some(0));

    // Lo que había se puede recuperar desde la lista de respaldos.
    mesa.store.ver_respaldos(&id);
    mesa.esperar();
    let Some(Dialogo::Respaldos { lista: Some(lista), .. }) = mesa.store.dialogo.clone() else { panic!() };
    assert_eq!((lista.len(), lista[0].fecha.len()), (1, "14/03/2026 21:40:12".len()));
    let respaldo = lista[0].clone();
    mesa.store.dialogo = Some(Dialogo::Restaurar { id: id.clone(), respaldo: respaldo.clone() });
    // Volver atrás enseña la lista otra vez y no restaura.
    assert!(mesa.store.cancelar());
    mesa.esperar();
    assert!(matches!(mesa.store.dialogo, Some(Dialogo::Respaldos { .. })));
    assert_eq!(fs::read(&slot).unwrap(), b"del archivo");
    mesa.store.dialogo = Some(Dialogo::Restaurar { id, respaldo });
    mesa.store.confirmar(None);
    assert_eq!(mesa.esperar(), None);
    assert_eq!(fs::read(&slot).unwrap(), b"de esta PC");

    // Quedaron copias: se borran solo al confirmar.
    let copias = mesa.store.copias.clone();
    assert!(!copias.is_empty());
    mesa.store.dialogo = Some(Dialogo::Limpiar(copias.clone()));
    assert!(mesa.store.cancelar() && copias.iter().all(|c| c.exists()));
    mesa.store.dialogo = Some(Dialogo::Limpiar(copias.clone()));
    mesa.store.confirmar(None);
    assert_eq!(mesa.esperar(), None);
    assert!(mesa.store.copias.is_empty() && !copias.iter().any(|c| c.exists()));
    assert_eq!(fs::read(&slot).unwrap(), b"de esta PC");
}

#[test]
fn reemplazar_no_pisa_lo_que_otra_ventana_cambio_con_la_pregunta_abierta() {
    let mut mesa = Mesa::nueva();
    let yo = mesa.store.activo().unwrap().clone();
    let paquete = mesa.paquete(&yo);
    mesa.store.importar(paquete);
    mesa.esperar();
    let nuevo = LISTOS[4].1.clone();
    ProfileStore::edit(&mesa.dir(), |indice| {
        disco::Cambio::Teso(yo.id.clone(), nuevo.clone()).aplicar(indice, crate::idioma::Idioma::Es)
    })
    .unwrap();
    mesa.store.confirmar(Some(ImportChoice::Replace));
    assert_eq!(mesa.esperar(), None);
    // Pregunta otra vez, ahora con lo que hay de verdad.
    let Some(Dialogo::Conflicto { conflicto, .. }) = &mesa.store.dialogo else {
        panic!("{:?}", mesa.store.dialogo);
    };
    assert_eq!(conflicto.local_profile.as_ref().and_then(teso_de), Some(nuevo.clone()));
    assert_eq!(teso_de(&mesa.en_disco()[0]), Some(nuevo));
}

#[test]
fn cambiar_un_boton_respeta_lo_que_otra_ventana_cambio_en_los_demas() {
    let mut mesa = Mesa::nueva();
    let yo = mesa.store.activo().unwrap().id.clone();
    let otra_ventana = |mesa: &Mesa, cambio: Cambio| {
        ProfileStore::edit(&mesa.dir(), |indice| cambio.aplicar(indice, crate::idioma::Idioma::Es)).unwrap();
    };
    let en_disco = |mesa: &Mesa| mapeo_de(&mesa.en_disco()[0]);
    // Esta ventana sigue viendo solo A y W.
    otra_ventana(&mesa, asignar(&yo, false, "B", "Lanzar"));
    otra_ventana(&mesa, asignar(&yo, true, "Q", "Agacharse"));
    assert_eq!(mapeo_de(mesa.store.activo().unwrap()), mio().mapeo);
    assert!(mesa.store.cambiar(asignar(&yo, false, "X", "Recargar")));
    assert_eq!(mesa.esperar(), None);
    let mut esperado = mio().mapeo;
    esperado.pad.extend([("B".to_owned(), "Lanzar".to_owned()), ("X".to_owned(), "Recargar".to_owned())]);
    esperado.keyboard.insert("Q".to_owned(), "Agacharse".to_owned());
    assert_eq!(en_disco(&mesa), esperado);
    // Y ya se ve también aquí.
    assert_eq!(mapeo_de(mesa.store.activo().unwrap()), esperado);

    // Quitar uno tampoco devuelve ni borra los de la otra.
    otra_ventana(&mesa, asignar(&yo, false, "Y", "Mapa"));
    let quitar = |boton: &str| Cambio::Mapeo {
        id: yo.clone(),
        teclado: false,
        cambio: CambioBoton::Quitar(boton.to_owned()),
    };
    otra_ventana(&mesa, quitar("B"));
    assert!(mesa.store.cambiar(quitar("A")));
    assert_eq!(mesa.esperar(), None);
    esperado.pad = [("X".to_owned(), "Recargar".to_owned()), ("Y".to_owned(), "Mapa".to_owned())].into();
    assert_eq!(en_disco(&mesa), esperado);

    // Una acción sigue en un solo botón, aunque la otra ventana la acabe de poner en otro.
    otra_ventana(&mesa, asignar(&yo, false, "B", "Pausa"));
    assert!(mesa.store.cambiar(asignar(&yo, false, "A", "Pausa")));
    assert_eq!(mesa.esperar(), None);
    esperado.pad.insert("A".to_owned(), "Pausa".to_owned());
    assert_eq!(en_disco(&mesa), esperado);
}

#[test]
fn un_boton_de_una_version_mas_nueva_no_se_pisa_y_se_avisa() {
    let mut mesa = Mesa::nueva();
    let yo = mesa.store.activo().unwrap().id.clone();
    // Lo escribe otra ventana, así que en pantalla todavía no se sabe.
    ProfileStore::edit(&mesa.dir(), |indice| {
        indice.store.profiles[0].extra["mapeo"]["pad"]
            .as_table_mut()
            .unwrap()
            .insert("B".to_owned(), vec![1, 2].into());
        Ok(())
    })
    .unwrap();
    let antes = indice(&mesa.dir());
    assert!(mesa.store.cambiar(asignar(&yo, false, "B", "Lanzar")));
    assert!(mesa.esperar().unwrap().contains("versión más nueva"));
    assert_eq!(indice(&mesa.dir()), antes);
    // Ya con lo que hay en disco, ni siquiera se intenta.
    assert!(!mesa.store.cambiar(asignar(&yo, false, "B", "Lanzar")));
    assert!(mesa.store.mensaje.as_ref().unwrap().1);
    assert_eq!(mapeo_de(mesa.store.activo().unwrap()), mio().mapeo);
}

#[test]
fn reemplazar_no_borra_un_teso_que_esta_version_no_entiende() {
    for (local, del_paquete, se_puede) in [
        ("FUTURO-3", Some(LISTOS[1].1.codigo().into()), false),
        ("FUTURO-3", Some("FUTURO-4".into()), false),
        // Ni siquiera es un texto.
        ("FUTURO-3", Some(vec![1, 2].into()), false),
        ("FUTURO-3", Some("FUTURO-3".into()), true),
        ("FUTURO-3", None, true),
        (LISTOS[2].1.codigo().as_str(), Some("FUTURO-4".into()), true),
    ] {
        let mut mesa = Mesa::nueva();
        let mut suyo = mesa.store.activo().unwrap().clone();
        suyo.extra.remove("teso");
        suyo.extra.extend(del_paquete.clone().map(|teso| ("teso".to_owned(), teso)));
        let paquete = mesa.paquete(&suyo);
        ProfileStore::edit(&mesa.dir(), |indice| {
            indice.store.profiles[0].extra.insert("teso".to_owned(), local.into());
            Ok(())
        })
        .unwrap();
        let antes = indice(&mesa.dir());
        mesa.store.importar(paquete);
        mesa.esperar();
        mesa.store.confirmar(Some(ImportChoice::Replace));
        let aviso = mesa.esperar();
        assert_eq!(aviso.is_none(), se_puede, "{aviso:?}");
        let queda = del_paquete.filter(|_| se_puede).unwrap_or_else(|| local.into());
        assert_eq!(mesa.en_disco()[0].extra["teso"], queda);
        if !se_puede {
            assert!(aviso.unwrap().contains("versión más nueva"));
            assert_eq!(indice(&mesa.dir()), antes);
        }
    }
}

#[test]
fn un_paquete_de_antes_se_importa_y_no_borra_el_teso_ni_el_mapeo() {
    let mut mesa = Mesa::nueva();
    let yo = mesa.store.activo().unwrap().clone();
    mesa.partida(&yo.id, b"uno");
    let mut viejo = yo.clone();
    viejo.extra.clear();
    let paquete = mesa.paquete(&viejo);
    mesa.store.importar(paquete.clone());
    mesa.esperar();
    mesa.store.confirmar(Some(ImportChoice::Replace));
    assert_eq!(mesa.esperar(), None);
    assert_eq!(mesa.store.activo(), Some(&yo));

    // En una PC donde no estaba, entra sin Teso propio.
    let mut otra = Mesa::nueva();
    otra.store.importar(paquete);
    assert_eq!(otra.esperar(), None);
    let importado = otra.store.perfil(&yo.id).unwrap();
    assert_eq!((teso_de(importado), mapeo_de(importado)), (None, SeatProfile::default()));
}

#[test]
fn un_paquete_malo_no_cambia_nada() {
    let mut mesa = Mesa::nueva();
    let antes = indice(&mesa.dir());
    let malo = mesa.raiz.path().join("malo.tesselprofile");
    fs::write(&malo, b"no es un zip").unwrap();
    for paquete in [malo, mesa.raiz.path().join("no-existe"), mesa.raiz.path().to_owned()] {
        mesa.store.importar(paquete);
        assert!(mesa.esperar().unwrap().contains("No se importó"));
        assert!(mesa.store.ocupado(crate::idioma::Idioma::Es).is_none() && mesa.store.mensaje.as_ref().unwrap().1);
    }
    assert_eq!(indice(&mesa.dir()), antes);
}

#[test]
fn exportar_completa_el_nombre_y_no_pisa_archivos_ajenos() {
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    let id = abrir(&suyas).0.indice.active.unwrap();
    let exportar = |destino: PathBuf| {
        suyas
            .atender(Pedido::Exportar { id: id.clone(), destino }, crate::idioma::Idioma::Es)
            .1
    };
    let fallo = |resultado| match resultado {
        Resultado::Fallo(error) => error,
        otro => panic!("{otro:?}"),
    };
    assert!(matches!(exportar(raiz.path().join("Ana v1.2")), Resultado::Hecho(Some(_))));
    let creado = raiz.path().join("Ana v1.2.tesselprofile");
    assert!(creado.is_file());
    assert!(fallo(exportar(raiz.path().join("Ana v1.2"))).contains("Ya existe"));
    // Con la extensión, el selector ya preguntó si se reemplaza.
    assert!(matches!(exportar(creado), Resultado::Hecho(Some(_))));
    let antes = indice(&suyas.perfiles);
    for dentro in ["profiles.toml", "x.tesselprofile"] {
        assert!(fallo(exportar(suyas.perfiles.join(dentro))).contains("carpeta"));
    }
    assert_eq!(indice(&suyas.perfiles), antes);
}

#[test]
fn una_partida_recuperada_se_avisa_hasta_que_se_revisa() {
    let raiz = tempfile::tempdir().unwrap();
    let suyas = carpetas(&raiz, Some(mio()));
    abrir(&suyas);
    // Como la deja el motor: lo que no se reconoce no se ofrece para limpiar.
    let numero = "0a".repeat(16);
    let retirada = suyas.perfiles.join(format!(".tessel-import-retired-{numero}"));
    fs::create_dir_all(retirada.join("next/saves")).unwrap();
    let plan = "id = \"ana\"\nhad_dir = true\nhad_saves = true\nhad_baseline = false\n";
    fs::write(retirada.join("profile-import-v1.toml"), plan).unwrap();
    fs::write(retirada.join("import-build-v1.owner"), format!(".tessel-import-build-{numero}")).unwrap();
    fs::write(retirada.join("expected-index"), "").unwrap();
    fs::write(retirada.join("next/saves/slot"), b"del juego").unwrap();
    fs::write(retirada.join("recovered-saves-v1.notice"), "next").unwrap();

    let (mut store, respuestas) = PerfilesStore::abrir(suyas, crate::idioma::Idioma::Es);
    let respuestas = respuestas.unwrap();
    let esperar = |store: &mut PerfilesStore| {
        store.recibir(respuestas.recv_timeout(Duration::from_secs(20)).unwrap())
    };
    assert!(esperar(&mut store).unwrap().contains("partida recuperada"));
    // Mientras tenga el aviso no se puede limpiar.
    assert!(store.recuperadas.len() == 1 && store.copias.is_empty());
    let partida = store.recuperadas[0].clone();
    store.ya_la_revise(partida.clone());
    assert_eq!(esperar(&mut store), None);
    assert!(store.recuperadas.is_empty() && store.copias.len() == 1);
    assert_eq!(fs::read(partida.join("slot")).unwrap(), b"del juego");
}

#[test]
fn las_muestras_no_tocan_el_disco() {
    let mut store = PerfilesStore::de_muestra(&LISTOS[0].1, crate::idioma::Idioma::Es);
    assert!(store.es_muestra() && store.carpeta.is_none());
    let id = store.crear().unwrap();
    store.elegir(&id);
    assert_eq!(store.activo().unwrap().id, id);
    store.importar(PathBuf::from("no-existe"));
    store.exportar(id, PathBuf::from("no-existe"));
    assert!(store.ocupado(crate::idioma::Idioma::Es).is_none() && !store.mensaje.as_ref().unwrap().1);
    assert_eq!(store.terminar(), Ok(()));
    for dialogo in &crate::views::teso::DIALOGOS[1..] {
        store.dialogo = None;
        store.abrir_muestra(dialogo);
        assert!(store.dialogo.is_some(), "{dialogo}");
    }
    // Sin `--demo` no hay nada de muestra.
    let mut real = PerfilesStore::sin_carpeta();
    real.abrir_muestra("quitar");
    assert!(real.dialogo.is_none() && real.perfiles().is_empty());
}
