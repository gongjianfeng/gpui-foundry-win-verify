//! Headless domain core for gpui-foundry-win-verify.
//!
//! This crate owns everything that does not need a window: the note domain
//! model, reversible [`edit::Edit`] operations, atomic file writes in
//! [`fsio`], per-user [`paths`], and JSON persistence in [`notes`].
//! Standard/full also provide the [`single_instance`] hand-off protocol
//! (Unix domain socket on macOS/Linux, named pipe on Windows).
//!
//! It must never depend on GPUI or on `crates/app` (see `docs/adr/0002`).
//!
//! Every module carries its own documentation and tests. Integration tests
//! live in the single `tests/it.rs` binary.

pub mod domain;
pub mod edit;
pub mod fsio;
pub mod notes;
pub mod paths;

pub mod single_instance;

/// Application identifier used for per-user data directories.
pub const APP_ID: &str = "gpui-foundry-win-verify";

/// Returns the current Unix timestamp in seconds (0 if the clock predates 1970).
#[must_use]
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
pub(crate) mod test_util {
    //! Shared temporary-directory helper for unit tests.

    use std::{
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A temporary directory removed on drop.
    pub(crate) struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        pub(crate) fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "gpui-foundry-{tag}-{}-{seq}-{nanos}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        pub(crate) fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}
