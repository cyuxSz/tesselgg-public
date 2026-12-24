//! Owns only the save tree, baseline, and profile index. Other profile files never move.
//! A live save or index that changes while the import runs stops it, so a game that saves
//! meanwhile keeps its data. A save tree that was ever live is never deleted here: a game may
//! still hold one of its files open, and no check can tell. The retired import directory keeps
//! it until the user removes it with the game closed.
//! Atomicity here is about errors/process death, not loss of power.
use super::profile_import_dir;
use crate::delta_sync::create_rollback_snapshot_in;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub(crate) const LOCK: &str = ".tessel-import-v1.lock";
const ACTIVE: &str = ".tessel-import-v1.pending";
const PLAN: &str = "profile-import-v1.toml";
const BUILD: &str = ".tessel-import-build-";
const OWNER: &str = "import-build-v1.owner";
const SAVES: &str = "saves";
const BASELINE: &str = "last_synced_manifest.toml";
const INDEX: &str = "profiles.toml";
const RETIRED: &str = ".tessel-import-retired-";
/// A retired import already emptied, of which only the records may be left.
const DELETED: &str = ".tessel-import-deleted-";
const CONFLICT: &str = "conflict-";
const EXPECTED: &str = "expected-index";
/// Lists, inside a retired import, the saves the user still has to be told about.
const NOTICE: &str = "recovered-saves-v1.notice";

// Check ordinary paths without following links/junctions. Never adopt a special file,
// and never copy anything outside the saved-game tree as part of rollback preparation.
pub(super) fn ordinary(path: &Path, directory: bool) -> Result<bool> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            meta.file_attributes() & 0x400 == 0,
            "Ruta no local: {}",
            path.display()
        );
    }
    ensure!(
        if directory {
            meta.is_dir()
        } else {
            meta.is_file()
        },
        "Tipo de archivo inesperado: {}",
        path.display()
    );
    Ok(true)
}

pub(crate) fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(path)
    }
}

fn copy_saves(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir(dst)?;
    if !ordinary(src, true)? {
        return Ok(());
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_saves(&from, &to)?;
        } else {
            ensure!(
                ordinary(&from, false)?,
                "Partida desaparecida: {}",
                from.display()
            );
            fs::copy(&from, &to)?;
        }
    }
    fs::set_permissions(dst, fs::metadata(src)?.permissions())?;
    Ok(())
}

/// Every entry of a save tree with the hash of its bytes (`None` for a directory).
type SavesImage = BTreeMap<PathBuf, Option<[u8; 32]>>;

fn saves_image(saves: &Path) -> Result<Option<SavesImage>> {
    fn walk(root: &Path, directory: &Path, image: &mut SavesImage) -> Result<()> {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            let name = path.strip_prefix(root)?.to_owned();
            if entry.file_type()?.is_dir() {
                image.insert(name, None);
                walk(root, &path, image)?;
            } else {
                ensure!(
                    ordinary(&path, false)?,
                    "Partida desaparecida: {}",
                    path.display()
                );
                let mut hash = Sha256::new();
                std::io::copy(&mut File::open(&path)?, &mut hash)?;
                image.insert(name, Some(hash.finalize().into()));
            }
        }
        Ok(())
    }
    if !ordinary(saves, true)? {
        return Ok(None);
    }
    let mut image = SavesImage::new();
    walk(saves, saves, &mut image)?;
    Ok(Some(image))
}

/// One value for a whole save tree, so the journal can tell later whether it changed.
fn digest(image: &SavesImage) -> String {
    let mut hash = Sha256::new();
    for (path, content) in image {
        let name = path.as_os_str().as_encoded_bytes();
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update([u8::from(content.is_some())]);
        hash.update(content.unwrap_or_default());
    }
    format!("{:x}", hash.finalize())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    id: String,
    had_dir: bool,
    had_saves: bool,
    had_baseline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rollback_archive: Option<String>,
    // Absent in journals written before this field existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    staged_saves: Option<String>,
}

impl Plan {
    fn snapshot_paths(&self, next: &Path, live: &Path) -> Result<Option<(PathBuf, PathBuf)>> {
        let Some(name) = self.rollback_archive.as_deref() else {
            return Ok(None);
        };
        // The journal records just the generated filename, not a supplied path.
        ensure!(
            snapshot_time(name).is_some(),
            "El diario contiene un nombre de respaldo inválido"
        );
        Ok(Some((next.join(name), live.join(name))))
    }
}

/// Creation time in a generated backup filename; `None` for any other name.
pub(super) fn snapshot_time(name: &str) -> Option<u64> {
    let (time, nonce) = name
        .strip_prefix("rollback_")?
        .strip_suffix(".zip")?
        .split_once('_')?;
    let valid = time.bytes().all(|b| b.is_ascii_digit())
        && nonce.len() == 16
        && nonce
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if valid { time.parse().ok() } else { None }
}

fn new_sibling(root: &Path, label: &str) -> PathBuf {
    root.join(format!(
        ".tessel-import-{label}-{:032x}",
        rand::random::<u128>()
    ))
}

/// Whether `name` is `prefix` plus the random part that `new_sibling` adds.
fn generated(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|nonce| {
        nonce.len() == 32
            && nonce
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn is_conflict(name: &str) -> bool {
    name.strip_prefix(CONFLICT)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn has_state(root: &Path) -> Result<bool> {
    Ok(ordinary(&root.join(LOCK), false)? || ordinary(&root.join(ACTIVE), true)?)
}

/// Tests that launch a process hold it exclusively until that process has started: until then the
/// new process also has a copy of every open file, and any lock on them stays taken.
#[cfg(test)]
pub(crate) static LAUNCHING: std::sync::RwLock<()> = std::sync::RwLock::new(());

fn lock_now(file: &File) -> Result<(), fs::TryLockError> {
    #[cfg(test)]
    let _quiet = LAUNCHING.read();
    file.try_lock()
}

/// Exclude a running import without recovering or creating anything in `root`.
pub(super) fn lock_existing(root: &Path) -> Result<Option<File>> {
    let path = root.join(LOCK);
    if !ordinary(&path, false)? {
        return Ok(None);
    }
    let guard = File::options().read(true).write(true).open(path)?;
    lock_now(&guard).context("Hay una importación activa")?;
    Ok(Some(guard))
}

/// Whoever changes the index, a save tree or a baseline must hold the returned lock.
/// Saves that recovery sets aside stay listed in `recovered_saves` until dismissed.
pub(super) fn lock_and_recover(root: &Path) -> Result<File> {
    let path = root.join(LOCK);
    // Exclusive locks on some file systems (e.g. Linux NFS) need write access.
    // Reopen the existing file without creating or truncating it.
    let open_existing = || File::options().read(true).write(true).open(&path);
    let guard = if ordinary(&path, false)? {
        open_existing()?
    } else {
        match File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists && ordinary(&path, false)? => {
                open_existing()?
            }
            Err(e) => return Err(e.into()),
        }
    };
    lock_now(&guard)
        .context("Ya hay una importación activa o el sistema no permite bloquearla")?;
    recover(root)?;
    reclaim_abandoned_builds(root);
    Ok(guard)
}

/// Record which saves a rollback set aside with data of the game: the published ones when
/// they are not what the import staged, and those the game created while the live directory
/// was missing. If that cannot be checked, they are listed too. Written before the journal
/// is retired, so a crash cannot lose the notice.
fn write_notice(active: &Path, plan: &Plan) -> Result<()> {
    let mut kept = Vec::new();
    let published = match saves_image(&active.join("next").join(SAVES)) {
        Ok(Some(image)) => plan.staged_saves != Some(digest(&image)),
        Ok(None) => false,
        Err(_) => true,
    };
    if published {
        kept.push("next".to_owned());
    }
    for number in 0.. {
        let name = format!("{CONFLICT}{number}");
        let directory = active.join(&name);
        if !ordinary(&directory, true)? {
            break;
        }
        let has_files = match saves_image(&directory.join(SAVES)) {
            Ok(image) => image.is_some_and(|image| image.values().any(Option::is_some)),
            Err(_) => true,
        };
        if has_files {
            kept.push(name);
        }
    }
    if !kept.is_empty() {
        fs::write(active.join(NOTICE), kept.join("\n"))?;
    }
    Ok(())
}

fn noticed_saves(retired: &Path) -> Result<Vec<PathBuf>> {
    let notice = retired.join(NOTICE);
    if !ordinary(&notice, false)? {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for name in fs::read_to_string(notice)?.lines() {
        // Only the generated names, never a path taken from the file.
        ensure!(name == "next" || is_conflict(name), "Aviso de partidas recuperadas inválido");
        let saves = retired.join(name).join(SAVES);
        if ordinary(&saves, true)? {
            found.push(saves);
        }
    }
    Ok(found)
}

/// Every save set aside by a recovery whose notice has not been dismissed.
pub(super) fn recovered_saves(root: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with(RETIRED)
            && ordinary(&entry.path(), true)?
        {
            found.extend(noticed_saves(&entry.path())?);
        }
    }
    found.sort();
    Ok(found)
}

/// Finished imports whose save trees are still kept, without those that have a pending notice.
/// One whose notice cannot be read is not listed: nobody has been told about it yet. Neither is
/// one that `retire` did not leave exactly so, because whatever is listed can be deleted.
pub(super) fn kept_copies(root: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| owns_retired(&path, name).unwrap_or(false))
            && noticed_saves(&path).is_ok_and(|saves| saves.is_empty())
        {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// Whether every entry of `directory` is one that `expected` names, with its type (`true` for a
/// directory). A link or an entry of another type is an error.
fn holds_only(directory: &Path, expected: impl Fn(&str) -> Option<bool>) -> Result<bool> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let Some(is_dir) = entry.file_name().to_str().and_then(&expected) else {
            return Ok(false);
        };
        ordinary(&entry.path(), is_dir)?;
    }
    Ok(true)
}

/// Proof that a finished import left this directory: a generated name, the owner record of its
/// preparation, a valid journal and only what an import creates. Anything else is not ours.
fn owns_retired(path: &Path, name: &str) -> Result<bool> {
    if !generated(name, RETIRED) || !ordinary(path, true)? {
        return Ok(false);
    }
    for record in [OWNER, PLAN, EXPECTED] {
        if !ordinary(&path.join(record), false)? {
            return Ok(false);
        }
    }
    if !generated(&fs::read_to_string(path.join(OWNER))?, BUILD) {
        return Ok(false);
    }
    let plan: Plan = toml::from_str(&fs::read_to_string(path.join(PLAN))?)?;
    super::validate_profile_id(&plan.id)?;
    let backup = plan.rollback_archive.as_deref();
    ensure!(
        backup.is_none_or(|name| snapshot_time(name).is_some()),
        "El diario contiene un nombre de respaldo inválido"
    );
    let slot = |name: &str| match name {
        SAVES => Some(true),
        BASELINE => Some(false),
        _ => None,
    };
    if !holds_only(path, |name| match name {
        OWNER | PLAN | EXPECTED | NOTICE => Some(false),
        "next" => Some(true),
        name if is_conflict(name) => Some(true),
        name => slot(name),
    })? {
        return Ok(false);
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let ours = match entry.file_name().to_str() {
            Some("next") => holds_only(&entry.path(), |name| {
                if name == INDEX || Some(name) == backup {
                    Some(false)
                } else {
                    slot(name)
                }
            })?,
            Some(name) if is_conflict(name) => holds_only(&entry.path(), slot)?,
            _ => true,
        };
        if !ours {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Delete one of `kept_copies`. The records go last: if anything else cannot be deleted, what is
/// left is still recognized and can be retried. They do not go one by one, because without one of
/// them the others would never be recognized: the directory changes its name first.
pub(super) fn delete_copy(copy: &Path) -> std::io::Result<()> {
    for entry in fs::read_dir(copy)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else if ![OWNER, PLAN, EXPECTED]
            .map(Some)
            .contains(&entry.file_name().to_str())
        {
            fs::remove_file(entry.path())?;
        }
    }
    let root = copy.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    let emptied = new_sibling(root, "deleted");
    fs::rename(copy, &emptied)?;
    // Whatever stays is swept by the next cleanup.
    let _ = fs::remove_dir_all(emptied);
    Ok(())
}

/// Delete the records that an earlier `delete_copy` could not.
pub(super) fn sweep_deleted(root: &Path) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| generated(name, DELETED))
            && ordinary(&path, true).unwrap_or(false)
            && holds_only(&path, |name| {
                [OWNER, PLAN, EXPECTED].contains(&name).then_some(false)
            })
            .unwrap_or(false);
        if ours {
            let _ = fs::remove_dir_all(path);
        }
    }
    Ok(())
}

/// Stop reporting the saves of one retired import. The saves themselves are not touched.
pub(super) fn dismiss_recovered(root: &Path, saves: &Path) -> Result<()> {
    ensure!(
        recovered_saves(root)?.iter().any(|known| known == saves),
        "Esa partida no está entre las recuperadas"
    );
    let retired = saves
        .parent()
        .and_then(Path::parent)
        .context("Ruta de partida recuperada inválida")?;
    let dismissed = saves.parent().and_then(Path::file_name);
    let notice = retired.join(NOTICE);
    let text = fs::read_to_string(&notice)?;
    let left: Vec<&str> = text
        .lines()
        .filter(|name| Some(std::ffi::OsStr::new(name)) != dismissed)
        .collect();
    if left.is_empty() {
        fs::remove_file(notice)?;
    } else {
        // Atomic: a failed write must not lose the other entries.
        crate::safe_store::write_atomic_with(&notice, |out| {
            Ok(std::io::Write::write_all(out, left.join("\n").as_bytes())?)
        })?;
    }
    Ok(())
}

/// Only call while holding the import lock: no live import owns a build directory
/// then. Best effort, because leftovers must not prevent opening the profiles.
fn reclaim_abandoned_builds(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let path = entry.path();
        if name
            .to_str()
            .is_some_and(|name| owns_build(&path, name).unwrap_or(false))
        {
            // Remove the owner record last, so an incomplete cleanup can be retried.
            match fs::remove_dir_all(path.join("next")) {
                Err(e) if e.kind() != ErrorKind::NotFound => {}
                _ => {
                    let _ = fs::remove_dir_all(&path);
                }
            }
        }
    }
}

// The record repeats the random directory name; anything else is not ours to delete.
fn owns_build(path: &Path, name: &str) -> Result<bool> {
    let owner = path.join(OWNER);
    Ok(name.starts_with(BUILD)
        && ordinary(path, true)?
        && ordinary(&owner, false)?
        && fs::read(owner)? == name.as_bytes())
}

pub(super) struct Stage {
    root: PathBuf,
    live: PathBuf,
    scratch: PathBuf,
    next: PathBuf,
    plan: Plan,
    original_index: Option<String>,
    original_saves: Option<SavesImage>,
    moved: bool,
}

fn read_index(root: &Path) -> Result<Option<String>> {
    let path = root.join(INDEX);
    if ordinary(&path, false)? {
        return Ok(Some(fs::read_to_string(path)?));
    }
    Ok(None)
}

impl Stage {
    pub(super) fn new(root: &Path, id: &str) -> Result<Self> {
        let live = profile_import_dir(root, id)?;
        let original_index = read_index(root)?;
        // Taken before anything is copied, so it also covers changes during the copy.
        let original_saves = saves_image(&live.join(SAVES))
            .context("No se pudo preparar el respaldo de las partidas")?;
        let plan = Plan {
            id: id.to_owned(),
            had_dir: ordinary(&live, true)?,
            had_saves: original_saves.is_some(),
            had_baseline: ordinary(&live.join(BASELINE), false)?,
            rollback_archive: None,
            staged_saves: None,
        };
        let scratch = new_sibling(root, "build");
        create_private_dir(&scratch)?;
        let next = scratch.join("next");
        let stage = Self {
            root: root.to_owned(),
            live,
            scratch,
            next,
            plan,
            original_index,
            original_saves,
            moved: false,
        };
        let name = stage
            .scratch
            .file_name()
            .and_then(|name| name.to_str())
            .context("Falta el nombre del directorio de preparación")?;
        fs::write(stage.scratch.join(OWNER), name)?;
        fs::create_dir(stage.next())?;
        Ok(stage)
    }

    pub(super) fn check_store(&self, current: &super::ProfileStore) -> Result<()> {
        if let Some(raw) = &self.original_index {
            let disk: super::ProfileStore =
                toml::from_str(raw).context("Índice de perfiles inválido")?;
            ensure!(
                disk.profiles == current.profiles
                    || (disk.profiles.is_empty()
                        && disk.with_initial_profiles().profiles == current.profiles),
                "El índice de perfiles cambió; recarga antes de importar"
            );
        }
        Ok(())
    }

    fn check_index_unchanged(&self) -> Result<()> {
        ensure!(
            read_index(&self.root)? == self.original_index,
            "El índice de perfiles cambió durante la importación"
        );
        Ok(())
    }

    fn check_saves_unchanged(&self, saves: &Path) -> Result<()> {
        ensure!(
            saves_image(saves)? == self.original_saves,
            "Las partidas cambiaron durante la importación: cierra el juego e inténtalo de nuevo"
        );
        Ok(())
    }

    pub(super) fn next(&self) -> &Path {
        &self.next
    }

    pub(super) fn create_snapshot(&mut self, keep_empty: bool) -> Result<()> {
        // Read the old live saves, but keep the only new backup in private staging
        // until the journal owns all pending filesystem changes.
        if let Some(zip) = create_rollback_snapshot_in(&self.live, self.next(), keep_empty)? {
            let name = zip
                .file_name()
                .and_then(|n| n.to_str())
                .context("Falta el nombre del respaldo provisional")?;
            self.plan.rollback_archive = Some(name.to_owned());
        }
        Ok(())
    }

    pub(super) fn copy_existing_saves(&self) -> Result<()> {
        copy_saves(&self.live.join(SAVES), &self.next.join(SAVES))
    }

    pub(super) fn commit(self) -> Result<()> {
        self.commit_with(|from, to| fs::rename(from, to))
    }

    // The rename that commits the index also publishes the staged file's mode.
    #[cfg(unix)]
    fn restrict_staged_index(&self) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let permissions = if self.original_index.is_some() {
            fs::metadata(self.root.join(INDEX))?.permissions()
        } else {
            fs::Permissions::from_mode(0o600)
        };
        fs::set_permissions(self.next.join(INDEX), permissions)?;
        Ok(())
    }

    fn install_journal(&mut self) -> Result<PathBuf> {
        #[cfg(unix)]
        self.restrict_staged_index()?;
        fs::copy(self.next.join(INDEX), self.scratch.join(EXPECTED))?;
        self.plan.staged_saves = saves_image(&self.next.join(SAVES))?.as_ref().map(digest);
        fs::write(self.scratch.join(PLAN), toml::to_string(&self.plan)?)?;
        let active = self.root.join(ACTIVE);
        ensure!(!ordinary(&active, true)?, "Hay otra importación pendiente");
        fs::rename(&self.scratch, &active)?;
        self.moved = true;
        Ok(active)
    }

    // Rename is injectable to exercise normal I/O failures at every commit boundary.
    fn commit_with(
        mut self,
        mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<()> {
        self.check_index_unchanged()?;
        self.check_saves_unchanged(&self.live.join(SAVES))?;
        let active = self.install_journal()?;
        let live = &self.live;
        let next = active.join("next");
        let result = (|| -> Result<()> {
            if !self.plan.had_dir {
                fs::create_dir(live)?;
            }
            for (slot, prior) in [
                (SAVES, self.plan.had_saves),
                (BASELINE, self.plan.had_baseline),
            ] {
                if prior {
                    rename(&live.join(slot), &active.join(slot))?;
                }
                rename(&next.join(slot), &live.join(slot))?;
            }
            if let Some((staged, visible)) = self.plan.snapshot_paths(&next, live)? {
                ensure!(ordinary(&staged, false)?, "Falta el respaldo provisional");
                ensure!(
                    !ordinary(&visible, false)?,
                    "Ya existe un respaldo con ese nombre"
                );
                rename(&staged, &visible)?;
            }
            // The ONLY commit point. Until this succeeds, the live index was never
            // opened for writing. The absence of next/profiles.toml is the receipt.
            self.check_index_unchanged()?;
            // The displaced saves are deleted after the commit: they must hold nothing
            // that the staged copy lacks.
            if self.plan.had_saves {
                self.check_saves_unchanged(&active.join(SAVES))?;
            }
            rename(&next.join(INDEX), &self.root.join(INDEX))?;
            Ok(())
        })();
        if let Err(cause) = result {
            let retired = match recover(&self.root) {
                Ok(retired) => retired,
                Err(undo) => {
                    bail!("Importación detenida ({cause:#}); recuperación pendiente ({undo:#})")
                }
            };
            // Best effort: the notice stays on disk even if it cannot be read back now.
            let kept = retired
                .and_then(|retired| noticed_saves(&retired).ok())
                .and_then(|kept| kept.into_iter().next());
            if let Some(kept) = kept {
                return Err(cause).with_context(|| {
                    format!(
                        "No se importó el perfil: se restauró el estado anterior. El juego guardó durante la importación y esa partida quedó en {}",
                        kept.display()
                    )
                });
            }
            return Err(cause).context("No se importó el perfil: se restauró el estado anterior");
        }
        // Retiring cannot turn a successful commit into a reported failure. If it
        // fails, a later recovery sees the receipt and retries without rolling back.
        let _ = retire(&self.root);
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        if !self.moved {
            let _ = fs::remove_dir_all(&self.scratch);
        }
    }
}

/// Detach the journal but keep its save trees: a game with a file still open could write
/// to them after any check. Without save trees there is nothing to keep.
fn retire(root: &Path) -> Result<PathBuf> {
    let done = new_sibling(root, "retired");
    fs::rename(root.join(ACTIVE), &done)?;
    if matches!(ordinary(&done.join(NOTICE), false), Ok(false))
        && matches!(ordinary(&done.join(SAVES), true), Ok(false))
        && matches!(ordinary(&done.join("next").join(SAVES), true), Ok(false))
    {
        let _ = fs::remove_dir_all(&done);
    }
    Ok(done)
}

/// The first unused place for an entry found where the import had left a gap.
fn new_conflict(active: &Path) -> Result<PathBuf> {
    for number in 0.. {
        let path = active.join(format!("{CONFLICT}{number}"));
        match create_private_dir(&path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
            Ok(()) => return Ok(path),
        }
    }
    bail!("No queda sitio para apartar los datos en conflicto")
}

/// Returns where the finished import was retired, or `None` if there was nothing pending.
fn recover(root: &Path) -> Result<Option<PathBuf>> {
    let active = root.join(ACTIVE);
    if !ordinary(&active, true)? {
        return Ok(None);
    }
    ensure!(
        ordinary(&active.join(PLAN), false)?,
        "Falta el plan de recuperación"
    );
    let plan: Plan = toml::from_str(&fs::read_to_string(active.join(PLAN))?)?;
    let live = profile_import_dir(root, &plan.id)?;
    let next = active.join("next");
    ensure!(ordinary(&next, true)?, "Faltan los datos de recuperación");
    let snapshot = plan.snapshot_paths(&next, &live)?;
    if ordinary(&next.join(INDEX), false)? {
        for (name, prior, dir) in [
            (BASELINE, plan.had_baseline, false),
            (SAVES, plan.had_saves, true),
        ] {
            let old = active.join(name);
            let new = next.join(name);
            let target = live.join(name);
            let has_old = ordinary(&old, dir)?;
            let has_new = ordinary(&new, dir)?;
            let mut has_target = ordinary(&target, dir)?;
            if has_old && has_new && has_target {
                // The import stopped with the live entry missing and someone, normally the
                // game, created it again. Both versions are kept: the previous one goes back
                // to its place and the newer one is set aside and reported.
                fs::rename(&target, new_conflict(&active)?.join(name))?;
                has_target = false;
            }
            if !has_new {
                ensure!(
                    has_target && (has_old || !prior),
                    "Estado ambiguo al restaurar {name}"
                );
                fs::rename(&target, &new)?;
            }
            if has_old {
                ensure!(prior, "Copia ambigua al restaurar {name}");
                fs::rename(&old, &target)?;
            } else if has_new {
                // Without a previous entry, one found now is the game's own and stays live.
                ensure!(has_target || !prior, "Estado inesperado de {name}");
            }
        }
        if let Some((staged, visible)) = &snapshot {
            if !ordinary(staged, false)? {
                ensure!(
                    ordinary(visible, false)?,
                    "Falta el respaldo pendiente de revertir"
                );
                fs::rename(visible, staged)?;
            }
        }
        if !plan.had_dir && ordinary(&live, true)? {
            // Only if empty: never delete unrelated data, nor stop because there is some.
            match fs::remove_dir(live) {
                Err(e) if e.kind() != ErrorKind::DirectoryNotEmpty => return Err(e.into()),
                _ => {}
            }
        }
        write_notice(&active, &plan)?;
    } else {
        ensure!(
            ordinary(&root.join(INDEX), false)?
                && ordinary(&live.join(SAVES), true)?
                && ordinary(&live.join(BASELINE), false)?,
            "El destino confirmado está incompleto"
        );
        if let Some((staged, visible)) = &snapshot {
            ensure!(
                !ordinary(staged, false)? && ordinary(visible, false)?,
                "El respaldo confirmado está incompleto"
            );
        }
        // The live index may already hold later profile changes, so do not compare
        // its contents: the consumed staged index is what proves the commit.
        ensure!(
            ordinary(&active.join(EXPECTED), false)?,
            "Falta el comprobante de la importación confirmada"
        );
    }
    retire(root).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{ImportChoice, PlayerProfile, ProfileStore, import_tesselprofile_safe};
    use std::io::Write;
    use std::process::{Command, Stdio, exit};
    use std::thread;
    use std::time::{Duration, Instant};

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Result<Self> {
            let root = new_sibling(&std::env::temp_dir(), "test");
            create_private_dir(&root)?;
            Ok(Self(root))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn version(old: bool) -> PlayerProfile {
        let mut p = PlayerProfile::with_id("local".into(), "local", 1);
        p.nickname = if old { "antes" } else { "después" }.to_string();
        p
    }

    fn seed(root: &Path, existing: bool) -> Result<()> {
        ProfileStore {
            profiles: vec![version(true)],
        }
        .save(root)?;
        if existing {
            let live = root.join("local");
            fs::create_dir_all(live.join(SAVES))?;
            fs::write(live.join("saves/slot"), b"viejo")?;
            fs::write(live.join(BASELINE), "anterior")?;
            fs::write(live.join("intacto"), "no participa")?;
        }
        Ok(())
    }

    fn seed_with_history(root: &Path) -> Result<()> {
        seed(root, true)?;
        let other = root.join("other-profile");
        fs::create_dir_all(other.join("saves"))?;
        fs::write(other.join("saves/another-slot"), b"partida de otro perfil")?;
        fs::write(other.join("note"), b"archivo no relacionado")?;
        let mut store = ProfileStore::load(root)?;
        store.upsert(PlayerProfile::new("Other profile", 9));
        store.save(root)?;
        crate::delta_sync::create_rollback_snapshot(&root.join("local"))?;
        Ok(())
    }

    // Capture all ordinary live trees (including index, backups and empty dirs).
    // Only the fixture's control files and importer workspaces at the root are excluded.
    fn live_image(root: &Path) -> Result<BTreeMap<PathBuf, Option<Vec<u8>>>> {
        fn visit(
            root: &Path,
            dir: &Path,
            out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>,
        ) -> Result<()> {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_str().context("non-UTF8 test fixture")?;
                if dir == root
                    && (matches!(name, LOCK | ACTIVE | "synthetic-test" | "ready-to-stop")
                        || name.starts_with(".tessel-import-build-")
                        || name.starts_with(".tessel-import-retired-"))
                {
                    continue;
                }
                let path = entry.path();
                let relative = path.strip_prefix(root)?.to_path_buf();
                if entry.file_type()?.is_dir() {
                    out.insert(relative, None);
                    visit(root, &path, out)?;
                } else {
                    out.insert(relative, Some(fs::read(path)?));
                }
            }
            Ok(())
        }
        let mut tree = BTreeMap::new();
        visit(root, root, &mut tree)?;
        Ok(tree)
    }

    #[test]
    fn extraction_failure_after_snapshot_before_journal_keeps_the_whole_live_tree() -> Result<()> {
        let f = Fixture::new()?;
        seed_with_history(&f.0)?;
        let occupied = f.0.join("local/saves/occupied");
        fs::create_dir(&occupied)?;
        fs::write(occupied.join("original"), b"keep this directory")?;
        let bundle = f.0.join("fixture-tesselprofile.zip");
        let mut zip = zip::ZipWriter::new(File::create(&bundle)?);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("profile.toml", opts)?;
        zip.write_all(toml::to_string(&version(false))?.as_bytes())?;
        zip.start_file("saves/slot", opts)?;
        zip.write_all(b"a normal replacement")?;
        zip.start_file("saves/occupied", opts)?;
        zip.write_all(b"a normal file with a local directory collision")?;
        zip.finish()?;
        let before = live_image(&f.0)?;
        let mut store = ProfileStore::load(&f.0)?;
        let previous = store.clone();
        assert!(import_tesselprofile_safe(&f.0, &bundle, &mut store, Some(ImportChoice::Replace)).is_err());
        assert_eq!(store.profiles, previous.profiles);
        assert!(!f.0.join(ACTIVE).exists());
        ensure!(
            live_image(&f.0)? == before,
            "live tree changed before installing the journal"
        );
        Ok(())
    }

    #[test]
    fn a_save_written_during_the_import_stops_it_and_is_kept() -> Result<()> {
        for during_commit in [false, true] {
            let f = Fixture::new()?;
            seed_with_history(&f.0)?;
            let _guard = lock_and_recover(&f.0)?;
            let stage = prepare(&f.0)?;
            let saves = stage.live.join(SAVES);
            if !during_commit {
                fs::write(saves.join("slot"), b"progress made meanwhile")?;
            }
            let failure = stage.commit_with(|from, to| {
                if during_commit && from == saves {
                    fs::write(from.join("slot"), b"progress made meanwhile")?;
                }
                fs::rename(from, to)
            });
            let message = format!("{:#}", failure.unwrap_err());
            assert!(message.contains("Las partidas cambiaron"), "{message}");
            assert_eq!(fs::read(saves.join("slot"))?, b"progress made meanwhile");
            assert!(!f.0.join(ACTIVE).exists());
        }
        Ok(())
    }

    fn retired(root: &Path) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(RETIRED) {
                found.push(entry.path());
            }
        }
        Ok(found)
    }

    #[test]
    fn a_save_written_to_the_published_tree_survives_a_rollback() -> Result<()> {
        let f = Fixture::new()?;
        seed_with_history(&f.0)?;
        let _guard = lock_and_recover(&f.0)?;
        let stage = prepare(&f.0)?;
        let slot = stage.live.join("saves/slot");
        let index = f.0.join(INDEX);
        let failure = stage.commit_with(|from, to| {
            if to == index {
                fs::write(&slot, b"progress in the new tree")?;
                return Err(ErrorKind::PermissionDenied.into());
            }
            fs::rename(from, to)
        });
        assert_eq!(fs::read(&slot)?, b"viejo");
        let kept = retired(&f.0)?;
        assert_eq!(kept.len(), 1);
        let copy = kept[0].join("next").join(SAVES);
        assert_eq!(fs::read(copy.join("slot"))?, b"progress in the new tree");
        let message = format!("{:#}", failure.unwrap_err());
        assert!(message.contains(&copy.display().to_string()), "{message}");
        Ok(())
    }

    #[test]
    fn a_handle_open_across_the_commit_does_not_lose_its_write() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        let guard = lock_and_recover(&f.0)?;
        prepare(&f.0)?.commit()?;
        assert_result(&f.0, true, true)?;
        let kept = retired(&f.0)?;
        assert_eq!(kept.len(), 1);
        // Models the late write of a game that opened the save before the import: the file
        // stays open while the profiles are opened again, which cleans up leftovers.
        let old_slot = kept[0].join("saves/slot");
        assert_eq!(fs::read(&old_slot)?, b"viejo");
        let mut game = File::options().append(true).open(&old_slot)?;
        drop(guard);
        let _guard = after_child_exits(|| lock_and_recover(&f.0))?;
        assert_eq!(recovered_saves(&f.0)?, Vec::<PathBuf>::new());
        game.write_all(b" y nuevo avance")?;
        drop(game);
        assert_eq!(fs::read(&old_slot)?, "viejo y nuevo avance".as_bytes());
        Ok(())
    }

    #[test]
    fn recovery_on_open_reports_where_a_changed_save_was_kept() -> Result<()> {
        for changed in [true, false] {
            let f = Fixture::new()?;
            seed_with_history(&f.0)?;
            let guard = lock_and_recover(&f.0)?;
            let mut stage = prepare(&f.0)?;
            // The process dies once the new saves are visible, before the index is.
            let active = stage.install_journal()?;
            let live = stage.live.join(SAVES);
            fs::rename(&live, active.join(SAVES))?;
            fs::rename(active.join("next").join(SAVES), &live)?;
            if changed {
                fs::write(live.join("slot"), b"progress in the new tree")?;
            }
            drop((stage, guard));
            // Neither the loader that ignores the notice nor an unreadable index loses it.
            after_child_exits(|| ProfileStore::load_after_import_recovery(&f.0))?;
            let index = fs::read(f.0.join(INDEX))?;
            fs::write(f.0.join(INDEX), b"incomplete = [")?;
            assert!(ProfileStore::load_with_recovered_saves(&f.0).is_err());
            fs::write(f.0.join(INDEX), index)?;
            let (store, kept) =
                after_child_exits(|| ProfileStore::load_with_recovered_saves(&f.0))?;
            assert!(!store.profiles.is_empty());
            assert_eq!(fs::read(live.join("slot"))?, b"viejo");
            assert_eq!(kept.len(), usize::from(changed));
            for kept in kept {
                assert_eq!(fs::read(kept.join("slot"))?, b"progress in the new tree");
                assert!(ProfileStore::dismiss_recovered_save(&f.0, &live).is_err());
                // Dismissing one entry keeps the others of the same import.
                let retired = kept.parent().and_then(Path::parent).unwrap();
                let other = retired.join("conflict-9").join(SAVES);
                fs::create_dir_all(&other)?;
                let listed = fs::read_to_string(retired.join(NOTICE))?;
                fs::write(retired.join(NOTICE), format!("{}\nconflict-9", listed.trim_end()))?;
                after_child_exits(|| ProfileStore::dismiss_recovered_save(&f.0, &other))?;
                let (_, left) =
                    after_child_exits(|| ProfileStore::load_with_recovered_saves(&f.0))?;
                assert_eq!(left, [kept.clone()]);
                after_child_exits(|| ProfileStore::dismiss_recovered_save(&f.0, &kept))?;
                assert!(kept.join("slot").is_file());
            }
            // It is reported until dismissed and never deleted by a later open.
            let (_, again) =
                after_child_exits(|| ProfileStore::load_with_recovered_saves(&f.0))?;
            assert_eq!(again, Vec::<PathBuf>::new());
            assert_eq!(retired(&f.0)?.len(), 1);
        }
        Ok(())
    }

    #[test]
    fn saves_the_game_recreates_during_an_interrupted_import_do_not_block_recovery() -> Result<()> {
        for existing in [true, false] {
            let f = Fixture::new()?;
            seed(&f.0, existing)?;
            let guard = lock_and_recover(&f.0)?;
            let mut stage = prepare(&f.0)?;
            // The process dies with no live saves, and the game writes new ones.
            let active = stage.install_journal()?;
            let live = stage.live.join(SAVES);
            if existing {
                fs::rename(&live, active.join(SAVES))?;
            }
            fs::create_dir_all(&live)?;
            fs::write(live.join("slot"), b"new game")?;
            drop((stage, guard));
            let (_, kept) =
                after_child_exits(|| ProfileStore::load_with_recovered_saves(&f.0))?;
            assert!(!f.0.join(ACTIVE).exists());
            if existing {
                assert_eq!(fs::read(live.join("slot"))?, b"viejo");
                assert_eq!(kept.len(), 1);
                assert_eq!(fs::read(kept[0].join("slot"))?, b"new game");
            } else {
                assert_eq!(fs::read(live.join("slot"))?, b"new game");
                assert_eq!(kept, Vec::<PathBuf>::new());
            }
        }
        Ok(())
    }

    #[test]
    fn export_and_index_changes_wait_for_an_import_and_finish_an_interrupted_one() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        let out = f.0.join("out.zip");
        let export = || crate::profiles::export_tesselprofile(&f.0, &version(true), &out);
        let snapshot = || crate::delta_sync::create_rollback_snapshot(&f.0.join("local"));
        let guard = lock_and_recover(&f.0)?;
        let mut stage = prepare(&f.0)?;
        assert!(export().is_err() && !out.exists());
        let new = f.0.join("new.zip");
        assert!(crate::profiles::export_tesselprofile_new(&f.0, &version(true), &new).is_err());
        assert!(!new.exists() && snapshot().is_err());
        assert!(crate::profiles::list_rollbacks(&f.0, "local")?.is_empty());
        assert!(ProfileStore::load(&f.0)?.save(&f.0).is_err());

        // Stopped with the new saves published and the previous baseline still in place.
        let active = stage.install_journal()?;
        let live = stage.live.join(SAVES);
        fs::rename(&live, active.join(SAVES))?;
        fs::rename(active.join("next").join(SAVES), &live)?;
        drop((stage, guard));
        assert_eq!(after_child_exits(export)?, 1);
        assert!(!active.exists());
        let mut zip = zip::ZipArchive::new(File::open(&out)?)?;
        let mut sent = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name("saves/slot")?, &mut sent)?;
        assert_eq!(sent, b"viejo");
        Ok(())
    }

    #[test]
    fn a_snapshot_after_an_interrupted_import_holds_the_recovered_saves() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        let guard = lock_and_recover(&f.0)?;
        let mut stage = prepare(&f.0)?;
        let active = stage.install_journal()?;
        let live = stage.live.join(SAVES);
        fs::rename(&live, active.join(SAVES))?;
        fs::rename(active.join("next").join(SAVES), &live)?;
        drop((stage, guard));
        let snapshot = || crate::delta_sync::create_rollback_snapshot(&f.0.join("local"));
        let path = after_child_exits(snapshot)?.context("no snapshot")?;
        assert!(!active.exists());
        let mut zip = zip::ZipArchive::new(File::open(path)?)?;
        let mut kept = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_name("saves/slot")?, &mut kept)?;
        assert_eq!(kept, b"viejo");
        Ok(())
    }

    /// The first import ever could start while a package is being written.
    #[test]
    fn exporting_takes_the_lock_even_if_there_was_never_an_import() -> Result<()> {
        let f = Fixture::new()?;
        fs::create_dir_all(f.0.join("local").join(SAVES))?;
        fs::write(f.0.join("local/saves/slot"), b"viejo")?;
        assert!(!has_state(&f.0)?);
        let out = f.0.join("out.zip");
        assert_eq!(crate::profiles::export_tesselprofile(&f.0, &version(true), &out)?, 1);
        assert!(f.0.join(LOCK).is_file());
        Ok(())
    }

    /// A real finished import, with everything a retired one can hold.
    /// Its path is resolved, as `ProfileStore` lists and compares them.
    fn retired_copy(root: &Path) -> Result<PathBuf> {
        let root = &root.canonicalize()?;
        seed_with_history(root)?;
        let guard = lock_and_recover(root)?;
        let mut stage = prepare(root)?;
        // Only the fixture saves a whole store there.
        fs::remove_file(stage.next().join(LOCK))?;
        stage.create_snapshot(false)?;
        let slot = stage.live.join("saves/slot");
        let index = root.join(INDEX);
        // Rolled back with a change of the game: the backup and the index stay inside too.
        let failure = stage.commit_with(|from, to| {
            if to == index {
                fs::write(&slot, b"progress in the new tree")?;
                return Err(ErrorKind::PermissionDenied.into());
            }
            fs::rename(from, to)
        });
        assert!(failure.is_err());
        let copy = retired(root)?.remove(0);
        fs::create_dir_all(copy.join("conflict-0").join(SAVES))?;
        fs::write(copy.join("conflict-0").join(BASELINE), b"")?;
        assert_eq!(kept_copies(root)?, Vec::<PathBuf>::new());
        dismiss_recovered(root, &copy.join("next").join(SAVES))?;
        drop(guard);
        assert_eq!(kept_copies(root)?, [copy.clone()]);
        Ok(copy)
    }

    #[test]
    fn only_a_directory_that_an_import_left_can_be_cleaned() -> Result<()> {
        let nonce = "0123456789abcdef".repeat(2);
        type Change<'a> = &'a dyn Fn(&Path) -> std::io::Result<()>;
        let changes: [(&str, Change); 14] = [
            ("without owner", &|c| fs::remove_file(c.join(OWNER))),
            ("with the owner of another place", &|c| {
                fs::write(c.join(OWNER), "another directory")
            }),
            ("with an incomplete owner", &|c| fs::write(c.join(OWNER), BUILD)),
            ("without journal", &|c| fs::remove_file(c.join(PLAN))),
            ("with an unreadable journal", &|c| fs::write(c.join(PLAN), "id = [")),
            ("with a journal of an invalid profile", &|c| {
                let plan = fs::read_to_string(c.join(PLAN))?;
                fs::write(c.join(PLAN), plan.replace("\"local\"", "\"../local\""))
            }),
            ("without receipt", &|c| fs::remove_file(c.join(EXPECTED))),
            ("with a foreign file", &|c| fs::write(c.join("tesis.docx"), b"no tocar")),
            ("with a foreign directory", &|c| fs::create_dir(c.join("fotos"))),
            ("with a foreign file in next", &|c| fs::write(c.join("next/nota"), b"no tocar")),
            ("with another backup in next", &|c| {
                fs::write(c.join("next/rollback_1_0123456789abcdef.zip"), b"no tocar")
            }),
            ("with a foreign file in a conflict", &|c| {
                fs::write(c.join("conflict-0/nota"), b"no tocar")
            }),
            ("with something that only looks like a conflict", &|c| {
                fs::create_dir(c.join("conflict-mio"))
            }),
            ("with a file in place of the saves", &|c| {
                fs::remove_dir_all(c.join("next").join(SAVES))?;
                fs::write(c.join("next").join(SAVES), b"no tocar")
            }),
        ];
        for (what, change) in changes {
            let f = Fixture::new()?;
            let copy = retired_copy(&f.0)?;
            change(&copy)?;
            assert_eq!(ProfileStore::kept_copies(&f.0)?, Vec::<PathBuf>::new(), "{what}");
            let cleaned =
                after_child_exits(|| ProfileStore::clean_kept_copies(&f.0, &[copy.clone()]))?;
            assert!(cleaned == 0 && copy.join("next").is_dir(), "{what}");
        }
        // The same directory under a name that was not generated.
        for name in ["", "mias", &nonce[1..], &format!("{nonce}0"), &nonce.to_uppercase()] {
            let f = Fixture::new()?;
            let copy = retired_copy(&f.0)?;
            let renamed = f.0.join(format!("{RETIRED}{name}"));
            fs::rename(copy, &renamed)?;
            assert_eq!(ProfileStore::kept_copies(&f.0)?, Vec::<PathBuf>::new(), "{name:?}");
        }
        // A bare directory with a generated name, and the untouched one.
        let f = Fixture::new()?;
        let copy = retired_copy(&f.0)?;
        let bare = f.0.canonicalize()?.join(format!("{RETIRED}{nonce}"));
        fs::create_dir_all(bare.join(SAVES))?;
        fs::write(bare.join("saves/slot"), b"no tocar")?;
        let shown = [copy.clone(), bare.clone()];
        assert_eq!(after_child_exits(|| ProfileStore::clean_kept_copies(&f.0, &shown))?, 1);
        assert!(!copy.exists());
        assert_eq!(fs::read(bare.join("saves/slot"))?, b"no tocar");
        Ok(())
    }

    #[test]
    fn a_cleanup_that_stops_halfway_can_be_retried() -> Result<()> {
        let f = Fixture::new()?;
        let copy = retired_copy(&f.0)?;
        // As left by a deletion that failed on a later save tree.
        fs::remove_dir_all(copy.join("next"))?;
        fs::remove_dir_all(copy.join("conflict-0"))?;
        assert_eq!(ProfileStore::kept_copies(&f.0)?, [copy.clone()]);
        let shown = [copy.clone()];
        assert_eq!(after_child_exits(|| ProfileStore::clean_kept_copies(&f.0, &shown))?, 1);
        assert!(!copy.exists());
        Ok(())
    }

    #[test]
    fn records_that_could_not_be_deleted_are_swept_later() -> Result<()> {
        let f = Fixture::new()?;
        let copy = retired_copy(&f.0)?;
        let root = f.0.canonicalize()?;
        let left = root.join(format!("{DELETED}{}", "0a".repeat(16)));
        fs::create_dir(&left)?;
        fs::write(left.join(PLAN), b"")?;
        // The same name with something else inside is not ours.
        let foreign = root.join(format!("{DELETED}{}", "0b".repeat(16)));
        fs::create_dir(&foreign)?;
        fs::write(foreign.join("tesis.docx"), b"no tocar")?;
        let shown = [copy.clone()];
        assert_eq!(
            after_child_exits(|| ProfileStore::clean_kept_copies(&f.0, &shown))?,
            1
        );
        assert!(!copy.exists() && !left.exists() && foreign.join("tesis.docx").is_file());
        Ok(())
    }

    /// Windows does not delete a file that someone has open without allowing it.
    #[cfg(windows)]
    #[test]
    fn a_copy_with_a_file_in_use_is_still_offered() -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Fixture::new()?;
        let copy = retired_copy(&f.0)?;
        for name in [BASELINE, PLAN] {
            fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(copy.join(name))?;
            let held = fs::OpenOptions::new()
                .read(true)
                .share_mode(1)
                .open(copy.join(name))?;
            assert!(delete_copy(&copy).is_err(), "{name}");
            assert_eq!(ProfileStore::kept_copies(&f.0)?, [copy.clone()], "{name}");
            drop(held);
        }
        delete_copy(&copy)?;
        assert!(!copy.exists());
        Ok(())
    }

    #[test]
    fn an_import_without_previous_saves_leaves_nothing_behind() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, false)?;
        let _guard = lock_and_recover(&f.0)?;
        prepare(&f.0)?.commit()?;
        assert_eq!(retired(&f.0)?, Vec::<PathBuf>::new());
        Ok(())
    }

    #[test]
    fn snapshot_write_failure_has_no_effect_on_live_profiles() -> Result<()> {
        let f = Fixture::new()?;
        seed_with_history(&f.0)?;
        let before = live_image(&f.0)?;
        let _guard = lock_and_recover(&f.0)?;
        let mut stage = Stage::new(&f.0, "local")?;
        stage.copy_existing_saves()?;
        // Model an ordinary output directory error after preparing all input.
        fs::rename(stage.next(), stage.scratch.join("held-next"))?;
        fs::write(stage.next(), b"an ordinary file occupies the output path")?;
        assert!(stage.create_snapshot(false).is_err());
        assert!(stage.plan.rollback_archive.is_none());
        drop(stage);
        assert!(!f.0.join(ACTIVE).exists());
        ensure!(
            live_image(&f.0)? == before,
            "snapshot write changed live bytes"
        );
        Ok(())
    }

    #[test]
    fn snapshot_publish_or_index_io_failure_does_not_leave_a_visible_backup() -> Result<()> {
        for fail_snapshot in [true, false] {
            let f = Fixture::new()?;
            seed_with_history(&f.0)?;
            let before = live_image(&f.0)?;
            let _guard = lock_and_recover(&f.0)?;
            let mut stage = prepare(&f.0)?;
            stage.create_snapshot(false)?;
            let name = stage
                .plan
                .rollback_archive
                .as_ref()
                .context("expected a staged backup")?;
            let visible = stage.live.join(name);
            assert!(stage.next().join(name).is_file());
            assert!(!visible.exists());
            let index = f.0.join(INDEX);
            let fail_at = if fail_snapshot { &visible } else { &index };
            let mut hit = false;
            let failure = stage.commit_with(|from, to| {
                if to == fail_at {
                    hit = true;
                    assert!(f.0.join(ACTIVE).is_dir());
                    assert_eq!(visible.is_file(), !fail_snapshot);
                    Err(ErrorKind::PermissionDenied.into())
                } else {
                    fs::rename(from, to)
                }
            });
            assert!(hit && failure.is_err());
            assert!(!f.0.join(ACTIVE).exists());
            ensure!(
                live_image(&f.0)? == before,
                "rollback left data or a snapshot behind"
            );
        }
        Ok(())
    }

    #[test]
    fn process_exits_around_snapshot_promotion_recover_old_or_confirmed_state() -> Result<()> {
        for cut in [4, 5, 6] {
            let f = Fixture::new()?;
            seed_with_history(&f.0)?;
            fs::write(f.0.join("synthetic-test"), b"test")?;
            let before = live_image(&f.0)?;
            let run = run_to_end(worker(&f.0, cut)?.env("TESSEL_FIXTURE_WITH_SNAPSHOT", "1"))?;
            assert_eq!(run.status.code(), Some(77), "{run:?}");
            let active = f.0.join(ACTIVE);
            let plan: Plan = toml::from_str(&fs::read_to_string(active.join(PLAN))?)?;
            let (staged, visible) = plan
                .snapshot_paths(&active.join("next"), &f.0.join("local"))?
                .context("expected journal snapshot")?;
            assert_eq!(staged.is_file(), cut == 4);
            assert_eq!(visible.is_file(), cut >= 5);

            let old_index = before
                .get(Path::new(INDEX))
                .and_then(Option::as_deref)
                .context("expected an old index")?;
            let mut expected: ProfileStore = toml::from_str(std::str::from_utf8(old_index)?)?;
            if cut == 6 {
                expected.upsert(version(false));
            }
            assert_eq!(
                after_child_exits(|| ProfileStore::load_after_import_recovery(&f.0))?.profiles,
                expected.profiles
            );
            assert!(!active.exists());
            if cut == 6 {
                let mut zip = zip::ZipArchive::new(File::open(visible)?)?;
                use std::io::Read;
                let mut old = Vec::new();
                zip.by_name("saves/slot")?.read_to_end(&mut old)?;
                assert_eq!(old, b"viejo");
                assert_eq!(fs::read(f.0.join("local/saves/slot"))?, b"nuevo");
                let after = live_image(&f.0)?;
                for (path, old_bytes) in &before {
                    if ![
                        Path::new(INDEX),
                        Path::new("local/saves/slot"),
                        Path::new("local").join(BASELINE).as_path(),
                    ]
                    .contains(&path.as_path())
                    {
                        assert_eq!(after.get(path), Some(old_bytes), "unrelated entry {path:?}");
                    }
                }
            } else {
                ensure!(
                    live_image(&f.0)? == before,
                    "recovery changed the previous live tree"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn child_exit_after_snapshot_before_journal_keeps_the_whole_live_tree() -> Result<()> {
        let f = Fixture::new()?;
        seed_with_history(&f.0)?;
        fs::write(f.0.join("synthetic-test"), b"test")?;
        let before = live_image(&f.0)?;
        let run = run_to_end(worker(&f.0, 0)?.env("TESSEL_FIXTURE_BEFORE_JOURNAL", "1"))?;
        assert_eq!(run.status.code(), Some(77), "{run:?}");
        assert!(!f.0.join(ACTIVE).exists());
        assert_eq!(builds(&f.0)?.len(), 1);
        after_child_exits(|| ProfileStore::load_after_import_recovery(&f.0))?;
        ensure!(
            live_image(&f.0)? == before,
            "live tree changed before installing the journal"
        );
        assert!(builds(&f.0)?.is_empty(), "abandoned preparation was kept");
        Ok(())
    }

    fn builds(root: &Path) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(BUILD) {
                found.push(entry.path());
            }
        }
        found.sort();
        Ok(found)
    }

    #[test]
    fn unknown_preparation_directories_are_not_deleted() -> Result<()> {
        let f = Fixture::new()?;
        let unmarked = new_sibling(&f.0, "build");
        let foreign = new_sibling(&f.0, "build");
        for dir in [&unmarked, &foreign] {
            fs::create_dir_all(dir.join("next"))?;
            fs::write(dir.join("next/note"), b"no tocar")?;
        }
        fs::write(foreign.join(OWNER), b"another directory")?;
        lock_and_recover(&f.0)?;
        for dir in [unmarked, foreign] {
            assert_eq!(fs::read(dir.join("next/note"))?, b"no tocar");
        }
        Ok(())
    }

    #[test]
    fn profile_changes_after_a_commit_survive_the_pending_retirement() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        fs::write(f.0.join("synthetic-test"), b"test")?;
        // Stop right after the commit point, as if retiring the journal had failed.
        let run = run_to_end(&mut worker(&f.0, 5)?)?;
        assert_eq!(run.status.code(), Some(77), "{run:?}");
        assert!(f.0.join(ACTIVE).is_dir());
        let mut later = ProfileStore::load(&f.0)?;
        later.upsert(PlayerProfile::new("Posterior", 3));
        later.save(&f.0)?;

        let reopened = after_child_exits(|| ProfileStore::load_after_import_recovery(&f.0))?;
        assert_eq!(reopened.profiles, later.profiles);
        assert_eq!(fs::read(f.0.join("local/saves/slot"))?, b"nuevo");
        assert!(!f.0.join(ACTIVE).exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn commit_keeps_the_index_mode_and_creates_new_indexes_private() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        for (existing, expected) in [(Some(0o600), 0o600), (Some(0o640), 0o640), (None, 0o600)] {
            let f = Fixture::new()?;
            let index = f.0.join(INDEX);
            if let Some(mode) = existing {
                seed(&f.0, true)?;
                fs::set_permissions(&index, fs::Permissions::from_mode(mode))?;
            }
            let stage = prepare(&f.0)?;
            // Independent of the umask of whoever runs the tests.
            fs::set_permissions(stage.next().join(INDEX), fs::Permissions::from_mode(0o644))?;
            stage.commit()?;
            assert_eq!(fs::metadata(&index)?.permissions().mode() & 0o777, expected);
        }
        Ok(())
    }

    fn prepare(root: &Path) -> Result<Stage> {
        let s = Stage::new(root, "local")?;
        s.copy_existing_saves()?;
        fs::write(s.next().join("saves/slot"), "nuevo")?;
        fs::write(s.next().join(BASELINE), "nuevo índice de partidas")?;
        let mut next_store = ProfileStore::load(root)?;
        next_store.upsert(version(false));
        next_store.save(s.next())?;
        Ok(s)
    }

    fn assert_result(root: &Path, existing: bool, committed: bool) -> Result<()> {
        let live = root.join("local");
        assert_eq!(live.exists(), existing || committed);
        if existing || committed {
            assert_eq!(
                fs::read(live.join("saves/slot"))?,
                if committed { b"nuevo" } else { b"viejo" }
            );
            assert_eq!(
                fs::read_to_string(live.join(BASELINE))?,
                if committed {
                    "nuevo índice de partidas"
                } else {
                    "anterior"
                }
            );
        }
        if existing {
            assert_eq!(fs::read(live.join("intacto"))?, b"no participa");
        }
        assert_eq!(ProfileStore::load(root)?.profiles, vec![version(!committed)]);
        assert!(!root.join(ACTIVE).exists());
        Ok(())
    }

    #[test]
    fn ordinary_rename_error_rolls_back_each_boundary_for_new_and_existing_profiles() -> Result<()>
    {
        for existing in [false, true] {
            let n = if existing { 5 } else { 3 };
            for fail_at in 1..=n {
                let f = Fixture::new()?;
                seed(&f.0, existing)?;
                let mut calls = 0;
                let err = prepare(&f.0)?
                    .commit_with(|a, b| {
                        calls += 1;
                        if calls == fail_at {
                            Err(ErrorKind::PermissionDenied.into())
                        } else {
                            fs::rename(a, b)
                        }
                    })
                    .unwrap_err();
                assert!(err.to_string().contains("se restauró"));
                assert_result(&f.0, existing, false)?;
            }
        }
        Ok(())
    }

    fn stop_at_cut(root: &Path) -> std::io::Result<()> {
        if std::env::var_os("TESSEL_FIXTURE_PAUSE_ON_CUT").is_none() {
            exit(77);
        }
        fs::write(root.join("ready-to-stop"), b"ready")?;
        loop {
            thread::park();
        }
    }

    // Only use after verifying that the fixture owner exited. OS-level lock
    // release can lag process exit. This does not change the app's busy behavior.
    fn after_child_exits<T>(mut reopen: impl FnMut() -> Result<T>) -> Result<T> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match reopen() {
                Err(e)
                    if matches!(
                        e.downcast_ref::<std::fs::TryLockError>(),
                        Some(std::fs::TryLockError::WouldBlock)
                    ) && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(10));
                }
                result => return result,
            }
        }
    }

    fn launch(command: &mut Command) -> Result<std::process::Child> {
        let _alone = LAUNCHING.write();
        Ok(command.spawn()?)
    }

    fn run_to_end(command: &mut Command) -> Result<std::process::Output> {
        let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Ok(launch(command)?.wait_with_output()?)
    }

    fn worker(root: &Path, cut: usize) -> Result<Command> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .args(["--exact", "profiles::import_tx::tests::import_worker"])
            .env("TESSEL_FIXTURE_IMPORT_ROOT", root)
            .env("TESSEL_FIXTURE_IMPORT_CUT", cut.to_string())
            .env_remove("TESSEL_FIXTURE_PAUSE_ON_CUT")
            .env_remove("TESSEL_FIXTURE_BEFORE_JOURNAL")
            .env_remove("TESSEL_FIXTURE_WITH_SNAPSHOT");
        Ok(command)
    }

    // Subprocess entry point used only by the crash tests below. Process exit drops
    // neither our Stage nor Rust destructors and releases the kernel-held lock.
    #[test]
    fn import_worker() -> Result<()> {
        let Some(root) = std::env::var_os("TESSEL_FIXTURE_IMPORT_ROOT") else {
            return Ok(());
        };
        let root = PathBuf::from(root);
        ensure!(
            root.starts_with(std::env::temp_dir())
                && fs::read(root.join("synthetic-test"))? == b"test"
        );
        let cut: usize = std::env::var("TESSEL_FIXTURE_IMPORT_CUT")?.parse()?;
        let _guard = lock_and_recover(&root)?;
        if std::env::var_os("TESSEL_FIXTURE_BEFORE_JOURNAL").is_some() {
            let mut stage = Stage::new(&root, "local")?;
            stage.copy_existing_saves()?;
            stage.create_snapshot(false)?;
            let archive = stage
                .plan
                .rollback_archive
                .as_ref()
                .context("expected a staged backup")?;
            ensure!(stage.next().join(archive).is_file());
            exit(77);
        }
        let mut stage = prepare(&root)?;
        if std::env::var_os("TESSEL_FIXTURE_WITH_SNAPSHOT").is_some() {
            stage.create_snapshot(false)?;
        }
        let mut calls = 0;
        stage.commit_with(|a, b| {
            if cut == 0 {
                return stop_at_cut(&root);
            }
            fs::rename(a, b)?;
            calls += 1;
            if calls == cut {
                return stop_at_cut(&root);
            }
            Ok(())
        })
    }

    #[test]
    fn reopening_after_actual_process_exit_observes_only_old_or_committed_state() -> Result<()> {
        for existing in [true, false] {
            let count = if existing { 5 } else { 3 };
            for cut in 0..=count {
                let f = Fixture::new()?;
                seed(&f.0, existing)?;
                fs::write(f.0.join("synthetic-test"), b"test")?;
                let status = run_to_end(&mut worker(&f.0, cut)?)?;
                assert_eq!(status.status.code(), Some(77), "{status:?}");
                assert!(f.0.join(ACTIVE).is_dir(), "cut {cut}");
                let committed = cut == count;
                for _ in 0..2 {
                    let store =
                        after_child_exits(|| ProfileStore::load_after_import_recovery(&f.0))?;
                    assert_eq!(store.profiles, vec![version(!committed)]);
                    assert_result(&f.0, existing, committed)?;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn recovers_after_killing_a_child_and_reopens_the_same_lock_for_writing() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        let lock = f.0.join(LOCK);
        let marker = b"existing lock must survive";
        fs::write(&lock, marker)?;
        #[cfg(unix)]
        let metadata = fs::metadata(&lock)?;
        fs::write(f.0.join("synthetic-test"), b"test")?;

        let ready = f.0.join("ready-to-stop");
        let mut child = launch(
            worker(&f.0, 1)?
                .env("TESSEL_FIXTURE_PAUSE_ON_CUT", "1")
                .stdout(Stdio::null()),
        )?;
        let reached = (|| -> Result<bool> {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if ready.try_exists()? {
                    return Ok(true);
                }
                if child.try_wait()?.is_some() {
                    return Ok(false);
                }
                thread::sleep(Duration::from_millis(10));
            }
            Ok(false)
        })();
        let denied = reached.as_ref().is_ok_and(|&value| value)
            && lock_and_recover(&f.0).err().is_some_and(|err| {
                matches!(
                    err.downcast_ref::<std::fs::TryLockError>(),
                    Some(std::fs::TryLockError::WouldBlock)
                )
            });
        let killed = child.kill();
        let status = child.wait()?;
        assert!(
            reached? && denied,
            "the child must hold the lock and have started committing"
        );
        killed?;
        assert!(!status.success());
        assert!(f.0.join(ACTIVE).is_dir());
        assert!(!f.0.join("local").join(SAVES).exists());

        let guard = after_child_exits(|| lock_and_recover(&f.0))?;
        // A same-length resize must have a writable handle even if local flock
        // would accept O_RDONLY. It does not change the synthetic marker bytes.
        guard
            .set_len(marker.len() as u64)
            .context("existing lock must open for writing")?;
        drop(guard);
        assert_eq!(fs::read(&lock)?, marker);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let after = fs::metadata(&lock)?;
            assert_eq!((metadata.dev(), metadata.ino()), (after.dev(), after.ino()));
        }
        assert_result(&f.0, true, false)
    }

    #[test]
    fn index_changed_mid_import_is_not_overwritten_and_saves_roll_back() -> Result<()> {
        let f = Fixture::new()?;
        seed(&f.0, true)?;
        let mut once = true;
        let external = ProfileStore {
            profiles: vec![PlayerProfile::new("Otros", 2)],
        };
        let e = prepare(&f.0)?
            .commit_with(|from, to| {
                fs::rename(from, to)?;
                if once {
                    once = false;
                    fs::write(f.0.join(INDEX), toml::to_string(&external).unwrap())?;
                }
                Ok(())
            })
            .unwrap_err();
        assert!(format!("{e:#}").contains("cambió"));
        assert_eq!(ProfileStore::load(&f.0)?.profiles, external.profiles);
        assert_eq!(fs::read(f.0.join("local/saves/slot"))?, b"viejo");
        assert_eq!(fs::read(f.0.join("local").join(BASELINE))?, b"anterior");
        assert!(!f.0.join(ACTIVE).exists());
        Ok(())
    }

    #[test]
    fn a_second_import_does_not_run_while_the_first_holds_the_lock() -> Result<()> {
        let f = Fixture::new()?;
        let held = lock_and_recover(&f.0)?;
        assert!(lock_and_recover(&f.0).is_err());
        drop(held);
        lock_and_recover(&f.0)?;
        Ok(())
    }

    #[test]
    fn unknown_pending_directory_blocks_opening_and_is_not_deleted() -> Result<()> {
        let f = Fixture::new()?;
        fs::create_dir(f.0.join(ACTIVE))?;
        let note = f.0.join(ACTIVE).join("note");
        fs::write(&note, b"no tocar")?;
        assert!(ProfileStore::load_after_import_recovery(&f.0).is_err());
        assert_eq!(fs::read(note)?, b"no tocar");
        Ok(())
    }

    #[test]
    fn a_failed_or_interrupted_restore_keeps_the_current_saves() -> Result<()> {
        // Seis cambios de nombre: partidas (2), inventario (2), respaldo e índice.
        for fail_at in 1..=6 {
            for stop in [false, true] {
                let f = Fixture::new()?;
                seed_with_history(&f.0)?;
                let archive = crate::profiles::list_rollbacks(&f.0, "local")?.remove(0);
                let archive = archive.file_name().unwrap().to_str().unwrap().to_owned();
                fs::write(f.0.join("local/saves/slot"), b"avance actual")?;
                let before = live_image(&f.0)?;
                let store = ProfileStore::load(&f.0)?;
                {
                    let _guard = lock_and_recover(&f.0)?;
                    let (stage, count) =
                        super::super::prepare_restore(&f.0, "local", &archive, &store)?;
                    assert_eq!(count, 1);
                    let mut calls = 0;
                    let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        stage.commit_with(|from, to| {
                            calls += 1;
                            if calls == fail_at {
                                // Sin mensaje: simula que el proceso deja de avanzar aquí.
                                if stop {
                                    std::panic::resume_unwind(Box::new(()));
                                }
                                return Err(ErrorKind::PermissionDenied.into());
                            }
                            fs::rename(from, to)
                        })
                    }));
                    assert_eq!(attempt.is_err(), stop);
                    assert!(attempt.map_or(true, |result| result.is_err()));
                }
                assert_eq!(f.0.join(ACTIVE).exists(), stop);
                assert_eq!(
                    ProfileStore::load_after_import_recovery(&f.0)?.profiles,
                    store.profiles
                );
                ensure!(live_image(&f.0)? == before, "restore cut {fail_at} changed data");
            }
        }
        Ok(())
    }
}
