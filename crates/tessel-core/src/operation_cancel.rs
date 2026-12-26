#![forbid(unsafe_code)]

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Debug, Clone, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn check(&self) -> Result<(), CancelledError> {
        if self.is_cancelled() {
            Err(CancelledError)
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CancelledError;

impl fmt::Display for CancelledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("operation cancelled")
    }
}

impl Error for CancelledError {}

impl From<CancelledError> for io::Error {
    fn from(error: CancelledError) -> Self {
        Self::new(io::ErrorKind::Interrupted, error)
    }
}

static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);
static PUBLISH: Mutex<()> = Mutex::new(());

/// A disposable directory for an operation that produces a new directory and
/// an owned result. The callback must confine its writes to the stage and keep
/// any updated in-memory state private until `run` returns successfully.
/// The destination's parent must remain under the caller's exclusive control.
pub struct CancellableStage {
    path: PathBuf,
    published: bool,
}

impl CancellableStage {
    /// The final cancellation check is the commit point. Cancellation after
    /// that point does not undo a successfully published directory.
    pub fn run<T>(
        token: &CancellationToken,
        destination: &Path,
        operation: impl FnOnce(&Path, &CancellationToken) -> io::Result<T>,
    ) -> io::Result<T> {
        token.check()?;
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "destination needs a parent")
            })?;
        if destination.file_name().is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid destination",
            ));
        }
        ensure_absent(destination)?;
        let mut stage = Self::create(parent, destination, token)?;

        let result = (|| {
            token.check()?;
            let output = operation(&stage.path, token)?;
            let _publish = PUBLISH
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            ensure_absent(destination)?;
            token.check()?;
            fs::rename(&stage.path, destination)?;
            stage.published = true;
            Ok(output)
        })();
        match result {
            Ok(output) => Ok(output),
            Err(error) => {
                stage.cleanup().map_err(|cleanup| {
                    io::Error::new(
                        cleanup.kind(),
                        format!("{error}; stage cleanup failed: {cleanup}"),
                    )
                })?;
                Err(error)
            }
        }
    }

    /// The destination name is not reserved: skip it, including the ASCII case
    /// variants which name the same entry on case-insensitive storage.
    fn candidate(parent: &Path, destination: &Path, number: u64) -> Option<PathBuf> {
        let name = format!(".tessel-stage-{}-{number}", std::process::id());
        let taken = destination
            .file_name()
            .is_some_and(|destination| destination.eq_ignore_ascii_case(&name));
        (!taken).then(|| parent.join(name))
    }

    fn create(parent: &Path, destination: &Path, token: &CancellationToken) -> io::Result<Self> {
        loop {
            token.check()?;
            let number = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
            let Some(path) = Self::candidate(parent, destination, number) else {
                continue;
            };
            match fs::create_dir(&path) {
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
            #[cfg(unix)]
            make_removable(&self.path)?;
            fs::remove_dir_all(&self.path)?;
            self.published = true;
        }
        Ok(())
    }
}

impl Drop for CancellableStage {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

/// Deleting an entry needs access to its directory, which the callback may have
/// restricted. Links are not followed, not even one that replaced the stage
/// itself: only the stage and the directories inside it change.
#[cfg(unix)]
fn make_removable(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !fs::symlink_metadata(directory)?.is_dir() {
        return Ok(());
    }
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            make_removable(&entry.path())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tessel-cancel-test-{}-{}",
                std::process::id(),
                NEXT_STAGE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn is_empty(&self) -> bool {
            fs::read_dir(&self.0).unwrap().next().is_none()
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn clones_share_cancellation_across_threads() {
        let token = CancellationToken::new();
        assert_eq!(token.check(), Ok(()));
        let other = token.clone();
        std::thread::spawn(move || other.cancel()).join().unwrap();
        assert!(token.is_cancelled());
        assert_eq!(token.check(), Err(CancelledError));
        token.cancel();
        assert!(!CancellationToken::new().is_cancelled());
    }

    #[test]
    fn pre_cancelled_operation_never_runs() {
        let root = TestDir::new();
        let token = CancellationToken::new();
        token.cancel();
        let result = CancellableStage::run::<()>(&token, &root.0.join("result"), |_, _| {
            panic!("operation ran")
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(root.is_empty());
    }

    #[test]
    fn cancellation_during_work_removes_files_and_discards_state() {
        let root = TestDir::new();
        let token = CancellationToken::new();
        let mut state = vec![1];
        let result = CancellableStage::run(&token, &root.0.join("result"), |path, token| {
            fs::create_dir(path.join("nested"))?;
            fs::write(path.join("nested/partial"), b"partial")?;
            let mut next = state.clone();
            next.push(2);
            token.clone().cancel();
            Ok(next)
        });
        match result {
            Ok(next) => state = next,
            Err(e) => assert_eq!(e.kind(), io::ErrorKind::Interrupted),
        }
        assert_eq!(state, vec![1]);
        assert!(root.is_empty());
    }

    #[test]
    fn cooperative_checkpoint_rolls_back() {
        let root = TestDir::new();
        let result = CancellableStage::run(
            &CancellationToken::new(),
            &root.0.join("result"),
            |path, token| {
                fs::write(path.join("partial"), b"partial")?;
                token.cancel();
                token.check()?;
                Ok(())
            },
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(root.is_empty());
    }

    #[test]
    fn errors_and_unwinding_remove_the_stage() {
        let root = TestDir::new();
        let destination = root.0.join("result");
        let token = CancellationToken::new();
        let result = CancellableStage::run::<()>(&token, &destination, |path, _| {
            fs::write(path.join("partial"), b"partial")?;
            Err(io::Error::other("failure"))
        });
        assert_eq!(result.unwrap_err().to_string(), "failure");
        assert!(root.is_empty());
        let panic = std::panic::catch_unwind(|| {
            CancellableStage::run::<()>(&token, &destination, |path, _| {
                fs::write(path.join("partial"), b"partial").unwrap();
                panic!("failure")
            })
        });
        assert!(panic.is_err());
        assert!(root.is_empty());
    }

    #[test]
    fn stage_name_never_aliases_the_destination() {
        let parent = Path::new("parent");
        let name = format!(".tessel-stage-{}-7", std::process::id());
        for destination in [name.clone(), name.to_ascii_uppercase()] {
            let destination = parent.join(destination);
            assert_eq!(CancellableStage::candidate(parent, &destination, 7), None);
            assert!(CancellableStage::candidate(parent, &destination, 8).is_some());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_stage_replaced_by_a_link_does_not_change_its_target() {
        use std::os::unix::fs::PermissionsExt;
        let root = TestDir::new();
        let outside = TestDir::new();
        fs::set_permissions(&outside.0, fs::Permissions::from_mode(0o755)).unwrap();
        let result = CancellableStage::run(
            &CancellationToken::new(),
            &root.0.join("result"),
            |path, token| {
                fs::remove_dir(path)?;
                std::os::unix::fs::symlink(&outside.0, path)?;
                token.cancel();
                Ok(())
            },
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        let mode = fs::metadata(&outside.0).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert!(root.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn restricted_directories_are_removed_on_cancel_error_and_unwind() {
        use std::os::unix::fs::PermissionsExt;
        fn restricted(path: &Path) {
            let nested = path.join("nested");
            fs::create_dir(&nested).unwrap();
            fs::write(nested.join("partial"), b"partial").unwrap();
            fs::set_permissions(&nested, fs::Permissions::from_mode(0o500)).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o500)).unwrap();
        }
        let root = TestDir::new();
        let destination = root.0.join("result");
        let cancelled =
            CancellableStage::run(&CancellationToken::new(), &destination, |path, token| {
                restricted(path);
                token.cancel();
                Ok(())
            });
        assert_eq!(cancelled.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(root.is_empty());
        let token = CancellationToken::new();
        let failed = CancellableStage::run::<()>(&token, &destination, |path, _| {
            restricted(path);
            Err(io::Error::other("failure"))
        });
        assert_eq!(failed.unwrap_err().to_string(), "failure");
        assert!(root.is_empty());
        let panic = std::panic::catch_unwind(|| {
            CancellableStage::run::<()>(&token, &destination, |path, _| {
                restricted(path);
                panic!("failure")
            })
        });
        assert!(panic.is_err());
        assert!(root.is_empty());
    }

    #[test]
    fn success_publishes_once_and_preserves_existing_destination() {
        let root = TestDir::new();
        let destination = root.0.join("result");
        let token = CancellationToken::new();
        let output = CancellableStage::run(&token, &destination, |path, _| {
            fs::write(path.join("complete"), b"complete")?;
            Ok(42)
        })
        .unwrap();
        assert_eq!(output, 42);
        let retry =
            CancellableStage::run::<()>(&token, &destination, |_, _| panic!("operation ran"));
        assert_eq!(retry.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(destination.join("complete")).unwrap(), b"complete");
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    }
}
