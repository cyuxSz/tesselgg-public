//! Exportación completa, identidad, restauración e índices dañados, siempre en carpetas temporales.
use anyhow::Result;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use tessel_core::profiles::{
    ImportChoice, PlayerProfile, ProfileConflict, ProfileStore, export_tesselprofile,
    import_tesselprofile_safe, list_rollbacks, restore_rollback,
};

const MIB: usize = 1024 * 1024;

fn save(root: &Path, profile: &PlayerProfile, rel: &str, data: &[u8]) -> Result<PathBuf> {
    let path = root.join(&profile.id).join("saves").join(rel);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(&path, data)?;
    Ok(path)
}

fn latest_name(root: &Path, id: &str) -> Result<String> {
    let path = list_rollbacks(root, id)?.remove(0);
    Ok(path.file_name().unwrap().to_str().unwrap().to_owned())
}

#[cfg(unix)]
#[test]
fn un_nombre_que_el_zip_cambiaria_no_se_publica() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    let slot = save(tmp.path(), &profile, r"slot\x.dat", b"datos")?;
    let out = tmp.path().join("p.tesselprofile");
    fs::write(&out, b"anterior")?;
    assert!(export_tesselprofile(tmp.path(), &profile, &out).is_err());
    assert_eq!(fs::read(out)?, b"anterior");
    let pdir = tmp.path().join(&profile.id);
    assert!(tessel_core::delta_sync::create_rollback_snapshot(&pdir).is_err());
    assert!(list_rollbacks(tmp.path(), &profile.id)?.is_empty());
    assert_eq!(fs::read(slot)?, b"datos");
    Ok(())
}

#[test]
fn cada_exportacion_incluye_todas_las_partidas_y_sirve_en_una_pc_nueva() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (source, out) = (tmp.path().join("origen"), tmp.path().join("p.tesselprofile"));
    let profile = PlayerProfile::new("Local", 1);
    save(&source, &profile, "a.dat", b"uno")?;
    save(&source, &profile, "nivel/b.dat", b"dos")?;
    assert_eq!(export_tesselprofile(&source, &profile, &out)?, 2);
    save(&source, &profile, "a.dat", b"uno cambiado")?;
    // La segunda exportación tampoco depende de lo que ya se exportó.
    assert_eq!(export_tesselprofile(&source, &profile, &out)?, 2);

    let clean = tmp.path().join("pc-nueva");
    let mut store = ProfileStore::open(&clean)?.value;
    let imported = import_tesselprofile_safe(&clean, &out, &mut store, None)?;
    assert_eq!(imported, profile);
    let saves = clean.join(&profile.id).join("saves");
    assert_eq!(fs::read(saves.join("a.dat"))?, b"uno cambiado");
    assert_eq!(fs::read(saves.join("nivel/b.dat"))?, b"dos");
    Ok(())
}

#[test]
fn lo_que_cabe_justo_se_importa_y_lo_que_no_cabe_nombra_el_archivo() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("origen");
    let out = tmp.path().join("p.tesselprofile");
    let profile = PlayerProfile::new("Local", 1);

    // Dos archivos de 16 MiB alcanzan a la vez el máximo por archivo y el total.
    let big = vec![7u8; 16 * MIB];
    save(&source, &profile, "a.dat", &big)?;
    save(&source, &profile, "b.dat", &big)?;
    assert_eq!(export_tesselprofile(&source, &profile, &out)?, 2);
    let mut store = ProfileStore::default();
    import_tesselprofile_safe(&tmp.path().join("destino"), &out, &mut store, None)?;

    let previous = fs::read(&out)?;
    let refused = |name: &str| -> Result<()> {
        let error = export_tesselprofile(&source, &profile, &out).unwrap_err().to_string();
        assert!(error.contains(name), "{error}");
        assert!(fs::read(&out)? == previous, "se tocó el paquete anterior");
        // Solo quedan el paquete, el origen y el destino: ningún temporal a medias.
        assert_eq!(fs::read_dir(tmp.path())?.count(), 3);
        Ok(())
    };
    let extra = save(&source, &profile, "c-total.dat", b"x")?;
    refused("c-total.dat")?;
    fs::remove_file(extra)?;
    fs::write(source.join(&profile.id).join("saves/b.dat"), vec![7u8; 16 * MIB + 1])?;
    refused("b.dat")
}

#[test]
fn el_tope_de_entradas_es_el_mismo_al_exportar_y_al_importar() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (source, out) = (tmp.path().join("origen"), tmp.path().join("p.tesselprofile"));
    let profile = PlayerProfile::new("Local", 1);
    for n in 0..126 {
        save(&source, &profile, &format!("{n:03}.dat"), b"x")?;
    }
    assert_eq!(export_tesselprofile(&source, &profile, &out)?, 126);
    import_tesselprofile_safe(&tmp.path().join("destino"), &out, &mut ProfileStore::default(), None)?;
    save(&source, &profile, "126.dat", b"x")?;
    let new_out = tmp.path().join("otro.tesselprofile");
    let error = export_tesselprofile(&source, &profile, &new_out).unwrap_err().to_string();
    assert!(error.contains("126.dat"), "{error}");
    assert!(!new_out.exists());
    Ok(())
}

#[test]
fn un_paquete_parcial_antiguo_se_sigue_importando() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let bundle = tmp.path().join("antiguo.tesselprofile");
    let mut zip = zip::ZipWriter::new(File::create(&bundle)?);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("profile.toml", opts)?;
    zip.write_all(
        b"id = \"host--p1-\"\nnickname = \"Host (P1)\"\navatar_rgb = [0, 113, 227]\n\
          steam_id = 76561197960287930\npreferred_controller = \"Xbox\"\nswap_nintendo_abxy = true\n",
    )?;
    zip.start_file("saves/cambiado.dat", opts)?;
    zip.write_all(b"nuevo")?;
    zip.finish()?;

    let dir = tmp.path().join("perfiles");
    let mut store = ProfileStore::open(&dir)?.value;
    let old = import_tesselprofile_safe(&dir, &bundle, &mut store, None)?;
    assert_eq!(old.id, "host--p1-");
    save(&dir, &old, "sin-cambios.dat", b"local")?;
    import_tesselprofile_safe(&dir, &bundle, &mut store, Some(ImportChoice::Replace))?;
    let saves = dir.join("host--p1-/saves");
    assert_eq!(fs::read(saves.join("cambiado.dat"))?, b"nuevo");
    assert_eq!(fs::read(saves.join("sin-cambios.dat"))?, b"local");
    Ok(())
}

#[test]
fn importar_un_id_existente_exige_elegir_y_agregar_no_toca_el_original() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (source, out) = (tmp.path().join("origen"), tmp.path().join("p.tesselprofile"));
    let dir = tmp.path().join("destino");
    let profile = PlayerProfile::new("Local", 1);
    save(&source, &profile, "slot", b"importada")?;
    export_tesselprofile(&source, &profile, &out)?;
    let local = save(&dir, &profile, "slot", b"local")?;

    // La carpeta existe aunque falte en el índice: también es un conflicto.
    for listed in [false, true] {
        let mut store = ProfileStore { profiles: vec![PlayerProfile::new("Otro", 2)] };
        if listed {
            store.upsert(profile.clone());
        }
        store.save(&dir)?;
        let before = store.profiles.clone();
        let error = import_tesselprofile_safe(&dir, &out, &mut store, None).unwrap_err();
        let conflict = error.downcast_ref::<ProfileConflict>().expect("conflicto");
        assert_eq!(conflict.id, profile.id);
        assert_eq!(conflict.local_nickname.is_some(), listed);
        assert_eq!(store.profiles, before);
        assert_eq!(ProfileStore::load(&dir)?.profiles, before);
        assert_eq!(fs::read(&local)?, b"local");
        assert!(list_rollbacks(&dir, &profile.id)?.is_empty());

        let added =
            import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::AddAsNew))?;
        assert_ne!(added.id, profile.id);
        assert_eq!(fs::read(&local)?, b"local");
        assert_eq!(fs::read(dir.join(&added.id).join("saves/slot"))?, b"importada");
        assert_eq!(store.profiles.len(), before.len() + 1);
    }
    Ok(())
}

#[test]
fn los_perfiles_iniciales_tienen_id_aleatorio_y_estable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    let first = ProfileStore::open(&a)?.value;
    assert_eq!(first.profiles.len(), 2);
    assert_eq!(ProfileStore::open(&a)?.value.profiles, first.profiles);
    assert_ne!(ProfileStore::open(&b)?.value.profiles[0].id, first.profiles[0].id);
    Ok(())
}

#[test]
fn restaurar_devuelve_las_partidas_y_tambien_se_puede_deshacer() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (source, out) = (tmp.path().join("origen"), tmp.path().join("p.tesselprofile"));
    let dir = tmp.path().join("destino");
    let profile = PlayerProfile::new("Local", 1);
    save(&source, &profile, "slot", b"importada")?;
    save(&source, &profile, "extra", b"solo en el paquete")?;
    export_tesselprofile(&source, &profile, &out)?;
    // Muy repetitiva y mayor que el tope de importación: el respaldo propio debe servir igual.
    let original = vec![0u8; 17 * MIB];
    let slot = save(&dir, &profile, "slot", &original)?;
    let extra = slot.with_file_name("extra");
    let mut store = ProfileStore { profiles: vec![profile.clone()] };
    store.save(&dir)?;
    import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::Replace))?;
    assert_eq!(fs::read(&slot)?, b"importada");

    let backup = latest_name(&dir, &profile.id)?;
    assert_eq!(restore_rollback(&dir, &profile.id, &backup, &store)?, 1);
    assert!(fs::read(&slot)? == original);
    assert!(!extra.exists());
    assert_eq!(list_rollbacks(&dir, &profile.id)?.len(), 2);

    let undo = latest_name(&dir, &profile.id)?;
    assert_ne!(undo, backup);
    assert_eq!(restore_rollback(&dir, &profile.id, &undo, &store)?, 2);
    assert_eq!(fs::read(&slot)?, b"importada");
    assert!(extra.exists());
    Ok(())
}

#[test]
fn lista_y_restaura_el_respaldo_sin_sufijo() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    let slot = save(tmp.path(), &profile, "slot", b"antes")?;
    let store = ProfileStore { profiles: vec![profile.clone()] };
    store.save(tmp.path())?;
    let pdir = tmp.path().join(&profile.id);
    let backup = tessel_core::delta_sync::create_rollback_snapshot(&pdir)?.unwrap();
    let old = "rollback_123.zip";
    fs::rename(backup, pdir.join(old))?;
    fs::write(&slot, b"ahora")?;
    assert_eq!(latest_name(tmp.path(), &profile.id)?, old);
    assert_eq!(tessel_core::profiles::rollback_time(&pdir.join(old)), Some(123));
    for bad in ["rollback_+1.zip", "rollback_.zip", "rollback_1_.zip", "rollback_1_2_x.zip", "../rollback_123.zip"] {
        let error = restore_rollback(tmp.path(), &profile.id, bad, &store).unwrap_err();
        assert!(matches!(error.downcast_ref(), Some(tessel_core::profiles::ProfileError::InvalidBackupName)));
    }
    restore_rollback(tmp.path(), &profile.id, old, &store)?;
    assert_eq!(fs::read(slot)?, b"antes");
    assert!(latest_name(tmp.path(), &profile.id)?.contains("_1_"));
    Ok(())
}

#[test]
fn el_orden_sobrevive_a_empates_y_al_retroceso_del_reloj() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    save(tmp.path(), &profile, "slot", b"datos")?;
    let pdir = tmp.path().join(&profile.id);
    let names = [
        "rollback_9999999999_8_0000000000000000.zip",
        "rollback_9999999999_7_ffffffffffffffff.zip",
        "rollback_9999999999_abcdef0123456789.zip",
    ];
    for name in names {
        File::create(pdir.join(name))?.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))?;
    }
    let newest = tessel_core::delta_sync::create_rollback_snapshot(&pdir)?.unwrap();
    assert!(newest.file_name().unwrap().to_str().unwrap().contains("_9_"));
    let pdir = pdir.canonicalize()?;
    let mut expected = vec![newest.canonicalize()?];
    expected.extend(names.map(|name| pdir.join(name)));
    assert_eq!(list_rollbacks(tmp.path(), &profile.id)?, expected);
    Ok(())
}

#[test]
fn restaurar_sin_partidas_tambien_se_puede_deshacer() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    let slot = save(tmp.path(), &profile, "slot", b"anterior")?;
    let store = ProfileStore { profiles: vec![profile.clone()] };
    store.save(tmp.path())?;
    let pdir = tmp.path().join(&profile.id);
    tessel_core::delta_sync::create_rollback_snapshot(&pdir)?;
    let backup = latest_name(tmp.path(), &profile.id)?;
    fs::remove_file(&slot)?;

    assert_eq!(restore_rollback(tmp.path(), &profile.id, &backup, &store)?, 1);
    assert_eq!(fs::read(&slot)?, b"anterior");
    let undo = list_rollbacks(tmp.path(), &profile.id)?
        .into_iter()
        .filter_map(|p| Some(p.file_name()?.to_str()?.to_owned()))
        .find(|name| *name != backup)
        .expect("respaldo del estado vacío");
    assert_eq!(restore_rollback(tmp.path(), &profile.id, &undo, &store)?, 0);
    assert!(pdir.join("saves").is_dir() && !slot.exists());
    Ok(())
}

#[test]
fn un_paquete_al_que_le_faltan_partidas_no_crea_un_perfil_incompleto() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("origen");
    let profile = PlayerProfile::new("Local", 1);
    save(&source, &profile, "cambiado", b"nuevo")?;
    save(&source, &profile, "sin-cambios", b"igual")?;
    let full = tmp.path().join("completo.tesselprofile");
    export_tesselprofile(&source, &profile, &full)?;
    // Como los paquetes antiguos: la lista completa, pero solo lo que cambió.
    let partial = tmp.path().join("parcial.tesselprofile");
    let mut from = zip::ZipArchive::new(File::open(&full)?)?;
    let mut to = zip::ZipWriter::new(File::create(&partial)?);
    for i in 0..from.len() {
        let entry = from.by_index(i)?;
        if entry.name()? != "saves/sin-cambios" {
            to.raw_copy_file(entry)?;
        }
    }
    to.finish()?;

    let dir = tmp.path().join("destino");
    let mut store = ProfileStore::open(&dir)?.value;
    let before = store.profiles.clone();
    let error = import_tesselprofile_safe(&dir, &partial, &mut store, None).unwrap_err();
    assert!(error.to_string().contains("sin-cambios"), "{error}");
    assert_eq!(store.profiles, before);
    assert!(!dir.join(&profile.id).exists());

    let local = save(&dir, &profile, "sin-cambios", b"igual")?;
    let add = Some(ImportChoice::AddAsNew);
    assert!(import_tesselprofile_safe(&dir, &partial, &mut store, add).is_err());
    import_tesselprofile_safe(&dir, &partial, &mut store, Some(ImportChoice::Replace))?;
    assert_eq!(fs::read(&local)?, b"igual");
    assert_eq!(fs::read(local.with_file_name("cambiado"))?, b"nuevo");
    Ok(())
}

#[test]
fn un_respaldo_danado_o_ajeno_no_cambia_nada() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    let slot = save(tmp.path(), &profile, "slot", b"actual")?;
    let store = ProfileStore { profiles: vec![profile.clone()] };
    store.save(tmp.path())?;
    let name = "rollback_1_0123456789abcdef.zip";
    fs::write(tmp.path().join(&profile.id).join(name), b"no es un zip")?;
    fs::write(tmp.path().join("rollback_2_0123456789abcdef.zip"), b"otro")?;
    for name in [name, "../rollback_2_0123456789abcdef.zip", "rollback_3_0123456789abcdef.zip"] {
        assert!(restore_rollback(tmp.path(), &profile.id, name, &store).is_err());
        assert_eq!(fs::read(&slot)?, b"actual");
    }
    assert_eq!(list_rollbacks(tmp.path(), &profile.id)?.len(), 1);
    Ok(())
}

#[test]
fn un_indice_danado_se_aparta_y_las_partidas_siguen_accesibles() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let profile = PlayerProfile::new("Local", 1);
    let slot = save(tmp.path(), &profile, "slot", b"partida")?;
    fs::write(tmp.path().join("profiles.toml"), b"incompleto = [")?;
    let loaded = ProfileStore::open(tmp.path())?;
    assert!(loaded.warning.is_some());
    assert!(loaded.value.profiles.iter().any(|p| p.id == profile.id));
    assert_eq!(fs::read(slot)?, b"partida");
    let mut aside = Vec::new();
    for entry in fs::read_dir(tmp.path())? {
        let path = entry?.path();
        if path.to_string_lossy().contains("profiles.toml.danado-") {
            aside.push(fs::read(path)?);
        }
    }
    assert_eq!(aside, [b"incompleto = ["]);
    let again = ProfileStore::open(tmp.path())?;
    assert!(again.warning.is_none());
    assert_eq!(again.value.profiles, loaded.value.profiles);
    Ok(())
}

#[test]
fn un_paquete_enorme_o_que_no_es_archivo_se_rechaza_sin_leerlo_entero() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let (dir, big) = (tmp.path().join("destino"), tmp.path().join("grande.tesselprofile"));
    fs::File::create(&big)?.set_len(8 << 30)?;
    for bundle in [big.as_path(), tmp.path()] {
        let mut store = ProfileStore::default();
        assert!(import_tesselprofile_safe(&dir, bundle, &mut store, None).is_err());
        assert!(!dir.exists());
    }
    Ok(())
}
