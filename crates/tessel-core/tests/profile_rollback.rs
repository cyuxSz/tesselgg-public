use anyhow::Result;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tessel_core::profiles::{
    PlayerProfile, ProfileStore, export_tesselprofile_delta, import_tesselprofile_safe,
};
use zip::ZipArchive;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!(
            "tessel-profile-test-{:032x}",
            rand::random::<u128>()
        ));
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }

    fn bundle(&self, profile: &PlayerProfile) -> Result<PathBuf> {
        let source = self.0.join("source");
        let saves = source.join(&profile.id).join("saves");
        fs::create_dir_all(&saves)?;
        fs::write(saves.join("slot.dat"), b"incoming save")?;
        let out = self.0.join("import.tesselprofile");
        assert_eq!(export_tesselprofile_delta(&source, profile, &out)?, 1);
        Ok(out)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rollbacks(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut snapshots = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with("rollback_") && s.ends_with(".zip"))
        {
            snapshots.push(path);
        }
    }
    Ok(snapshots)
}

#[test]
fn imports_new_profile_then_backs_up_existing_bytes_before_replacing_them() -> Result<()> {
    let fixture = Fixture::new()?;
    let incoming = PlayerProfile::new("Host (P1)", 1);
    assert_eq!(incoming.id, "host--p1-");
    let bundle = fixture.bundle(&incoming)?;
    let dir = fixture.0.join("destination");
    let local = dir.join(&incoming.id);
    let mut store = ProfileStore::default();
    import_tesselprofile_safe(&dir, &bundle, &mut store)?;
    assert!(rollbacks(&local)?.is_empty());
    let slot = local.join("saves/slot.dat");
    fs::write(&slot, b"previous save")?;

    import_tesselprofile_safe(&dir, &bundle, &mut store)?;
    let snapshots = rollbacks(&local)?;
    assert_eq!(snapshots.len(), 1);
    let mut zip = ZipArchive::new(File::open(&snapshots[0])?)?;
    let mut backed_up = Vec::new();
    zip.by_name("saves/slot.dat")?.read_to_end(&mut backed_up)?;
    assert_eq!(backed_up, b"previous save");
    assert_eq!(fs::read(&slot)?, b"incoming save");
    drop(zip);
    let previous_snapshot = fs::read(&snapshots[0])?;
    fs::write(&slot, b"another save")?;
    import_tesselprofile_safe(&dir, &bundle, &mut store)?;
    assert_eq!(rollbacks(&local)?.len(), 2);
    assert_eq!(fs::read(&snapshots[0])?, previous_snapshot);
    assert_eq!(fs::read(slot)?, b"incoming save");
    assert_eq!(ProfileStore::load(&dir).profiles, vec![incoming]);
    Ok(())
}

#[test]
fn highly_repetitive_saves_survive_export_and_import() -> Result<()> {
    let fixture = Fixture::new()?;
    let profile = PlayerProfile::new("Local", 1);
    let source = fixture.0.join("source");
    let saves = source.join(&profile.id).join("saves");
    fs::create_dir_all(&saves)?;
    let zeros = vec![0u8; 64 * 1024];
    let text = b"a normal save compresses a little, a little, a little".repeat(4);
    fs::write(saves.join("zeros.dat"), &zeros)?;
    fs::write(saves.join("text.dat"), &text)?;
    let bundle = fixture.0.join("export.tesselprofile");
    assert_eq!(export_tesselprofile_delta(&source, &profile, &bundle)?, 2);
    let mut zip = ZipArchive::new(File::open(&bundle)?)?;
    assert_eq!(
        zip.by_name("saves/text.dat")?.compression(),
        zip::CompressionMethod::Deflated
    );

    let dir = fixture.0.join("destination");
    import_tesselprofile_safe(&dir, &bundle, &mut ProfileStore::default())?;
    let imported = dir.join(&profile.id).join("saves");
    assert_eq!(fs::read(imported.join("zeros.dat"))?, zeros);
    assert_eq!(fs::read(imported.join("text.dat"))?, text);
    Ok(())
}

#[test]
fn a_damaged_save_directory_reports_backup_failure_before_extraction() -> Result<()> {
    let fixture = Fixture::new()?;
    let incoming = PlayerProfile::new("Local", 1);
    let bundle = fixture.bundle(&incoming)?;
    let dir = fixture.0.join("destination");
    let local = dir.join(&incoming.id);
    fs::create_dir_all(&local)?;
    fs::write(local.join("saves"), b"damaged layout, preserve me")?;
    let mut store = ProfileStore::default();

    let error = import_tesselprofile_safe(&dir, &bundle, &mut store).unwrap_err();
    assert!(error.to_string().contains("respaldo"), "{error:#}");
    assert_eq!(
        fs::read(local.join("saves"))?,
        b"damaged layout, preserve me"
    );
    assert!(store.profiles.is_empty());
    assert!(!dir.join("profiles.toml").exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn an_unreadable_sibling_save_aborts_before_overwriting_an_unlocked_slot() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    let fixture = Fixture::new()?;
    let original = PlayerProfile::new("Local", 1);
    let mut incoming = original.clone();
    incoming.nickname = "Changed".into();
    let bundle = fixture.bundle(&incoming)?;
    let dir = fixture.0.join("destination");
    let other = PlayerProfile::new("Other", 2);
    let mut store = ProfileStore {
        profiles: vec![original.clone(), other.clone()],
    };
    store.save(&dir)?;
    let stored = fs::read(dir.join("profiles.toml"))?;
    let local = dir.join(&original.id);
    let saves = local.join("saves");
    let other_saves = dir.join(&other.id).join("saves");
    fs::create_dir_all(&saves)?;
    fs::create_dir_all(&other_saves)?;
    fs::write(saves.join("slot.dat"), b"local progress")?;
    fs::write(other_saves.join("slot.dat"), b"another profile")?;
    fs::write(
        local.join("last_synced_manifest.toml"),
        b"existing baseline",
    )?;
    let locked = saves.join("other-slot.dat");
    fs::write(&locked, b"busy slot")?;
    let guard = File::options().read(true).share_mode(0).open(&locked)?;

    let result = import_tesselprofile_safe(&dir, &bundle, &mut store);
    drop(guard);
    assert!(result.is_err(), "import continued without a rollback");
    assert_eq!(fs::read(saves.join("slot.dat"))?, b"local progress");
    assert_eq!(fs::read(locked)?, b"busy slot");
    assert_eq!(fs::read(other_saves.join("slot.dat"))?, b"another profile");
    assert_eq!(
        fs::read(local.join("last_synced_manifest.toml"))?,
        b"existing baseline"
    );
    assert_eq!(store.profiles, vec![original, other]);
    assert_eq!(fs::read(dir.join("profiles.toml"))?, stored);
    Ok(())
}

#[test]
fn rejects_invalid_profile_ids_without_creating_profile_storage() -> Result<()> {
    for id in ["", "not_a_slug", "Uppercase", "with space", "é"] {
        assert_invalid_profile_id(id)?;
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn rejects_names_reserved_by_windows() -> Result<()> {
    for id in ["con", "nul", "com1", "lpt9"] {
        assert_invalid_profile_id(id)?;
    }
    Ok(())
}

fn assert_invalid_profile_id(id: &str) -> Result<()> {
    let fixture = Fixture::new()?;
    let mut incoming = PlayerProfile::new("Synthetic", 1);
    incoming.id = id.into();
    let bundle = fixture.0.join("input.tesselprofile");
    let mut zip = zip::ZipWriter::new(File::create(&bundle)?);
    zip.start_file("profile.toml", zip::write::SimpleFileOptions::default())?;
    zip.write_all(toml::to_string(&incoming)?.as_bytes())?;
    zip.finish()?;

    let dir = fixture.0.join("destination");
    let mut store = ProfileStore::default();
    let result = import_tesselprofile_safe(&dir, &bundle, &mut store);
    assert!(
        result
            .unwrap_err()
            .to_string()
            .starts_with("Identificador de perfil"),
        "ID {id:?} should fail origin-independent validation"
    );
    assert!(!dir.exists());
    assert!(store.profiles.is_empty());
    Ok(())
}

#[test]
fn leaves_existing_non_directory_destination_alone() -> Result<()> {
    let fixture = Fixture::new()?;
    let incoming = PlayerProfile::new("Occupied", 1);
    let bundle = fixture.bundle(&incoming)?;
    let dir = fixture.0.join("destination");
    fs::create_dir(&dir)?;
    let file = dir.join(&incoming.id);
    fs::write(&file, b"existing fixture")?;
    let mut store = ProfileStore::default();

    let error = import_tesselprofile_safe(&dir, &bundle, &mut store).unwrap_err();
    assert!(
        error.to_string().contains("no es un directorio local"),
        "{error:#}"
    );
    assert_eq!(fs::read(file)?, b"existing fixture");
    assert!(!dir.join("profiles.toml").exists());
    assert!(store.profiles.is_empty());
    Ok(())
}

#[test]
fn inventory_failure_preserves_the_last_index_memory_and_bytes() -> Result<()> {
    let f = Fixture::new()?;
    let old = PlayerProfile::new("Local", 1);
    let mut incoming = old.clone();
    incoming.nickname = "Incoming".to_owned();
    let bundle = f.bundle(&incoming)?;
    let dir = f.0.join("target");
    let live = dir.join(&old.id);
    fs::create_dir_all(live.join("saves"))?;
    fs::write(live.join("saves/slot.dat"), b"original")?;
    let mut store = ProfileStore { profiles: vec![old.clone()] };
    store.save(&dir)?;
    let before = fs::read(dir.join("profiles.toml"))?;
    // A leftover directory occupies the expected manifest file. This is a local
    // I/O problem, not an invalid archive; the import must refuse to lose data.
    fs::create_dir(live.join("last_synced_manifest.toml"))?;
    assert!(import_tesselprofile_safe(&dir, &bundle, &mut store).is_err());
    assert_eq!(fs::read(live.join("saves/slot.dat"))?, b"original");
    assert_eq!(fs::read(dir.join("profiles.toml"))?, before);
    assert_eq!(store.profiles, vec![old]);
    Ok(())
}

#[test]
fn a_late_extraction_io_error_does_not_publish_an_earlier_staged_file() -> Result<()> {
    let f = Fixture::new()?;
    let old = PlayerProfile::new("Local", 1);
    let mut incoming = old.clone();
    incoming.nickname = "Other name".into();
    let mut store = ProfileStore { profiles: vec![old.clone()] };
    let dir = f.0.join("dest");
    store.save(&dir)?;
    let index_before = fs::read(dir.join("profiles.toml"))?;
    let saves = dir.join(&old.id).join("saves");
    fs::create_dir_all(saves.join("slot-two"))?;
    fs::write(saves.join("slot-one"), b"leave this alone")?;
    fs::write(saves.join("slot-two/old"), b"keep directory")?;
    let pkg = f.0.join("two-normal-files.zip");
    let mut zip = zip::ZipWriter::new(File::create(&pkg)?);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("profile.toml", opts)?;
    zip.write_all(toml::to_string(&incoming)?.as_bytes())?;
    for name in ["saves/slot-one", "saves/slot-two"] {
        zip.start_file(name, opts)?;
        zip.write_all(b"from archive")?;
    }
    zip.finish()?;
    assert!(import_tesselprofile_safe(&dir, &pkg, &mut store).is_err());
    assert_eq!(fs::read(saves.join("slot-one"))?, b"leave this alone");
    assert_eq!(fs::read(saves.join("slot-two/old"))?, b"keep directory");
    assert_eq!(fs::read(dir.join("profiles.toml"))?, index_before);
    assert_eq!(store.profiles, vec![old]);
    Ok(())
}

#[test]
fn sparse_import_preserves_local_slots_and_profile_files_while_advancing_the_manifest() -> Result<()> {
    let f = Fixture::new()?;
    let p = PlayerProfile::new("Local", 1);
    let bundle = f.bundle(&p)?;
    let dir = f.0.join("dest");
    let live = dir.join(&p.id);
    fs::create_dir_all(live.join("saves"))?;
    fs::write(live.join("saves/omitted.dat"), b"only local")?;
    fs::write(live.join("note.txt"), b"untouched")?;
    let mut store = ProfileStore::default();
    assert_eq!(import_tesselprofile_safe(&dir, &bundle, &mut store)?, p);
    assert_eq!(fs::read(live.join("saves/omitted.dat"))?, b"only local");
    assert_eq!(fs::read(live.join("saves/slot.dat"))?, b"incoming save");
    assert_eq!(fs::read(live.join("note.txt"))?, b"untouched");
    let m = tessel_core::delta_sync::load_baseline_manifest(&live);
    assert_eq!(m.files.len(), 2);
    assert!(m.files.contains_key("omitted.dat") && m.files.contains_key("slot.dat"));
    assert_eq!(ProfileStore::load_after_import_recovery(&dir)?.profiles, vec![p]);
    Ok(())
}

#[test]
fn first_start_without_an_import_does_not_create_the_profiles_directory_or_lock() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.0.join("first-run");
    assert_eq!(ProfileStore::load_after_import_recovery(&dir)?.profiles.len(), 2);
    assert!(!dir.exists());
    fs::create_dir(&dir)?;
    assert_eq!(ProfileStore::load_after_import_recovery(&dir)?.profiles.len(), 2);
    assert_eq!(fs::read_dir(dir)?.count(), 0);
    Ok(())
}

#[test]
fn startup_does_not_replace_an_unreadable_index_with_default_profiles() -> Result<()> {
    let f = Fixture::new()?;
    let index = f.0.join("profiles.toml");
    fs::write(&index, b"incomplete = [")?;
    assert!(ProfileStore::load_after_import_recovery(&f.0).is_err());
    assert_eq!(fs::read(index)?, b"incomplete = [");
    Ok(())
}

#[test]
fn an_outdated_in_memory_store_cannot_remove_another_saved_profile() -> Result<()> {
    let f = Fixture::new()?;
    let local = PlayerProfile::new("Local", 1);
    let bundle = f.bundle(&local)?;
    let mut stale = ProfileStore { profiles: vec![local.clone()] };
    let disk = ProfileStore { profiles: vec![local.clone(), PlayerProfile::new("Otro", 2)] };
    let dir = f.0.join("dest");
    disk.save(&dir)?;
    assert!(import_tesselprofile_safe(&dir, &bundle, &mut stale).is_err());
    assert_eq!(ProfileStore::load(&dir).profiles, disk.profiles);
    assert_eq!(stale.profiles, vec![local.clone()]);
    assert!(!dir.join(local.id).exists());
    Ok(())
}

#[test]
fn first_import_creates_the_designated_profiles_root_after_read_only_start() -> Result<()> {
    let f = Fixture::new()?;
    let p = PlayerProfile::new("First console", 1);
    let bundle = f.bundle(&p)?;
    let parent = f.0.join("new-installation");
    let dir = parent.join("profiles");
    let mut store = ProfileStore::load_after_import_recovery(&dir)?;
    assert!(!parent.exists());

    let mut expected = store.clone();
    expected.upsert(p.clone());
    assert_eq!(import_tesselprofile_safe(&dir, &bundle, &mut store)?, p);
    let live = dir.join(&p.id);
    assert_eq!(fs::read(live.join("saves/slot.dat"))?, b"incoming save");
    let manifest = tessel_core::delta_sync::load_baseline_manifest(&live);
    assert!(manifest.files.contains_key("slot.dat"));
    assert_eq!(store.profiles, expected.profiles);
    assert_eq!(
        ProfileStore::load_after_import_recovery(&dir)?.profiles,
        expected.profiles
    );
    Ok(())
}

#[test]
fn export_refuses_what_the_importer_rejects_and_keeps_the_earlier_bundle_and_baseline() -> Result<()> {
    const MIB: usize = 1024 * 1024;
    for (files, size) in [(127, 1), (1, 16 * MIB + 1), (3, 11 * MIB)] {
        let f = Fixture::new()?;
        let p = PlayerProfile::new("Local", 1);
        let saves = f.0.join(&p.id).join("saves");
        fs::create_dir_all(&saves)?;
        for n in 0..files {
            fs::write(saves.join(format!("slot-{n}")), vec![7; size])?;
        }
        let out = f.0.join("out.tesselprofile");
        fs::write(&out, b"earlier bundle")?;
        assert!(export_tesselprofile_delta(&f.0, &p, &out).is_err());
        assert_eq!(fs::read(&out)?, b"earlier bundle");
        let baseline = tessel_core::delta_sync::load_baseline_manifest(&f.0.join(&p.id));
        assert!(baseline.files.is_empty());
    }
    Ok(())
}
