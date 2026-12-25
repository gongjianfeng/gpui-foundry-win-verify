//! Atomic file writes with injectable faults.
//!
//! [`write_atomic_with`] writes to a temporary file in the destination
//! directory, flushes it to disk, and renames it over the target, so readers
//! never observe a partially written file. Tests can inject disk-full, I/O and
//! slow-disk faults without changing real filesystem behaviour.

use std::{
    error::Error,
    fmt,
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

/// A fault injected at one step of an atomic write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    /// Simulates a full disk.
    FullDisk,
    /// Simulates an I/O error of the given kind.
    Io(io::ErrorKind),
    /// Simulates a slow disk by sleeping before the step runs.
    Slow(Duration),
}

/// Faults injected into the write, sync and rename steps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Faults {
    /// Fault applied before the temporary file is written.
    pub write: Option<Fault>,
    /// Fault applied before the file is flushed to disk.
    pub sync: Option<Fault>,
    /// Fault applied before the temporary file is renamed over the target.
    pub rename: Option<Fault>,
}

impl Faults {
    /// No injected faults.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            write: None,
            sync: None,
            rename: None,
        }
    }

    /// Fails the write step as if the disk were full.
    #[must_use]
    pub fn full_disk() -> Self {
        Self {
            write: Some(Fault::FullDisk),
            sync: None,
            rename: None,
        }
    }

    /// Fails the sync step with an I/O error of `kind`.
    #[must_use]
    pub fn io_on_sync(kind: io::ErrorKind) -> Self {
        Self {
            write: None,
            sync: Some(Fault::Io(kind)),
            rename: None,
        }
    }

    /// Delays the write step by `delay`.
    #[must_use]
    pub fn slow_write(delay: Duration) -> Self {
        Self {
            write: Some(Fault::Slow(delay)),
            sync: None,
            rename: None,
        }
    }
}

/// Error from a file operation.
#[derive(Debug)]
pub enum FsioError {
    /// The disk is full (injected).
    FullDisk {
        /// Path being written.
        path: PathBuf,
    },
    /// An underlying I/O error.
    Io {
        /// Operation that failed (`open`, `write`, `sync`, `rename`, ...).
        op: &'static str,
        /// Path involved in the failed operation.
        path: PathBuf,
        /// Underlying error.
        source: io::Error,
    },
}

impl fmt::Display for FsioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FullDisk { path } => {
                write!(formatter, "disk full while writing {}", path.display())
            }
            Self::Io { op, path, source } => {
                write!(formatter, "{op} failed for {}: {source}", path.display())
            }
        }
    }
}

impl Error for FsioError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::FullDisk { .. } => None,
        }
    }
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn io_error(op: &'static str, path: &Path, source: io::Error) -> FsioError {
    FsioError::Io {
        op,
        path: path.to_path_buf(),
        source,
    }
}

fn inject(fault: Option<&Fault>, op: &'static str, path: &Path) -> Result<(), FsioError> {
    match fault {
        Some(Fault::FullDisk) => Err(FsioError::FullDisk {
            path: path.to_path_buf(),
        }),
        Some(Fault::Io(kind)) => Err(io_error(
            op,
            path,
            io::Error::new(*kind, "injected I/O fault"),
        )),
        Some(Fault::Slow(delay)) => {
            thread::sleep(*delay);
            Ok(())
        }
        None => Ok(()),
    }
}

/// Writes `bytes` atomically without injected faults.
///
/// # Errors
///
/// Returns [`FsioError`] when creating the parent directory, writing the
/// temporary file, syncing it, or renaming it over `path` fails.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), FsioError> {
    write_atomic_with(path, bytes, &Faults::none())
}

/// Writes `bytes` atomically, injecting the faults configured in `faults`.
///
/// The data is written to a temporary sibling file, synced, and renamed over
/// `path`. On failure the temporary file is removed and any previous content
/// of `path` is left untouched.
///
/// # Errors
///
/// Returns [`FsioError`] when the injected fault triggers or when an
/// underlying filesystem operation fails.
pub fn write_atomic_with(path: &Path, bytes: &[u8], faults: &Faults) -> Result<(), FsioError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| io_error("create_dir", parent, error))?;

    let file_name = path
        .file_name()
        .ok_or_else(|| {
            io_error(
                "path",
                path,
                io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"),
            )
        })?
        .to_string_lossy()
        .into_owned();
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_path = parent.join(format!(".{file_name}.{}.{seq}.tmp", std::process::id()));

    let result = write_temp_and_rename(path, &temp_path, bytes, faults);
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

fn write_temp_and_rename(
    path: &Path,
    temp_path: &Path,
    bytes: &[u8],
    faults: &Faults,
) -> Result<(), FsioError> {
    inject(faults.write.as_ref(), "write", path)?;
    let mut file = File::create(temp_path).map_err(|error| io_error("create", temp_path, error))?;
    file.write_all(bytes)
        .map_err(|error| io_error("write", temp_path, error))?;
    inject(faults.sync.as_ref(), "sync", path)?;
    file.sync_all()
        .map_err(|error| io_error("sync", temp_path, error))?;
    drop(file);

    inject(faults.rename.as_ref(), "rename", path)?;
    fs::rename(temp_path, path).map_err(|error| io_error("rename", path, error))?;
    if let Some(parent) = path.parent() {
        sync_parent(parent);
    }
    Ok(())
}

#[cfg(unix)]
fn sync_parent(parent: &Path) {
    // Best effort: directory fsync makes the rename durable on Unix, but some
    // filesystems reject it, so failure is not reported.
    if let Ok(dir) = File::open(parent) {
        let _ = dir.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_parent(_parent: &Path) {}

/// Reads a UTF-8 text file, returning `None` when the file does not exist.
///
/// # Errors
///
/// Returns [`FsioError`] for I/O errors other than "not found".
pub fn read_to_string(path: &Path) -> Result<Option<String>, FsioError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error("read", path, error)),
    }
}

/// Removes a file, treating a missing file as success.
///
/// # Errors
///
/// Returns [`FsioError`] when the file exists but cannot be removed.
pub fn remove_file_if_exists(path: &Path) -> Result<(), FsioError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(io_error("remove", path, error)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::test_util::TempDir;

    fn temp_files(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn writes_and_replaces_content_atomically() {
        let dir = TempDir::new("fsio-write");
        let target = dir.path().join("data.json");
        write_atomic(&target, b"first").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"first");
        write_atomic(&target, b"second").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"second");
        assert_eq!(temp_files(dir.path()), vec!["data.json"]);
        assert_eq!(fs::read_to_string(target).unwrap(), "second");
    }

    #[test]
    fn creates_missing_parent_directories() {
        let dir = TempDir::new("fsio-parent");
        let target = dir.path().join("nested/deeper/file.txt");
        write_atomic(&target, b"ok").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "ok");
    }

    #[test]
    fn full_disk_keeps_the_previous_file_and_cleans_up() {
        let dir = TempDir::new("fsio-full");
        let target = dir.path().join("data.txt");
        write_atomic(&target, b"old").unwrap();
        let error = write_atomic_with(&target, b"new", &Faults::full_disk()).unwrap_err();
        assert!(matches!(error, FsioError::FullDisk { .. }));
        assert_eq!(fs::read_to_string(&target).unwrap(), "old");
        assert_eq!(temp_files(dir.path()), vec!["data.txt"]);
    }

    #[test]
    fn io_fault_on_sync_keeps_the_previous_file() {
        let dir = TempDir::new("fsio-sync");
        let target = dir.path().join("data.txt");
        write_atomic(&target, b"old").unwrap();
        let error = write_atomic_with(&target, b"new", &Faults::io_on_sync(io::ErrorKind::Other))
            .unwrap_err();
        match error {
            FsioError::Io { op, source, .. } => {
                assert_eq!(op, "sync");
                assert_eq!(source.kind(), io::ErrorKind::Other);
            }
            FsioError::FullDisk { .. } => panic!("expected an I/O error"),
        }
        assert_eq!(fs::read_to_string(&target).unwrap(), "old");
        assert_eq!(temp_files(dir.path()), vec!["data.txt"]);
    }

    #[test]
    fn slow_disk_delays_the_write_step() {
        let dir = TempDir::new("fsio-slow");
        let target = dir.path().join("data.txt");
        let delay = Duration::from_millis(20);
        let started = Instant::now();
        write_atomic_with(&target, b"slow", &Faults::slow_write(delay)).unwrap();
        assert!(started.elapsed() >= delay);
        assert_eq!(fs::read_to_string(&target).unwrap(), "slow");
    }

    #[test]
    fn missing_files_are_reported_as_none_and_ignored_on_remove() {
        let dir = TempDir::new("fsio-missing");
        let missing = dir.path().join("absent.txt");
        assert!(read_to_string(&missing).unwrap().is_none());
        remove_file_if_exists(&missing).unwrap();
    }
}
