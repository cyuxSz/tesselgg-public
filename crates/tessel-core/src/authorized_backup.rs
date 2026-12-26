#![forbid(unsafe_code)]

//! Directory snapshots confined to explicitly authorized local roots.
//! Callers must keep the trees exclusively controlled during an operation:
//! portable `std` path operations cannot pin every ancestor against concurrent
//! replacement by another process. Only ordinary directories and file contents
//! are copied. Publication is a same-directory rename after verification.

use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

static OPERATIONS: Mutex<()> = Mutex::new(());
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct AuthorizedBackupRoot {
    root: PathBuf,
}

impl AuthorizedBackupRoot {
    /// The caller must supply a local directory expressly authorized by the user.
    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        let root = root.as_ref();
        if !root.is_absolute() || !local_prefix(root) {
            return Err(invalid("authorization requires an absolute local path"));
        }
        validate_components(root, true)?;
        let normalized: PathBuf = root.components().collect();
        check_ancestors(&normalized)?;
        let root = fs::canonicalize(normalized)?;
        check_ancestors(&root)?;
        Ok(Self { root })
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Copy a directory into a new directory under the authorized destination.
    /// An empty source path selects the entire authorized source directory.
    pub fn backup(
        &self,
        source: impl AsRef<Path>,
        destination_root: &Self,
        destination: impl AsRef<Path>,
    ) -> io::Result<()> {
        transfer(
            self,
            source.as_ref(),
            destination_root,
            destination.as_ref(),
        )
    }

    /// Restore a snapshot into a new directory. Existing destinations are errors.
    pub fn restore(
        &self,
        snapshot: impl AsRef<Path>,
        destination_root: &Self,
        destination: impl AsRef<Path>,
    ) -> io::Result<()> {
        transfer(
            self,
            snapshot.as_ref(),
            destination_root,
            destination.as_ref(),
        )
    }

    fn directory(&self, relative: &Path) -> io::Result<PathBuf> {
        validate_components(relative, false)?;
        let path = self.root.join(relative);
        check_ancestors(&path)?;
        let canonical = fs::canonicalize(path)?;
        if !canonical.starts_with(&self.root) {
            return Err(invalid("path outside authorized root"));
        }
        Ok(canonical)
    }
}

fn local_prefix(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        matches!(path.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn validate_components(path: &Path, absolute: bool) -> io::Result<()> {
    for component in path.components() {
        match component {
            Component::Normal(name) => validate_name(name)?,
            Component::RootDir | Component::Prefix(_) if absolute => {}
            Component::CurDir => {}
            _ => return Err(invalid("absolute path or parent traversal is forbidden")),
        }
    }
    Ok(())
}

pub(crate) fn validate_name(name: &std::ffi::OsStr) -> io::Result<()> {
    let name = name
        .to_str()
        .ok_or_else(|| invalid("invalid path encoding"))?;
    // Reject Windows stream names, device names and names which normalize to
    // another path. Apply the same snapshot name rules on every platform.
    if name.ends_with(['.', ' '])
        || name.chars().any(|c| {
            c.is_control() || matches!(c, ':' | '\\' | '/' | '<' | '>' | '"' | '|' | '?' | '*')
        })
    {
        return Err(invalid("unsafe path component"));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let numbered_device = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    if numbered_device
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
    {
        return Err(invalid("reserved path component"));
    }
    Ok(())
}

pub(crate) fn ordinary(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(invalid("reparse points are forbidden"));
        }
    }
    if metadata.file_type().is_symlink() || !(metadata.is_file() || metadata.is_dir()) {
        return Err(invalid("linked or special files are forbidden"));
    }
    Ok(metadata)
}

fn check_ancestors(path: &Path) -> io::Result<()> {
    let ancestors: Vec<_> = path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        // A Windows drive prefix without its root (C:) is drive-relative.
        if !ancestor.is_absolute() {
            continue;
        }
        if !ordinary(ancestor)?.is_dir() {
            return Err(invalid("expected an ordinary directory"));
        }
    }
    Ok(())
}

fn ensure_absent(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination exists",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn transfer(
    source_root: &AuthorizedBackupRoot,
    source: &Path,
    destination_root: &AuthorizedBackupRoot,
    destination: &Path,
) -> io::Result<()> {
    let _guard = OPERATIONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let source = source_root.directory(source)?;
    validate_components(destination, false)?;
    let name = destination
        .file_name()
        .ok_or_else(|| invalid("destination must name a new directory"))?;
    let parent = destination_root.directory(
        destination
            .parent()
            .ok_or_else(|| invalid("invalid destination parent"))?,
    )?;
    let target = parent.join(name);
    if parent.starts_with(&source) {
        return Err(invalid("destination is inside the source tree"));
    }
    ensure_absent(&target)?;
    let mut stage = Stage::new(&parent, &target)?;
    let result = (|| {
        copy_tree(&source, &stage.path)?;
        verify_tree(&source, &stage.path)?;
        check_ancestors(&parent)?;
        ensure_absent(&target)?;
        fs::rename(&stage.path, &target)?;
        stage.published = true;
        Ok(())
    })();
    if let Err(error) = result {
        stage.cleanup().map_err(|cleanup| {
            io::Error::new(
                cleanup.kind(),
                format!("{error}; stage cleanup failed: {cleanup}"),
            )
        })?;
        return Err(error);
    }
    Ok(())
}

struct Stage {
    path: PathBuf,
    published: bool,
}

impl Stage {
    /// `target` is a child of `parent`. On case-insensitive storage a name that
    /// differs only in ASCII case is the same entry, so it cannot be the stage.
    fn candidate(parent: &Path, target: &Path, number: u64) -> Option<PathBuf> {
        let name = format!(".tessel-backup-{}-{number}", std::process::id());
        let taken = target
            .file_name()
            .is_some_and(|target| target.eq_ignore_ascii_case(&name));
        (!taken).then(|| parent.join(name))
    }

    fn new(parent: &Path, target: &Path) -> io::Result<Self> {
        loop {
            let number = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
            let Some(path) = Self::candidate(parent, target, number) else {
                continue;
            };
            let builder = fs::DirBuilder::new();
            #[cfg(unix)]
            let builder = {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = builder;
                builder.mode(0o700);
                builder
            };
            match builder.create(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        published: false,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    fn cleanup(&mut self) -> io::Result<()> {
        if !self.published {
            fs::remove_dir_all(&self.path)?;
            self.published = true;
        }
        Ok(())
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

fn entries(path: &Path) -> io::Result<Vec<std::ffi::OsString>> {
    if !ordinary(path)?.is_dir() {
        return Err(invalid("expected directory"));
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(path)? {
        let name = entry?.file_name();
        validate_name(&name)?;
        names.push(name);
    }
    names.sort();
    Ok(names)
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    copy_tree_except(source, destination, &[])
}

fn entries_except(path: &Path, skip: &[&str]) -> io::Result<Vec<std::ffi::OsString>> {
    let mut names = entries(path)?;
    names.retain(|name| !skip.iter().any(|s| name == *s));
    Ok(names)
}

/// `skip` names only top-level entries of `source`.
pub(crate) fn copy_tree_except(source: &Path, destination: &Path, skip: &[&str]) -> io::Result<()> {
    for name in entries_except(source, skip)? {
        let from = source.join(&name);
        let to = destination.join(name);
        if ordinary(&from)?.is_dir() {
            fs::create_dir(&to)?;
            copy_tree(&from, &to)?;
        } else {
            let mut input = File::open(from)?;
            let mut output = File::options().write(true).create_new(true).open(to)?;
            io::copy(&mut input, &mut output)?;
            output.sync_all()?;
        }
    }
    Ok(())
}

fn verify_tree(source: &Path, destination: &Path) -> io::Result<()> {
    verify_tree_except(source, destination, &[])
}

pub(crate) fn verify_tree_except(source: &Path, destination: &Path, skip: &[&str]) -> io::Result<()> {
    let names = entries_except(source, skip)?;
    if names != entries(destination)? {
        return Err(verification_failed());
    }
    for name in names {
        let from = source.join(&name);
        let to = destination.join(name);
        let src = ordinary(&from)?;
        let dst = ordinary(&to)?;
        if src.is_dir() && dst.is_dir() {
            verify_tree(&from, &to)?;
        } else if src.is_file() && dst.is_file() && src.len() == dst.len() {
            verify_file(File::open(from)?, File::open(to)?)?;
        } else {
            return Err(verification_failed());
        }
    }
    Ok(())
}

fn verification_failed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "snapshot verification failed")
}

fn verify_file(mut source: File, mut destination: File) -> io::Result<()> {
    let mut expected = [0; 8192];
    let mut actual = [0; 8192];
    loop {
        let count = source.read(&mut expected)?;
        if count == 0 {
            return if destination.read(&mut actual[..1])? == 0 {
                Ok(())
            } else {
                Err(verification_failed())
            };
        }
        destination.read_exact(&mut actual[..count])?;
        if expected[..count] != actual[..count] {
            return Err(verification_failed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        base: PathBuf,
        source: AuthorizedBackupRoot,
        backups: AuthorizedBackupRoot,
        restored: AuthorizedBackupRoot,
    }

    impl Fixture {
        fn new() -> Self {
            let base = std::env::temp_dir().join(format!(
                "tessel-backup-test-{}-{}",
                std::process::id(),
                NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&base).unwrap();
            let root = |name| {
                let path = base.join(name);
                fs::create_dir(&path).unwrap();
                AuthorizedBackupRoot::new(path).unwrap()
            };
            let source = root("source");
            let backups = root("backups");
            let restored = root("restored");
            Self {
                base,
                source,
                backups,
                restored,
            }
        }

        fn populate(&self) {
            fs::create_dir_all(self.source.path().join("saves/empty")).unwrap();
            fs::write(
                self.source.path().join("saves/data"),
                (0..20_000).map(|i| (i % 251) as u8).collect::<Vec<_>>(),
            )
            .unwrap();
            fs::write(self.source.path().join("saves/zero"), []).unwrap();
            fs::write(self.source.path().join("other"), b"not selected").unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.base).unwrap();
        }
    }

    #[test]
    fn backup_and_restore_preserve_nested_bytes_and_empty_entries() {
        let f = Fixture::new();
        f.populate();
        f.source.backup("saves", &f.backups, "snapshot").unwrap();
        verify_tree(
            &f.source.path().join("saves"),
            &f.backups.path().join("snapshot"),
        )
        .unwrap();
        f.backups.restore("snapshot", &f.restored, "saves").unwrap();
        verify_tree(
            &f.source.path().join("saves"),
            &f.restored.path().join("saves"),
        )
        .unwrap();
        assert!(f.restored.path().join("saves/empty").is_dir());
        assert!(!f.restored.path().join("saves/other").exists());
        assert_eq!(fs::read_dir(f.restored.path()).unwrap().count(), 1);
        assert_eq!(fs::read_dir(f.backups.path()).unwrap().count(), 1);
    }

    #[test]
    fn rejects_traversal_absolute_paths_and_windows_aliases() {
        let f = Fixture::new();
        f.populate();
        for path in [
            "../source/saves",
            "saves/../saves",
            "saves:stream",
            "NUL.txt",
            "saves. ",
            "C:relative",
        ] {
            assert!(
                f.source.backup(path, &f.backups, "snapshot").is_err(),
                "{path}"
            );
            assert!(
                f.source.backup("saves", &f.backups, path).is_err(),
                "{path}"
            );
        }
        assert!(
            f.source
                .backup(f.source.path().join("saves"), &f.backups, "snapshot")
                .is_err()
        );
        assert!(
            f.source
                .backup("saves", &f.backups, f.restored.path().join("outside"))
                .is_err()
        );
        // Joining a parent component onto a Windows verbatim path can normalize
        // it before the API sees it. Supply the original traversing path.
        assert!(AuthorizedBackupRoot::new(f.base.join("source/../backups")).is_err());
        assert!(AuthorizedBackupRoot::new("relative").is_err());
        assert!(AuthorizedBackupRoot::new(f.source.path().join("other")).is_err());
        assert_eq!(fs::read_dir(f.backups.path()).unwrap().count(), 0);
        assert_eq!(fs::read_dir(f.restored.path()).unwrap().count(), 0);
    }

    #[test]
    fn existing_files_and_directories_are_never_overwritten() {
        let f = Fixture::new();
        f.populate();
        f.source.backup("saves", &f.backups, "snapshot").unwrap();
        fs::create_dir(f.restored.path().join("empty")).unwrap();
        fs::write(f.restored.path().join("existing"), b"keep").unwrap();
        for target in ["empty", "existing"] {
            assert_eq!(
                f.backups
                    .restore("snapshot", &f.restored, target)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::AlreadyExists
            );
        }
        assert!(f.source.backup("saves", &f.backups, "snapshot").is_err());
        assert_eq!(
            fs::read(f.restored.path().join("existing")).unwrap(),
            b"keep"
        );
        assert_eq!(
            fs::read_dir(f.restored.path().join("empty"))
                .unwrap()
                .count(),
            0
        );
        assert_eq!(fs::read_dir(f.restored.path()).unwrap().count(), 2);
    }

    #[test]
    fn rejects_recursive_destination_and_missing_parent() {
        let f = Fixture::new();
        f.populate();
        assert!(f.source.backup("", &f.source, "saves/copy").is_err());
        assert!(
            f.source
                .backup("saves", &f.backups, "missing/copy")
                .is_err()
        );
        assert!(!f.source.path().join("saves/copy").exists());
        assert_eq!(fs::read_dir(f.backups.path()).unwrap().count(), 0);
    }

    #[test]
    fn verification_detects_changed_bytes_and_tree_shape() {
        let f = Fixture::new();
        f.populate();
        f.source.backup("saves", &f.backups, "snapshot").unwrap();
        let original = f.source.path().join("saves");
        let copy = f.backups.path().join("snapshot");
        fs::write(copy.join("data"), vec![0; 20_000]).unwrap();
        assert_eq!(
            verify_tree(&original, &copy).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::copy(original.join("data"), copy.join("data")).unwrap();
        fs::remove_dir(copy.join("empty")).unwrap();
        assert_eq!(
            verify_tree(&original, &copy).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn stage_name_never_aliases_the_destination() {
        let parent = Path::new("parent");
        let name = format!(".tessel-backup-{}-7", std::process::id());
        for target in [name.clone(), name.to_ascii_uppercase()] {
            let target = parent.join(target);
            assert_eq!(Stage::candidate(parent, &target, 7), None);
            assert!(Stage::candidate(parent, &target, 8).is_some());
        }
    }

    #[test]
    fn failed_or_abandoned_stage_is_removed() {
        let f = Fixture::new();
        let target = f.restored.path().join("result");
        {
            let stage = Stage::new(f.restored.path(), &target).unwrap();
            fs::write(stage.path.join("partial"), b"partial").unwrap();
        }
        assert_eq!(fs::read_dir(f.restored.path()).unwrap().count(), 0);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn rejects_links_in_roots_ancestors_sources_and_destinations() {
        let f = Fixture::new();
        f.populate();
        let link = f.source.path().join("saves/z-link");
        #[cfg(unix)]
        let create_link = std::os::unix::fs::symlink::<&Path, &Path>;
        #[cfg(windows)]
        let create_link = std::os::windows::fs::symlink_dir::<&Path, &Path>;
        if let Err(error) = create_link(f.restored.path(), &link) {
            #[cfg(windows)]
            if error.raw_os_error() == Some(1314) || error.kind() == io::ErrorKind::PermissionDenied
            {
                eprintln!("symlink test unavailable: Windows symlink privilege required");
                return;
            }
            panic!("{error}");
        }
        assert!(AuthorizedBackupRoot::new(&link).is_err());
        assert!(
            f.source
                .backup("saves/z-link", &f.backups, "snapshot")
                .is_err()
        );
        assert!(f.source.backup("saves", &f.backups, "snapshot").is_err());
        assert_eq!(fs::read_dir(f.backups.path()).unwrap().count(), 0);
        create_link(f.restored.path(), &f.backups.path().join("linked")).unwrap();
        assert!(f.source.backup("", &f.backups, "linked/escape").is_err());
        assert!(f.source.backup("", &f.backups, "linked").is_err());
        assert_eq!(fs::read_dir(f.restored.path()).unwrap().count(), 0);
    }

    #[test]
    fn concurrent_publications_have_one_winner() {
        let f = Fixture::new();
        f.populate();
        std::thread::scope(|scope| {
            let first = scope.spawn(|| f.source.backup("saves", &f.backups, "snapshot"));
            let second = scope.spawn(|| f.source.backup("saves", &f.backups, "snapshot"));
            let results = [first.join().unwrap(), second.join().unwrap()];
            assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
            assert_eq!(
                results.into_iter().find_map(Result::err).unwrap().kind(),
                io::ErrorKind::AlreadyExists
            );
        });
        verify_tree(
            &f.source.path().join("saves"),
            &f.backups.path().join("snapshot"),
        )
        .unwrap();
        assert_eq!(fs::read_dir(f.backups.path()).unwrap().count(), 1);
    }
}
