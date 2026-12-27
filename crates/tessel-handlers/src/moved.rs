//! Vuelve a unir un respaldo con su juego cuando se movió de carpeta.
//!
//! Solo se miran las carpetas que ya conoce la biblioteca o la que se elija a mano. [`candidates`] y
//! [`look`] no cambian nada: dicen qué se reconoce en cada una. [`reconnect`] une el respaldo con la
//! que se confirme, sin tocar el juego. Si el juego se desinstaló, [`leftover`] dice qué queda guardado y
//! [`forget`] lo borra.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use tessel_core::store_paths::folder_id;

use crate::apply::{
    Applied, ApplyError, Away, Entry, Journal, Result, applied, backup_dir, discard, game_root, hash, load, lock,
    lock_owners, originals, read, refuse_files_of_others, save, write,
};

/// Una carpeta de juego de la biblioteca.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// El de su tienda. Un juego local no tiene: el suyo sale del nombre de la carpeta.
    pub id: Option<String>,
    pub dir: PathBuf,
}

/// Cómo está un archivo comparado con el respaldo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    /// Como lo dejó el handler.
    AsLeft,
    /// Como antes del handler.
    Original,
    /// Cambió después.
    Changed,
    Missing,
}

/// Una carpeta donde puede estar ahora el juego.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub root: PathBuf,
    /// El de la tienda que la señala, si lo hay.
    id: Option<String>,
    /// Es el mismo juego según su tienda.
    pub by_store: bool,
    /// Es la misma carpeta, que solo cambió de nombre o de sitio en su disco.
    pub by_folder: bool,
    pub files: Vec<(String, FileState)>,
}

impl Candidate {
    /// Es el mismo juego aunque ningún archivo lo diga.
    fn is_sure(&self) -> bool {
        self.by_store || self.by_folder
    }

    /// Cuántos archivos siguen como los dejó el handler. Los originales no cuentan: los tendría
    /// cualquier copia del juego.
    fn recognized(&self) -> usize {
        self.files.iter().filter(|(_, state)| *state == FileState::AsLeft).count()
    }
}

/// El id de la tienda del juego que está en esa carpeta.
pub fn store_id(game_dir: &Path, known: &[Known]) -> Option<String> {
    let root = game_root(game_dir).ok()?;
    known
        .iter()
        .filter(|known| known.id.is_some())
        .find(|known| game_root(&known.dir).is_ok_and(|dir| dir == root))
        .and_then(|known| known.id.clone())
}

/// Las carpetas conocidas donde puede estar el juego de un respaldo: las que su tienda dice que son el
/// mismo juego, la misma carpeta con otro nombre o en otro sitio y las que tienen algún archivo como lo
/// dejó el handler. Si hay varias, van todas.
pub fn candidates(away: &Away, known: &[Known], store: &Path) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = Vec::new();
    for known in known {
        // Una que no está, está en la red, es de otro respaldo o no se puede leer no sirve.
        let Ok(candidate) = compare(away, known, store) else { continue };
        if !candidate.is_sure() && candidate.recognized() == 0 {
            continue;
        }
        match found.iter_mut().find(|other| other.root == candidate.root) {
            // La misma carpeta puede salir por su tienda y como juego local.
            Some(other) if !other.by_store && candidate.id.is_some() => *other = candidate,
            Some(_) => {}
            None => found.push(candidate),
        }
    }
    found.sort_by(|a, b| {
        let first = |c: &Candidate| (!c.by_folder, !c.by_store, usize::MAX - c.recognized());
        first(a).cmp(&first(b)).then_with(|| a.root.cmp(&b.root))
    });
    found
}

/// Lo mismo con una carpeta elegida a mano. Si nada dice que sea el mismo juego, se rechaza: al
/// deshacer se escribiría sobre los archivos de otro.
pub fn look(away: &Away, game_dir: &Path, known: &[Known], store: &Path) -> Result<Candidate> {
    let chosen = Known { id: store_id(game_dir, known), dir: game_dir.to_path_buf() };
    let candidate = compare(away, &chosen, store)?;
    // Sin archivos que cambiar no hay nada que comparar ni que pisar: basta con que esté el programa.
    let only_options = candidate.files.is_empty() && has_program(away, &candidate.root);
    if candidate.is_sure() || candidate.recognized() > 0 || only_options {
        Ok(candidate)
    } else {
        Err(ApplyError::NotThisGame)
    }
}

fn has_program(away: &Away, root: &Path) -> bool {
    away.applied.launch.as_ref().is_some_and(|launch| launch.is_in(root))
}

fn compare(away: &Away, known: &Known, store: &Path) -> Result<Candidate> {
    let root = game_root(&known.dir)?;
    let journal = waiting(away, store)?;
    if let Some(own) = load(&backup_dir(store, &root), &root)?
        && !resumes(&own, &journal)
    {
        return Err(ApplyError::AlreadyApplied(own.handler));
    }
    let state = |entry: &Entry| {
        let now = match read(&root, &entry.path) {
            Ok(now) => now.map(|raw| hash(&raw)),
            Err(ApplyError::NotText(_)) => return Ok(FileState::Changed),
            Err(error) => return Err(error),
        };
        Ok(if now.as_ref() == Some(&entry.after) {
            FileState::AsLeft
        } else if now == entry.before {
            FileState::Original
        } else if now.is_some() {
            FileState::Changed
        } else {
            FileState::Missing
        })
    };
    let files = journal
        .files
        .iter()
        .map(|entry| Ok((entry.path.clone(), state(entry)?)))
        .collect::<Result<Vec<_>>>()?;
    let by_store = known.id.is_some() && known.id == journal.game;
    let by_folder = journal.folder.is_some() && folder_id(&root) == journal.folder;
    Ok(Candidate { root, id: known.id.clone(), by_store, by_folder, files })
}

/// El respaldo, si el juego sigue sin estar en su carpeta de antes.
fn waiting(away: &Away, store: &Path) -> Result<Journal> {
    if matches!(applied(&away.root, store), Ok(Some(_))) {
        return Err(ApplyError::ChangedMeanwhile(away.root.display().to_string()));
    }
    load(&away.backup, &away.root)?.ok_or(ApplyError::NotApplied)
}

/// Cierto si `own` es este mismo respaldo, que se cortó al pasar a su carpeta nueva. No basta con que
/// venga de ahí: después pudo haber otra copia en esa carpeta, y unirla pisaría los originales de esta.
fn resumes(own: &Journal, journal: &Journal) -> bool {
    let same = |entry: &Entry| {
        journal.files.iter().any(|other| {
            (&other.path, &other.before, &other.after) == (&entry.path, &entry.before, &entry.after)
        })
    };
    own.moved_from.as_ref() == Some(&journal.root)
        && own.handler == journal.handler
        && own.files.iter().all(same)
}

/// Une el respaldo con la carpeta que se enseñó y se confirmó. No toca el juego: después se puede
/// deshacer ahí como siempre. Hasta que la copia está entera en su sitio nuevo, la de antes no se borra.
pub fn reconnect(away: &Away, candidate: &Candidate, store: &Path) -> Result<()> {
    reconnect_with(away, candidate, store, || ())
}

/// `before_discard` se llama con las dos copias guardadas: las pruebas cortan ahí.
fn reconnect_with(away: &Away, candidate: &Candidate, store: &Path, before_discard: impl FnOnce()) -> Result<()> {
    let dir = backup_dir(store, &candidate.root);
    if dir == away.backup {
        return Err(ApplyError::ChangedMeanwhile(away.root.display().to_string()));
    }
    // Siempre en el mismo orden, para que dos ventanas no se esperen una a otra.
    let (first, second) = if dir < away.backup { (&dir, &away.backup) } else { (&away.backup, &dir) };
    let owners = lock_owners(store)?;
    let _locks = (lock(store, first)?, lock(store, second)?);

    let known = Known { id: candidate.id.clone(), dir: candidate.root.clone() };
    if compare(away, &known, store)? != *candidate {
        return Err(ApplyError::ChangedMeanwhile(candidate.root.display().to_string()));
    }
    let journal = waiting(away, store)?;
    refuse_files_of_others(&candidate.root, journal.files.iter().map(|entry| entry.path.as_str()), store, &[
        &away.backup,
        &dir,
    ])?;
    // Nada se copia si falta algún original.
    let originals = originals(&away.backup, &journal)?;
    fs::create_dir_all(&dir).map_err(|error| ApplyError::Failed {
        path: dir.display().to_string(),
        error: error.to_string(),
    })?;
    for (entry, original) in journal.files.iter().zip(&originals) {
        if let Some(raw) = original {
            write(&dir.join(&entry.backup), raw)?;
        }
    }
    let mut moved = journal.clone();
    moved.moved_from = Some(std::mem::replace(&mut moved.root, candidate.root.to_string_lossy().into_owned()));
    moved.folder = folder_id(&candidate.root);
    if candidate.id.is_some() {
        moved.game = candidate.id.clone();
    }
    save(&dir, &moved)?;
    drop(owners);
    before_discard();
    discard(&away.backup, &journal)?;
    moved.moved_from = None;
    save(&dir, &moved)
}

/// Lo que queda guardado de un juego que ya no está.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leftover {
    /// Cuántos originales.
    pub files: usize,
    /// Cuánto miden.
    pub bytes: u64,
}

/// Qué se borraría con el respaldo de un juego desinstalado. `None` si el juego está en otra carpeta de
/// la biblioteca, sigue en la suya o no se puede saber.
pub fn leftover(away: &Away, known: &[Known], store: &Path) -> Result<Option<Leftover>> {
    let journal = waiting(away, store)?;
    let same_game = |known: &Known| {
        // La biblioteca no guarda la ruta completa.
        let full = |dir: &Path| Some(game_root(dir.parent()?).ok()?.join(dir.file_name()?));
        known.id.is_some()
            && known.id == journal.game
            && !full(&known.dir).is_some_and(|dir| is_gone(&dir))
    };
    // La carpeta puede ser la misma aunque sus archivos no se puedan mirar. Y si no se pueden, no se sabe.
    let may_be_here = |known: &Known| {
        let Ok(root) = game_root(&known.dir) else { return false };
        (journal.folder.is_some() && folder_id(&root) == journal.folder)
            || matches!(compare(away, known, store), Err(ApplyError::UnsafePath(_) | ApplyError::Failed { .. }))
    };
    if !is_gone(&away.root) || known.iter().any(|known| same_game(known) || may_be_here(known)) || !candidates(away, known, store).is_empty() {
        return Ok(None);
    }
    let kept = journal.files.iter().filter(|entry| entry.before.is_some());
    // Uno que ya no está no se cuenta.
    let sizes: Vec<u64> = kept
        .filter_map(|entry| Some(fs::metadata(away.backup.join(&entry.backup)).ok()?.len()))
        .collect();
    Ok(Some(Leftover { files: sizes.len(), bytes: sizes.iter().sum() }))
}

/// Cierto solo si se ve la carpeta donde estaba y el juego no está en ella. Si tampoco está esa, su disco
/// puede estar desconectado, o ser otro con la misma letra. Por eso tampoco se sabe de un juego que estaba
/// suelto en la raíz de un disco: esa carpeta está siempre. La ruta tiene que ser la completa.
fn is_gone(root: &Path) -> bool {
    let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else { return false };
    if parent.parent().is_none() {
        return false;
    }
    // Una de red no se mira. Un enlace o un disco montado en una carpeta pueden llevar a otro sitio.
    let Ok(seen) = game_root(parent) else { return false };
    if seen != parent || fs::symlink_metadata(parent).map_or(true, |meta| meta.is_symlink()) {
        return false;
    }
    let missing = fs::symlink_metadata(root).is_err_and(|error| error.kind() == ErrorKind::NotFound);
    // Otra forma de mirarlo: la lista entera se tiene que poder leer.
    let listed = fs::read_dir(parent)
        .is_ok_and(|mut all| all.all(|entry| entry.is_ok_and(|entry| entry.file_name() != name)));
    missing && listed
}

/// Borra para siempre el respaldo de un juego desinstalado. `shown` es lo que se enseñó y se confirmó.
pub fn forget(away: &Away, shown: Leftover, known: &[Known], store: &Path) -> Result<()> {
    let _lock = lock(store, &away.backup)?;
    let journal = waiting(away, store)?;
    if leftover(away, known, store)? != Some(shown) || Applied::from(journal.clone()) != away.applied {
        return Err(ApplyError::ChangedMeanwhile(away.root.display().to_string()));
    }
    discard(&away.backup, &journal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        apply::{all_applied, apply, away_backups, damaged_backups, launch_options, plan, undo},
        format::Handler,
    };

    const SETUP: &str = include_str!("../ejemplos/configuracion-local.toml");
    const VIDEO: &str = "[Video]\nPantallaCompleta=1\n";
    const NET: &str = "max_jugadores 1\n";

    struct Table(tempfile::TempDir);

    impl Table {
        /// Con el handler aplicado en `juego`, que en su tienda se llama `id`.
        fn new(id: Option<&str>) -> Self {
            let table = Self(tempfile::tempdir().unwrap());
            table.game("juego");
            table.apply("juego", id);
            table
        }
        fn store(&self) -> PathBuf {
            self.0.path().join("respaldos")
        }
        fn dir(&self, name: &str) -> PathBuf {
            self.0.path().join(name)
        }
        fn root(&self, name: &str) -> PathBuf {
            self.dir(name).canonicalize().unwrap()
        }
        fn game(&self, name: &str) {
            for folder in ["bin", "config"] {
                fs::create_dir_all(self.dir(name).join(folder)).unwrap();
            }
            self.put(name, "bin/juego.exe", "exe");
            self.put(name, "config/video.ini", VIDEO);
            self.put(name, "config/red.cfg", NET);
        }
        fn put(&self, name: &str, path: &str, text: &str) {
            fs::write(self.dir(name).join(path), text).unwrap();
        }
        fn get(&self, name: &str, path: &str) -> Option<String> {
            fs::read_to_string(self.dir(name).join(path)).ok()
        }
        fn apply(&self, name: &str, id: Option<&str>) {
            let plan = plan(&Handler::parse(SETUP).unwrap(), &self.dir(name), 2).unwrap();
            apply(&plan.of_game(id.map(str::to_owned)), &self.store()).unwrap();
        }
        fn rename(&self, from: &str, to: &str) {
            fs::rename(self.dir(from), self.dir(to)).unwrap();
        }
        /// Como lo haría alguien: los archivos quedan en los dos sitios.
        fn copy(&self, from: &str, to: &str) {
            self.game(to);
            for path in ["config/video.ini", "config/red.cfg", "config/tessel.txt"] {
                self.put(to, path, &self.get(from, path).unwrap());
            }
        }
        fn away(&self) -> Away {
            let mut all = away_backups(&self.store()).unwrap();
            assert_eq!(all.len(), 1);
            all.remove(0)
        }
        fn known(&self, name: &str, id: Option<&str>) -> Known {
            Known { id: id.map(str::to_owned), dir: self.dir(name) }
        }
        fn find(&self, known: &[Known]) -> Vec<Candidate> {
            candidates(&self.away(), known, &self.store())
        }
        fn is_original(&self, name: &str) {
            assert_eq!(self.get(name, "config/video.ini").as_deref(), Some(VIDEO));
            assert_eq!(self.get(name, "config/red.cfg").as_deref(), Some(NET));
            assert_eq!(self.get(name, "config/tessel.txt"), None);
        }
        /// Se une y se deshace en la carpeta nueva.
        fn reconnect_and_undo(&self, candidate: &Candidate, name: &str) {
            let before = self.get(name, "config/red.cfg");
            reconnect(&self.away(), candidate, &self.store()).unwrap();
            assert_eq!(self.get(name, "config/red.cfg"), before, "reconectar no toca el juego");
            assert_eq!(away_backups(&self.store()), Ok(vec![]));
            assert_eq!(all_applied(&self.store()).unwrap()[0].0, self.root(name));
            assert_eq!(undo(&self.dir(name), &self.store(), false), Ok(vec![]));
            self.is_original(name);
            // No queda ninguna copia, ni en el sitio de antes.
            assert!(fs::read_dir(self.store()).unwrap().all(|entry| !entry.unwrap().path().is_dir()));
        }
    }

    #[test]
    fn a_moved_store_game_is_found_by_its_id() {
        let table = Table::new(Some("steam-620"));
        table.rename("juego", "biblioteca nueva");
        // Ni un archivo quedó igual, pero la tienda dice que es el mismo.
        table.put("biblioteca nueva", "config/video.ini", "otra cosa");
        table.put("biblioteca nueva", "config/red.cfg", NET);
        fs::remove_file(table.dir("biblioteca nueva").join("config/tessel.txt")).unwrap();
        table.game("ajeno");
        let known = [table.known("ajeno", Some("steam-10")), table.known("biblioteca nueva", Some("steam-620"))];
        let found = table.find(&known);
        assert_eq!(found.len(), 1);
        assert!(found[0].by_store);
        assert_eq!(found[0].root, table.root("biblioteca nueva"));
        let states: Vec<_> = found[0].files.iter().map(|(_, state)| *state).collect();
        assert_eq!(states, [FileState::Changed, FileState::Original, FileState::Original]);

        reconnect(&table.away(), &found[0], &table.store()).unwrap();
        // Lo que cambió no se pisa sin preguntar, tampoco aquí.
        let undo = |overwrite| undo(&table.dir("biblioteca nueva"), &table.store(), overwrite);
        assert_eq!(undo(false), Ok(vec!["config/video.ini".into()]));
        assert_eq!(undo(true), Ok(vec![]));
        table.is_original("biblioteca nueva");
    }

    #[test]
    fn a_moved_local_game_is_found_by_its_files() {
        let table = Table::new(None);
        table.rename("juego", "Juego renombrado");
        table.game("ajeno");
        let known = [table.known("ajeno", None), table.known("Juego renombrado", None)];
        let found = table.find(&known);
        assert_eq!(found.len(), 1);
        assert!(!found[0].by_store && found[0].files.iter().all(|(_, state)| *state == FileState::AsLeft));
        // Encontrarla no une nada.
        assert_eq!(all_applied(&table.store()), Ok(vec![]));
        table.reconnect_and_undo(&found[0], "Juego renombrado");
    }

    /// El handler cambia un solo archivo y el juego lo vuelve a guardar: ya nada en él lo dice.
    #[test]
    fn a_moved_folder_is_found_when_no_file_is_as_it_was_left() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        for path in ["config/video.ini", "config/red.cfg", "config/tessel.txt"] {
            table.put("movido", path, "lo guardó el juego");
        }
        let known = [table.known("movido", None)];
        // Tampoco se ofrece borrar su respaldo.
        assert_eq!(leftover(&table.away(), &known, &table.store()), Ok(None));
        let found = table.find(&known);
        assert!(found.len() == 1 && found[0].by_folder && found[0].recognized() == 0);
        reconnect(&table.away(), &found[0], &table.store()).unwrap();
        assert!(!applied(&table.dir("movido"), &table.store()).unwrap().unwrap().replaced);
        assert_eq!(undo(&table.dir("movido"), &table.store(), false).unwrap().len(), 3);
        assert_eq!(undo(&table.dir("movido"), &table.store(), true), Ok(vec![]));
        table.is_original("movido");
    }

    /// La configuración se llevó a otro sitio y en su lugar hay un enlace: sus archivos no se miran.
    #[cfg(windows)]
    #[test]
    fn a_moved_game_that_cannot_be_compared_keeps_its_backup() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        table.rename("movido/config", "configuración aparte");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([table.dir("movido").join("config"), table.dir("configuración aparte")])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let known = [table.known("movido", None)];
        assert!(table.find(&known).is_empty());
        assert_eq!(leftover(&table.away(), &known, &table.store()), Ok(None));
    }

    #[test]
    fn the_accepted_options_follow_the_game() {
        let table = Table::new(None);
        table.rename("juego", "nuevo");
        let options = || {
            let exe = table.dir("nuevo").join("bin/juego.exe");
            launch_options(&table.dir("nuevo"), &table.store(), &exe, 2)
        };
        assert_eq!(options(), Ok(None));
        let found = table.find(&[table.known("nuevo", None)]);
        reconnect(&table.away(), &found[0], &table.store()).unwrap();
        assert_eq!(options().unwrap().unwrap().options, ["-player={jugador}"]);
    }

    #[test]
    fn two_copies_are_both_shown_and_only_the_chosen_one_is_joined() {
        let table = Table::new(None);
        table.copy("juego", "copia");
        table.rename("juego", "movido");
        // La misma carpeta dos veces cuenta una.
        let known = [table.known("copia", None), table.known("movido", None), table.known("movido", None)];
        let found = table.find(&known);
        let roots: Vec<_> = found.iter().map(|found| found.root.clone()).collect();
        // Primero la que se movió: la otra solo tiene los mismos archivos.
        assert_eq!(roots, [table.root("movido"), table.root("copia")]);
        assert_eq!(away_backups(&table.store()).unwrap().len(), 1);
        let copy = table.get("copia", "config/red.cfg");
        table.reconnect_and_undo(&found[0], "movido");
        assert_eq!(table.get("copia", "config/red.cfg"), copy);
    }

    #[test]
    fn the_folder_of_another_game_is_refused() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        // Tiene los mismos archivos, con su contenido o con los originales de una copia limpia.
        table.game("ajeno");
        table.put("ajeno", "config/red.cfg", "max_jugadores 9\n");
        table.game("limpio");
        for name in ["ajeno", "limpio"] {
            assert_eq!(table.find(&[table.known(name, None)]), []);
            let result = look(&table.away(), &table.dir(name), &[], &table.store());
            assert_eq!(result, Err(ApplyError::NotThisGame), "{name}");
        }
        // Una que ya tiene su propio respaldo es de otro juego, aunque sus archivos sean iguales.
        table.apply("limpio", None);
        assert_eq!(table.find(&[table.known("limpio", None)]), []);
        assert_eq!(
            look(&table.away(), &table.dir("limpio"), &[], &table.store()),
            Err(ApplyError::AlreadyApplied("configuracion-local".into()))
        );
        assert_eq!(table.get("ajeno", "config/red.cfg").unwrap(), "max_jugadores 9\n");
    }

    #[test]
    fn a_file_changed_after_the_move_is_told_and_kept() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        let first = table.find(&[table.known("movido", None)]);
        table.put("movido", "config/red.cfg", "lo guardó el juego");
        // Ya no es lo que se enseñó.
        assert!(matches!(
            reconnect(&table.away(), &first[0], &table.store()),
            Err(ApplyError::ChangedMeanwhile(_))
        ));
        let found = table.find(&[table.known("movido", None)]);
        assert_eq!(found[0].files[1], ("config/red.cfg".into(), FileState::Changed));
        reconnect(&table.away(), &found[0], &table.store()).unwrap();
        assert_eq!(undo(&table.dir("movido"), &table.store(), false), Ok(vec!["config/red.cfg".into()]));
        assert_eq!(table.get("movido", "config/red.cfg").unwrap(), "lo guardó el juego");
        assert_eq!(undo(&table.dir("movido"), &table.store(), true), Ok(vec![]));
        table.is_original("movido");
    }

    #[test]
    fn a_missing_folder_finds_nothing_and_loses_nothing() {
        let table = Table::new(Some("steam-620"));
        table.rename("juego", "movido");
        let known = [table.known("juego", Some("steam-620")), table.known("no está", None)];
        assert_eq!(table.find(&known), []);
        assert_eq!(
            look(&table.away(), &table.dir("no está"), &known, &table.store()),
            Err(ApplyError::NoGameFolder)
        );
        // Elegida a mano sí, y si vuelve a su sitio mientras tanto ya no hace falta unirla.
        let found = look(&table.away(), &table.dir("movido"), &known, &table.store()).unwrap();
        let away = table.away();
        table.rename("movido", "juego");
        assert!(reconnect(&away, &found, &table.store()).is_err());
        assert_eq!(undo(&table.dir("juego"), &table.store(), false), Ok(vec![]));
        table.is_original("juego");
    }

    #[test]
    fn a_reconnection_cut_halfway_keeps_the_originals_and_can_be_finished() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        let (away, found) = (table.away(), table.find(&[table.known("movido", None)]));
        let cut = std::panic::catch_unwind(|| {
            reconnect_with(&away, &found[0], &table.store(), || panic!("corte"))
        });
        assert!(cut.is_err());
        // Las dos copias están enteras; la carpeta se vuelve a ofrecer para terminar.
        assert_eq!(damaged_backups(&table.store()), Ok(vec![]));
        assert_eq!(table.find(&[table.known("movido", None)]), found);
        table.reconnect_and_undo(&found[0], "movido");
    }

    #[test]
    fn an_old_move_never_replaces_the_originals_of_another_copy() {
        let table = Table::new(None);
        let before = table.root("juego").to_string_lossy().into_owned();
        table.rename("juego", "movido");
        let found = table.find(&[table.known("movido", None)]);
        reconnect(&table.away(), &found[0], &table.store()).unwrap();
        // Se cortó justo antes de apuntar que ya había terminado.
        let (root, dir) = (table.root("movido"), backup_dir(&table.store(), &table.root("movido")));
        let mut journal = load(&dir, &root).unwrap().unwrap();
        journal.moved_from = Some(before);
        save(&dir, &journal).unwrap();

        // Otra copia, con otros originales, pasa por la misma carpeta de antes y también se mueve.
        table.game("juego");
        table.put("juego", "config/red.cfg", "max_jugadores 1\notra copia\n");
        table.apply("juego", None);
        table.rename("juego", "otro sitio");
        assert_eq!(table.find(&[table.known("movido", None)]), []);
        assert_eq!(undo(&table.dir("movido"), &table.store(), false), Ok(vec![]));
        table.is_original("movido");
    }

    #[test]
    fn a_damaged_original_is_not_carried_to_the_new_folder() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        let (away, found) = (table.away(), table.find(&[table.known("movido", None)]));
        fs::write(away.backup.join("1"), "roto").unwrap();
        assert_eq!(reconnect(&away, &found[0], &table.store()), Err(ApplyError::DamagedBackup));
        assert_eq!(all_applied(&table.store()), Ok(vec![]));
        assert_eq!(table.away(), away);
    }

    #[test]
    fn a_backup_without_the_store_id_is_still_found_by_its_files() {
        let table = Table::new(None);
        table.rename("juego", "movido");
        // Los de antes y los de juegos locales no lo llevan.
        let journal = fs::read_to_string(table.away().backup.join("respaldo.toml")).unwrap();
        assert!(!journal.contains("game =") && !journal.contains("moved_from"));
        let found = table.find(&[table.known("movido", Some("steam-620"))]);
        assert!(found.len() == 1 && !found[0].by_store);
        table.reconnect_and_undo(&found[0], "movido");
    }

    #[test]
    fn the_backup_of_an_uninstalled_game_is_removed_only_as_confirmed() {
        let table = Table::new(None);
        fs::remove_dir_all(table.dir("juego")).unwrap();
        let away = table.away();
        let shown = leftover(&away, &[], &table.store()).unwrap().unwrap();
        // El archivo que creó el handler no tiene original.
        assert_eq!(shown, Leftover { files: 2, bytes: (VIDEO.len() + NET.len()) as u64 });
        // Mirar no borra nada, y confirmar otra cosa tampoco.
        let other = Leftover { files: 1, ..shown };
        assert!(matches!(forget(&away, other, &[], &table.store()), Err(ApplyError::ChangedMeanwhile(_))));
        // Tampoco si se confirmó otro respaldo que mide lo mismo.
        let mut before = away.clone();
        before.applied.mark = "otro".into();
        assert!(matches!(forget(&before, shown, &[], &table.store()), Err(ApplyError::ChangedMeanwhile(_))));
        assert_eq!(table.away(), away);

        forget(&away, shown, &[], &table.store()).unwrap();
        assert_eq!(away_backups(&table.store()), Ok(vec![]));
        assert!(!away.backup.exists());
        assert_eq!(forget(&away, shown, &[], &table.store()), Err(ApplyError::NotApplied));
    }

    #[test]
    fn a_backup_is_not_offered_for_removal_if_the_game_may_still_exist() {
        let table = Table::new(Some("steam-620"));
        let away_of = |name: &str| {
            let root = table.root(name);
            let backup = backup_dir(&table.store(), &root);
            Away { applied: applied(&root, &table.store()).unwrap().unwrap(), root, backup }
        };
        // Sigue en su carpeta.
        let away = away_of("juego");
        assert!(leftover(&away, &[], &table.store()).is_err());
        assert!(forget(&away, Leftover { files: 2, bytes: 0 }, &[], &table.store()).is_err());

        // Se movió a otra de la biblioteca: por sus archivos, o por su tienda aunque no quede ninguno.
        table.rename("juego", "movido");
        assert_eq!(leftover(&away, &[table.known("movido", None)], &table.store()), Ok(None));
        for path in ["config/video.ini", "config/red.cfg", "config/tessel.txt"] {
            fs::remove_file(table.dir("movido").join(path)).unwrap();
        }
        let store = [table.known("movido", Some("steam-620"))];
        assert_eq!(leftover(&away, &store, &table.store()), Ok(None));
        // La tienda todavía lo nombra, pero su carpeta ya no está.
        fs::remove_dir_all(table.dir("movido")).unwrap();
        // La biblioteca puede escribir la ruta de otra forma: en Windows, sin el prefijo de las completas.
        for name in ["movido", "respaldos/../movido"] {
            let store = [table.known(name, Some("steam-620"))];
            assert!(leftover(&away, &store, &table.store()).unwrap().is_some(), "{name}");
        }

        // En su sitio hay algo que no es una carpeta.
        fs::write(table.dir("juego"), "").unwrap();
        assert_eq!(leftover(&away, &[], &table.store()), Ok(None));
    }

    #[test]
    fn a_backup_is_not_offered_for_removal_if_its_disk_may_be_away() {
        let table = Table(tempfile::tempdir().unwrap());
        fs::create_dir(table.dir("disco")).unwrap();
        table.game("disco/juego");
        table.apply("disco/juego", None);
        // Con el disco fuera no está ni la carpeta de los juegos.
        table.rename("disco", "desconectado");
        let away = table.away();
        assert_eq!(leftover(&away, &[], &table.store()), Ok(None));
        let shown = Leftover { files: 2, bytes: (VIDEO.len() + NET.len()) as u64 };
        assert!(matches!(forget(&away, shown, &[], &table.store()), Err(ApplyError::ChangedMeanwhile(_))));
        // Con otro archivo en su lugar tampoco se sabe.
        fs::write(table.dir("disco"), "").unwrap();
        assert_eq!(leftover(&away, &[], &table.store()), Ok(None));
        fs::remove_file(table.dir("disco")).unwrap();

        table.rename("desconectado", "disco");
        assert_eq!(away_backups(&table.store()), Ok(vec![]));
        assert_eq!(undo(&table.dir("disco/juego"), &table.store(), false), Ok(vec![]));
        table.is_original("disco/juego");
    }

    #[test]
    fn a_game_loose_on_a_disk_is_never_taken_for_uninstalled() {
        let disk = std::env::temp_dir().canonicalize().unwrap().ancestors().last().unwrap().to_path_buf();
        assert!(disk.is_dir() && !is_gone(&disk.join("no está, tessel")) && !is_gone(&disk));
    }

    /// Sin la letra no hay forma de saber si el juego sigue en ese disco.
    #[cfg(windows)]
    #[test]
    fn a_missing_drive_is_not_an_uninstalled_game() {
        let free = ('D'..='Z').rev().find(|letter| !Path::new(&format!(r"{letter}:\\")).exists()).unwrap();
        for root in [format!(r"\\?\{free}:\Juegos\Uno"), format!(r"\\?\{free}:\Uno"), format!(r"{free}:\")] {
            assert!(!is_gone(Path::new(&root)), "{root}");
        }
        assert!(!is_gone(Path::new(r"\\servidor\juegos\uno")));
    }

    /// Un handler que solo pasa opciones no deja nada en los archivos con que reconocer el juego.
    #[test]
    fn with_only_options_the_folder_is_chosen_by_hand() {
        let table = Table(tempfile::tempdir().unwrap());
        for name in ["juego", "sin programa"] {
            fs::create_dir(table.dir(name)).unwrap();
        }
        table.put("juego", "juego.exe", "exe");
        let handler = Handler::parse(include_str!("../ejemplos/opciones-por-jugador.toml")).unwrap();
        apply(&plan(&handler, &table.dir("juego"), 2).unwrap(), &table.store()).unwrap();
        table.rename("juego", "movido");
        // Ni con que encontrarlo, si se copió a otro disco.
        fs::create_dir(table.dir("copia")).unwrap();
        table.put("copia", "juego.exe", "exe");
        let found = table.find(&[table.known("copia", None), table.known("movido", None)]);
        assert!(found.len() == 1 && found[0].by_folder && found[0].root == table.root("movido"));
        let look = |name| look(&table.away(), &table.dir(name), &[], &table.store());
        assert_eq!(look("sin programa"), Err(ApplyError::NotThisGame));
        reconnect(&table.away(), &look("copia").unwrap(), &table.store()).unwrap();
        assert_eq!(all_applied(&table.store()).unwrap()[0].0, table.root("copia"));
    }
}
