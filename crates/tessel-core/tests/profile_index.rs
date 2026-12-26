//! Teso, mapeo, perfil del usuario y copias conservadas, siempre en carpetas temporales.
use anyhow::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tessel_core::profile_migration::open_profiles;
use tessel_core::profiles::{
    ImportChoice, PlayerProfile, ProfileConflict, ProfileStore, count_saves, export_tesselprofile,
    export_tesselprofile_new, import_tesselprofile_confirmed, import_tesselprofile_safe, list_rollbacks, restore_rollback, rollback_time,
};

const INDEX: &str = "profiles.toml";
const OLD_PROFILE: &str = "id = \"ana\"\nnickname = \"Ana\"\navatar_rgb = [0, 113, 227]\n\
    steam_id = 7\npreferred_controller = \"Xbox\"\nswap_nintendo_abxy = true\n";

fn remaps(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn write_index(dir: &Path, text: &str) -> Result<()> {
    fs::create_dir_all(dir)?;
    Ok(fs::write(dir.join(INDEX), text)?)
}

fn index(dir: &Path) -> Result<toml::Table> {
    Ok(toml::from_str(&fs::read_to_string(dir.join(INDEX))?)?)
}

#[test]
fn lo_que_escriba_una_version_mas_nueva_se_conserva() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    let newer = format!(
        "formato = 9\nactivo = \"ana\"\n[salas]\nultima = 2026-01-02T03:04:05Z\n[[profiles]]\n{OLD_PROFILE}foto = \"x.png\"\n\
         [profiles.mapeo]\nmodo = \"doble\"\n[profiles.mapeo.pad]\nA = \"Saltar\"\nB = {{ macro = [1, 2] }}\n"
    );
    write_index(&dir, &newer)?;
    let mut expected = index(&dir)?;
    // Sin cambios no se reescribe nada.
    ProfileStore::edit(&dir, |_| Ok(()))?;
    assert_eq!(fs::read_to_string(dir.join(INDEX))?, newer);

    let (saved, _) = ProfileStore::edit(&dir, |index| {
        assert_eq!(index.store.profiles[0].remaps("pad"), remaps(&[("A", "Saltar")]));
        index.store.profiles[0].set_remaps("pad", &remaps(&[("X", "Correr")]))
    })?;
    assert_eq!(saved.active.as_deref(), Some("ana"));
    let pad = &mut expected["profiles"][0]["mapeo"]["pad"].as_table_mut().unwrap();
    pad.remove("A");
    pad.insert("X".into(), "Correr".into());
    assert_eq!(index(&dir)?, expected);

    // Guardar, importar y restaurar tampoco pierden las claves del índice.
    let mut store = ProfileStore::load(&dir)?;
    store.save(&dir)?;
    let out = tmp.path().join("ana.tesselprofile");
    fs::create_dir_all(dir.join("ana/saves"))?;
    fs::write(dir.join("ana/saves/slot"), b"uno")?;
    export_tesselprofile(&dir, &store.profiles[0], &out)?;
    import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::Replace))?;
    let backup = list_rollbacks(&dir, "ana")?.remove(0);
    assert!(rollback_time(&backup).is_some());
    restore_rollback(&dir, "ana", backup.file_name().unwrap().to_str().unwrap(), &store)?;
    assert_eq!(index(&dir)?, expected);
    Ok(())
}

#[test]
fn un_mapeo_o_un_teso_con_otra_forma_no_danan_el_perfil() -> Result<()> {
    for extra in ["mapeo = \"nuevo\"", "mapeo = { pad = [1] }", "teso = { v = 2 }", "activo = 3"] {
        let tmp = tempfile::tempdir()?;
        write_index(tmp.path(), &format!("activo = 7\n[[profiles]]\n{OLD_PROFILE}{extra}\n"))?;
        let opened = open_profiles(tmp.path(), None)?;
        assert!(opened.notices.is_empty(), "{:?}", opened.notices);
        let before = fs::read(tmp.path().join(INDEX))?;
        let index = ProfileStore::load_index(tmp.path())?;
        // El identificador no se entiende, pero ya se había elegido uno.
        assert_eq!(index.active.as_deref(), Some(""));
        let ana = index.active_profile().unwrap();
        assert!(ana.nickname == "Ana" && ana.remaps("pad").is_empty() && ana.teso().is_none());
        if extra.starts_with("mapeo") {
            let failed = ProfileStore::edit(tmp.path(), |index| {
                index.store.profiles[0].set_remaps("pad", &remaps(&[("A", "Saltar")]))
            });
            assert!(failed.unwrap_err().to_string().contains("versión más nueva"));
            assert_eq!(fs::read(tmp.path().join(INDEX))?, before);
        }
    }
    Ok(())
}

#[test]
fn un_teso_que_no_se_entiende_se_aparta_al_poner_otro() {
    let mut ana = PlayerProfile::new("Ana", 0);
    let readable = |code: &str| code.starts_with("TESO");
    assert!(!ana.set_teso("TESO-1", readable));
    assert!(!ana.set_teso("TESO-2", readable));
    ana.extra.insert("teso".into(), "FUTURO-3".into());
    assert!(ana.set_teso("TESO-4", readable));
    ana.extra.insert("teso".into(), 5.into());
    assert!(ana.set_teso("TESO-6", readable));
    assert_eq!(ana.teso(), Some("TESO-6"));
    assert_eq!(ana.extra["teso_anterior_1"].as_str(), Some("FUTURO-3"));
    assert_eq!(ana.extra["teso_anterior_2"].as_integer(), Some(5));
}

#[test]
fn un_cambio_invalido_no_escribe_nada_y_uno_valido_respeta_al_de_otra_ventana() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let first = open_profiles(tmp.path(), None)?.store;
    let id = first.profiles[0].id.clone();
    let before = fs::read(tmp.path().join(INDEX))?;
    let mut rejected = vec![ProfileStore::edit(tmp.path(), |index| {
        index.store.profiles.clear();
        Ok(())
    })];
    let long = "é".repeat(49);
    for bad in ["", "   ", "a\nb", long.as_str()] {
        rejected.push(ProfileStore::edit(tmp.path(), |index| {
            index.store.profiles[0].nickname = bad.to_owned();
            Ok(())
        }));
    }
    rejected.push(ProfileStore::edit(tmp.path(), |index| {
        let copy = index.store.profiles[0].clone();
        index.store.profiles.push(copy);
        Ok(())
    }));
    rejected.push(ProfileStore::edit(tmp.path(), |index| {
        index.store.profiles[0].extra.insert("nota".into(), "x".repeat(70_000).into());
        Ok(())
    }));
    assert!(rejected.iter().all(Result::is_err));
    assert_eq!(fs::read(tmp.path().join(INDEX))?, before);

    // Otra ventana agregó un perfil: cambiar el nombre del primero no lo borra.
    ProfileStore::edit(tmp.path(), |index| {
        index.store.profiles.push(PlayerProfile::new("De otra ventana", 3));
        Ok(())
    })?;
    // 96 bytes justos, con acentos, sí caben.
    let name = "é".repeat(48);
    let (index, _) = ProfileStore::edit(tmp.path(), |index| {
        index.active = Some(id.clone());
        index.store.profiles[0].nickname = name.clone();
        Ok(())
    })?;
    assert_eq!(index.store.profiles.len(), 3);
    assert_eq!(ProfileStore::load_index(tmp.path())?.active_profile().unwrap().nickname, name);
    Ok(())
}

#[test]
fn un_indice_danado_o_borrado_no_se_reemplaza_al_editar_ni_al_guardar() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let store = open_profiles(tmp.path(), None)?.store;
    write_index(tmp.path(), "profiles = [")?;
    assert!(ProfileStore::edit(tmp.path(), |_| Ok(())).is_err());
    assert!(store.save(tmp.path()).is_err());
    assert_eq!(fs::read_to_string(tmp.path().join(INDEX))?, "profiles = [");
    fs::remove_file(tmp.path().join(INDEX))?;
    assert!(ProfileStore::edit(tmp.path(), |_| Ok(())).is_err());
    assert!(!tmp.path().join(INDEX).exists());
    Ok(())
}

#[test]
fn reemplazar_con_un_paquete_anterior_conserva_el_teso_y_el_mapeo() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    let old: PlayerProfile = toml::from_str(OLD_PROFILE)?;
    assert!(old.extra.is_empty());
    let out = tmp.path().join("viejo.tesselprofile");
    let origin = tmp.path().join("origen");
    fs::create_dir_all(origin.join("ana/saves"))?;
    fs::write(origin.join("ana/saves/slot"), b"nuevo")?;
    export_tesselprofile(&origin, &old, &out)?;

    let mut local = PlayerProfile { nickname: "Ana de aquí".into(), ..old.clone() };
    local.set_teso("TESO-A", |_| true);
    local.set_remaps("pad", &remaps(&[("A", "Saltar")]))?;
    let mut store = ProfileStore { profiles: vec![local.clone()] };
    store.save(&dir)?;

    let error = import_tesselprofile_safe(&dir, &out, &mut store, None).unwrap_err();
    let conflict = error.downcast_ref::<ProfileConflict>().unwrap();
    assert_eq!((&conflict.bundle_profile, conflict.bundle_saves), (&old, 1));

    let replaced = import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::Replace))?;
    assert_eq!(replaced, PlayerProfile { nickname: "Ana".into(), ..local });
    assert_eq!(ProfileStore::load(&dir)?.profiles, [replaced]);
    assert_eq!(count_saves(&dir, "ana")?, 1);
    assert_eq!(count_saves(&dir, "nadie")?, 0);
    assert!(count_saves(&dir, "../ana").is_err());
    Ok(())
}

/// Una importación terminada como la deja el motor, todavía sin partidas.
fn retired(root: &Path, nonce: char) -> Result<std::path::PathBuf> {
    let nonce = nonce.to_string().repeat(32);
    let copy = root.join(format!(".tessel-import-retired-{nonce}"));
    fs::create_dir(&copy)?;
    fs::write(copy.join("import-build-v1.owner"), format!(".tessel-import-build-{nonce}"))?;
    fs::write(
        copy.join("profile-import-v1.toml"),
        "id = \"ana\"\nhad_dir = true\nhad_saves = true\nhad_baseline = false\n",
    )?;
    fs::write(copy.join("expected-index"), "")?;
    Ok(copy)
}

#[test]
fn limpiar_solo_borra_las_copias_mostradas_y_ya_revisadas() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    assert!(ProfileStore::kept_copies(&dir)?.is_empty());
    let ana: PlayerProfile = toml::from_str(OLD_PROFILE)?;
    let mut store = ProfileStore { profiles: vec![ana.clone()] };
    store.save(&dir)?;
    fs::create_dir_all(dir.join("ana/saves"))?;
    fs::write(dir.join("ana/saves/slot"), b"uno")?;
    let out = tmp.path().join("ana.tesselprofile");
    export_tesselprofile(&dir, &ana, &out)?;
    import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::Replace))?;
    let first = ProfileStore::kept_copies(&dir)?;
    assert_eq!(first.len(), 1);

    // Una con el aviso todavía pendiente.
    let root = dir.canonicalize()?;
    let pending = retired(&root, 'a')?;
    fs::create_dir_all(pending.join("next/saves"))?;
    fs::write(pending.join("next/saves/slot"), b"del juego")?;
    fs::write(pending.join("recovered-saves-v1.notice"), "next")?;
    // Y otra cuyo aviso no se entiende: tampoco se ofrece.
    let odd = retired(&root, 'b')?;
    fs::write(odd.join("recovered-saves-v1.notice"), "../ana")?;
    assert_eq!(ProfileStore::kept_copies(&dir)?, first);
    fs::remove_dir_all(&odd)?;
    // Ni una carpeta de otra cosa que solo se llama parecido.
    let foreign = root.join(".tessel-import-retired-mia");
    fs::create_dir_all(foreign.join("saves"))?;
    fs::write(foreign.join("saves/slot"), b"ajeno")?;
    assert_eq!(ProfileStore::kept_copies(&dir)?, first);

    let everything = [first[0].clone(), pending.clone(), root.join("ana"), foreign.clone()];
    assert_eq!(ProfileStore::clean_kept_copies(&dir, &everything)?, 1);
    assert!(!first[0].exists() && pending.exists());
    assert_eq!(fs::read(foreign.join("saves/slot"))?, b"ajeno");
    assert_eq!(fs::read(dir.join("ana/saves/slot"))?, b"uno");

    let recovered = open_profiles(&dir, None)?.recovered;
    assert_eq!(recovered, [pending.join("next/saves")]);
    ProfileStore::dismiss_recovered_save(&dir, &recovered[0])?;
    // Ya revisada, sigue ahí hasta que se confirme la limpieza.
    assert!(recovered[0].exists() && open_profiles(&dir, None)?.recovered.is_empty());
    assert_eq!(ProfileStore::kept_copies(&dir)?, [pending]);
    Ok(())
}

/// Un paquete de `profile` con una partida, hecho en otra carpeta.
fn bundle(tmp: &Path, profile: &PlayerProfile) -> Result<std::path::PathBuf> {
    let origin = tempfile::tempdir_in(tmp)?;
    fs::create_dir_all(origin.path().join(&profile.id).join("saves"))?;
    fs::write(origin.path().join(&profile.id).join("saves/slot"), b"del paquete")?;
    let out = tmp.join(format!("{}.tesselprofile", profile.id));
    export_tesselprofile(origin.path(), profile, &out)?;
    Ok(out)
}

#[test]
fn un_paquete_con_nan_no_bloquea_las_importaciones_ni_las_restauraciones() -> Result<()> {
    for extra in ["x = nan", "x = -nan", "x = [1.5, nan]", "x = { y = [{ z = nan }] }", "teso = nan", "mapeo = { pad = { A = nan } }"] {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("perfiles");
        let mut store = open_profiles(&dir, None)?.store;
        let odd: PlayerProfile = toml::from_str(&format!("{OLD_PROFILE}{extra}\n"))?;
        assert_eq!(odd, odd.clone(), "{extra}");
        let odd_bundle = bundle(tmp.path(), &odd)?;
        import_tesselprofile_safe(&dir, &odd_bundle, &mut store, None)?;

        // Con ese perfil ya en el índice, todo lo demás sigue funcionando.
        let mut store = ProfileStore::load(&dir)?;
        let beto = PlayerProfile::new("Beto", 1);
        import_tesselprofile_safe(&dir, &bundle(tmp.path(), &beto)?, &mut store, None)?;
        let error = import_tesselprofile_safe(&dir, &odd_bundle, &mut store, None).unwrap_err();
        let shown = error.downcast::<ProfileConflict>()?;
        import_tesselprofile_confirmed(&dir, &odd_bundle, &mut store, ImportChoice::Replace, &shown)?;
        let backup = list_rollbacks(&dir, "ana")?.remove(0);
        let name = backup.file_name().unwrap().to_str().unwrap();
        assert_eq!(restore_rollback(&dir, "ana", name, &ProfileStore::load(&dir)?)?, 1, "{extra}");
        let before = fs::read(dir.join(INDEX))?;
        ProfileStore::edit(&dir, |_| Ok(()))?;
        assert_eq!(fs::read(dir.join(INDEX))?, before, "{extra}");
    }
    // Lo que de verdad es distinto se sigue notando.
    let with = |extra: &str| toml::from_str::<PlayerProfile>(&format!("{OLD_PROFILE}{extra}\n"));
    for (a, b) in [("x = nan", "x = 1.0"), ("x = nan", "y = nan"), ("x = [nan]", "x = [nan, nan]"), ("x = 1", "x = 1.0"), ("x = nan", "")] {
        assert_ne!(with(a)?, with(b)?);
        assert_ne!(with(b)?, with(a)?);
    }
    Ok(())
}

#[test]
fn un_paquete_muy_anidado_no_deja_el_indice_ilegible() -> Result<()> {
    use std::io::Write;
    let mut rejected = 0;
    let mut accepted = 0;
    for depth in 77..=84 {
        // Cada mitad cabe en el límite de lectura; juntas, en un solo título, puede que no.
        let half = |n: usize| vec!["a"; n].join(".");
        let keys = format!("[{}]
{} = 1", half(40), half(depth - 40));
        let arrays = format!("x = {}1{}", "[".repeat(depth), "]".repeat(depth));
        for extra in [keys, arrays] {
            let raw = format!("{OLD_PROFILE}{extra}
");
            // Lo que ni siquiera se lee como paquete ya se rechaza antes.
            if toml::from_str::<PlayerProfile>(&raw).is_err() {
                continue;
            }
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path().join("perfiles");
            let mut store = open_profiles(&dir, None)?.store;
            let before = fs::read(dir.join(INDEX))?;
            // A mano: exportar lo escribiría de otra forma.
            let out = tmp.path().join("ana.tesselprofile");
            let mut zip = zip::ZipWriter::new(fs::File::create(&out)?);
            zip.start_file("profile.toml", zip::write::SimpleFileOptions::default())?;
            zip.write_all(raw.as_bytes())?;
            zip.finish()?;
            match import_tesselprofile_safe(&dir, &out, &mut store, None) {
                Ok(_) => accepted += 1,
                Err(error) => {
                    rejected += 1;
                    assert!(error.to_string().contains("volver a leer"), "{error:#}");
                    assert_eq!(fs::read(dir.join(INDEX))?, before);
                    assert!(!dir.join("ana").exists());
                }
            }
            assert_eq!(ProfileStore::load(&dir)?.profiles, store.profiles);
        }
    }
    assert!(rejected > 0 && accepted > 0, "{rejected} {accepted}");
    Ok(())
}

#[test]
fn si_el_perfil_local_cambia_tras_la_pregunta_se_vuelve_a_preguntar() -> Result<()> {
    let ana: PlayerProfile = toml::from_str(OLD_PROFILE)?;
    let changes: [fn(&mut PlayerProfile); 8] = [
        |p| p.nickname = "Otra".into(),
        |p| p.avatar_rgb = [1, 2, 3],
        |p| p.steam_id = 8,
        |p| p.preferred_controller = "PlayStation".into(),
        |p| p.swap_nintendo_abxy = false,
        |p| assert!(!p.set_teso("TESO-B", |_| true)),
        |p| p.set_remaps("pad", &remaps(&[("A", "Saltar")])).unwrap(),
        |p| assert!(p.extra.insert("futuro".into(), 1.into()).is_none()),
    ];
    for (i, change) in changes.into_iter().enumerate() {
        for choice in [ImportChoice::Replace, ImportChoice::AddAsNew] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path().join("perfiles");
            let out = bundle(tmp.path(), &PlayerProfile { nickname: "Del archivo".into(), ..ana.clone() })?;
            let mut store = ProfileStore { profiles: vec![ana.clone()] };
            store.save(&dir)?;
            let error = import_tesselprofile_safe(&dir, &out, &mut store, None).unwrap_err();
            let shown = error.downcast::<ProfileConflict>()?;
            assert_eq!(shown.local_profile.as_ref(), Some(&ana));

            // Otra ventana lo cambia con la pregunta a la vista.
            ProfileStore::edit(&dir, |index| {
                change(&mut index.store.profiles[0]);
                Ok(())
            })?;
            let before = fs::read(dir.join(INDEX))?;
            let mut store = ProfileStore::load(&dir)?;
            let current = store.profiles[0].clone();
            assert_ne!(current, ana, "{i}");
            let error = import_tesselprofile_confirmed(&dir, &out, &mut store, choice, &shown).unwrap_err();
            let again = error.downcast::<ProfileConflict>()?;
            assert_eq!(again.local_profile, Some(current), "{i}");
            assert_eq!(fs::read(dir.join(INDEX))?, before, "{i}");
            // Sobre lo que se enseña ahora sí vale.
            import_tesselprofile_confirmed(&dir, &out, &mut store, choice, &again)?;
        }
    }
    Ok(())
}

#[test]
fn un_boton_con_algo_de_una_version_mas_nueva_no_se_pisa() -> Result<()> {
    for newer in ["{ macro = [1, 2] }", "[\"Saltar\", \"Correr\"]", "3", "true", "nan", "\"\"", "\"  \""] {
        let tmp = tempfile::tempdir()?;
        write_index(
            tmp.path(),
            &format!("[[profiles]]\n{OLD_PROFILE}[profiles.mapeo.pad]\nA = \"Saltar\"\nB = {newer}\n"),
        )?;
        let before = fs::read(tmp.path().join(INDEX))?;
        let set = |pairs: &[(&str, &str)]| {
            ProfileStore::edit(tmp.path(), |index| index.store.profiles[0].set_remaps("pad", &remaps(pairs)))
        };
        for pairs in [&[("B", "Correr")][..], &[("A", "Saltar"), ("B", "Correr")], &[("B", "Correr"), ("X", "Lanzar")]] {
            let error = set(pairs).unwrap_err();
            assert!(error.to_string().contains("versión más nueva"), "{newer}: {error:#}");
            assert_eq!(fs::read(tmp.path().join(INDEX))?, before, "{newer}");
        }
        // Los demás botones se cambian y ese sigue igual, también al quitarlos todos.
        let value = |dir: &Path| -> Result<String> { Ok(index(dir)?["profiles"][0]["mapeo"]["pad"]["B"].to_string()) };
        let original = value(tmp.path())?;
        let (saved, ()) = set(&[("X", "Correr")])?;
        assert_eq!(saved.store.profiles[0].remaps("pad"), remaps(&[("X", "Correr")]));
        assert_eq!(value(tmp.path())?, original);
        set(&[])?;
        assert_eq!(value(tmp.path())?, original);
    }
    Ok(())
}

/// Lo que queda al reemplazar un perfil que tiene `local` por un paquete que trae `incoming`.
fn replaced(local: &str, incoming: &str) -> Result<Result<toml::Table>> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    let with = |extra: &str| toml::from_str::<PlayerProfile>(&format!("{OLD_PROFILE}{extra}\n"));
    let mut store = ProfileStore { profiles: vec![with(local)?] };
    store.save(&dir)?;
    fs::create_dir_all(dir.join("ana/saves"))?;
    fs::write(dir.join("ana/saves/slot"), b"de esta PC")?;
    let before = fs::read(dir.join(INDEX))?;
    let out = bundle(tmp.path(), &with(incoming)?)?;
    Ok(match import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::Replace)) {
        Ok(profile) => {
            assert_eq!(ProfileStore::load(&dir)?.profiles, [profile.clone()]);
            assert_eq!(fs::read(dir.join("ana/saves/slot"))?, b"del paquete");
            Ok(profile.extra)
        }
        Err(error) => {
            assert_eq!(fs::read(dir.join(INDEX))?, before);
            assert_eq!(fs::read(dir.join("ana/saves/slot"))?, b"de esta PC");
            assert!(list_rollbacks(&dir, "ana")?.is_empty() && store.profiles == [with(local)?]);
            // Como nuevo sí entra, y el de aquí queda igual.
            import_tesselprofile_safe(&dir, &out, &mut store, Some(ImportChoice::AddAsNew))?;
            assert_eq!(store.profiles[0], with(local)?);
            Err(error)
        }
    })
}

#[test]
fn reemplazar_conserva_lo_que_el_paquete_no_trae_a_cualquier_profundidad() -> Result<()> {
    for (local, incoming, expected) in [
        // Dispositivos y datos junto a ellos.
        (
            "[mapeo]\nmodo = \"doble\"\n[mapeo.keyboard]\nW = \"Subir\"\n[mapeo.volante]\nL = \"Girar\"",
            "[mapeo.pad]\nA = \"Correr\"",
            "[mapeo]\nmodo = \"doble\"\n[mapeo.pad]\nA = \"Correr\"\n[mapeo.keyboard]\nW = \"Subir\"\n[mapeo.volante]\nL = \"Girar\"",
        ),
        // Del mismo dispositivo valen los botones del paquete, sin perder lo que no se entiende.
        (
            "[mapeo.pad]\nA = \"Saltar\"\nX = \"Lanzar\"\nB = { macro = [1, 2] }\nY = \"\"",
            "[mapeo.pad]\nA = \"Correr\"",
            "[mapeo.pad]\nA = \"Correr\"\nB = { macro = [1, 2] }\nY = \"\"",
        ),
        ("mapeo = { pad = { A = \"Saltar\" } }", "mapeo = { pad = {} }", "mapeo = { pad = {} }"),
        // Un botón que aquí se entiende y en el paquete es más nuevo.
        (
            "mapeo = { pad = { A = \"Saltar\" } }",
            "mapeo = { pad = { A = { macro = [1] } } }",
            "mapeo = { pad = { A = { macro = [1] } } }",
        ),
        // Datos nuevos fuera del mapeo.
        (
            "sala = { a = { b = 1, c = [nan] }, d = 2 }",
            "sala = { a = { b = 1, e = 3 } }\nfoto = \"x\"",
            "sala = { a = { b = 1, c = [nan], e = 3 }, d = 2 }\nfoto = \"x\"",
        ),
        ("teso = \"TESO-A\"", "teso = \"TESO-B\"", "teso = \"TESO-B\""),
        ("teso = \"TESO-A\"", "", "teso = \"TESO-A\""),
        ("mapeo = \"nuevo\"\nteso = 5", "", "mapeo = \"nuevo\"\nteso = 5"),
        ("mapeo = \"nuevo\"\nteso = 5", "mapeo = \"nuevo\"\nteso = 5", "mapeo = \"nuevo\"\nteso = 5"),
    ] {
        let expected = toml::from_str::<PlayerProfile>(&format!("{OLD_PROFILE}{expected}\n"))?;
        let result = PlayerProfile { extra: replaced(local, incoming)??, ..expected.clone() };
        assert_eq!(result, expected, "{local}");
    }
    Ok(())
}

#[test]
fn reemplazar_no_borra_datos_de_una_version_mas_nueva() -> Result<()> {
    for (local, incoming) in [
        ("mapeo = { pad = { B = { macro = [1] } } }", "mapeo = { pad = { B = \"Saltar\" } }"),
        ("mapeo = { pad = { B = { macro = [1] } } }", "mapeo = { pad = { B = { macro = [2] } } }"),
        ("mapeo = { pad = { B = \"\" } }", "mapeo = { pad = { B = \"Saltar\" } }"),
        ("mapeo = { pad = [1] }", "mapeo = { pad = { A = \"Saltar\" } }"),
        ("mapeo = { pad = { A = \"Saltar\" } }", "mapeo = { pad = [1] }"),
        ("mapeo = { modo = \"doble\" }", "mapeo = { modo = \"simple\" }"),
        ("mapeo = \"nuevo\"", "mapeo = { pad = { A = \"Saltar\" } }"),
        ("mapeo = { pad = { A = \"Saltar\" } }", "mapeo = \"nuevo\""),
        ("teso = { v = 2 }", "teso = \"TESO-A\""),
        ("macros = [{ a = 1, futuro = 2 }]", "macros = [{ a = 1 }]"),
        ("sala = { a = { b = 1 } }", "sala = { a = { b = 2 } }"),
    ] {
        let error = replaced(local, incoming)?.unwrap_err();
        assert!(error.to_string().contains("versión más nueva"), "{local}: {error:#}");
    }
    Ok(())
}

#[test]
fn un_paquete_que_deja_el_perfil_demasiado_grande_no_se_importa() -> Result<()> {
    // Cada parte cabe en el límite de 64 KiB; las dos juntas solo si son pequeñas.
    let part = |key: &str, size: usize| format!("{key} = \"{}\"", "x".repeat(size));
    assert!(replaced(&part("a", 30_000), &part("b", 30_000))?.is_ok());
    let error = replaced(&part("a", 40_000), &part("b", 40_000))?.unwrap_err();
    assert!(error.to_string().contains("demasiado grandes"), "{error:#}");

    // Uno nuevo que solo cabe mientras está escrito en una línea: después no se podría exportar.
    use std::io::Write;
    let raw = format!("{OLD_PROFILE}x = [{}]\n", vec!["1"; 30_000].join(","));
    assert!(raw.len() < 64 * 1024);
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    let mut store = open_profiles(&dir, None)?.store;
    let before = fs::read(dir.join(INDEX))?;
    let out = tmp.path().join("ana.tesselprofile");
    let mut zip = zip::ZipWriter::new(fs::File::create(&out)?);
    zip.start_file("profile.toml", zip::write::SimpleFileOptions::default())?;
    zip.write_all(raw.as_bytes())?;
    zip.finish()?;
    let error = import_tesselprofile_safe(&dir, &out, &mut store, None).unwrap_err();
    assert!(error.to_string().contains("demasiado grandes"), "{error:#}");
    assert!(fs::read(dir.join(INDEX))? == before && !dir.join("ana").exists());
    Ok(())
}

/// Enlace a una carpeta. En Windows, una unión: no pide permisos especiales.
fn link_dir(target: &Path, link: &Path) -> Result<()> {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)?;
    #[cfg(windows)]
    {
        // `mklink` toma una `/` por el comienzo de una opción.
        let link: std::path::PathBuf = link.components().collect();
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).args([link.as_path(), target]).output()?;
        anyhow::ensure!(made.status.success(), "{made:?}");
    }
    Ok(())
}

#[test]
fn exportar_no_sigue_enlaces_a_partidas_de_otro_sitio() -> Result<()> {
    let ana: PlayerProfile = toml::from_str(OLD_PROFILE)?;
    for linked in ["ana", "ana/saves", "ana/saves/dentro"] {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("perfiles");
        let outside = tmp.path().join("ajeno");
        fs::create_dir_all(outside.join("saves"))?;
        fs::write(outside.join("saves/slot"), b"de otro sitio")?;
        fs::create_dir_all(dir.join(linked).parent().unwrap())?;
        link_dir(&outside, &dir.join(linked))?;
        let out = tmp.path().join("ana.tesselprofile");
        assert!(export_tesselprofile(&dir, &ana, &out).is_err(), "{linked}");
        assert!(export_tesselprofile_new(&dir, &ana, &out).is_err(), "{linked}");
        assert!(!out.exists(), "{linked}");
        assert_eq!(fs::read(outside.join("saves/slot"))?, b"de otro sitio");
    }
    // Sin partidas, o sin carpeta de perfiles todavía, el perfil se exporta igual.
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("perfiles");
    let out = tmp.path().join("ana.tesselprofile");
    assert_eq!(export_tesselprofile(&dir, &ana, &out)?, 0);
    assert!(!dir.exists());
    fs::create_dir(&dir)?;
    assert_eq!(export_tesselprofile(&dir, &ana, &out)?, 0);
    // La carpeta de perfiles sí puede estar en otro disco mediante un enlace.
    fs::create_dir_all(dir.join("ana/saves"))?;
    fs::write(dir.join("ana/saves/slot"), b"suya")?;
    let moved = tmp.path().join("enlace");
    link_dir(&dir, &moved)?;
    assert_eq!(export_tesselprofile(&moved, &ana, &out)?, 1);
    Ok(())
}
