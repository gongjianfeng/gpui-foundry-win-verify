//! Shared helpers for the app integration tests.
#![allow(dead_code)]

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use gpui_kit::{
    App, Context, Entity, Pixels, Render, Size, TestAppContext, Window, WindowHandle, base::Root,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary directory removed on drop.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "gpui-foundry-app-it-{tag}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Temporary directory with a short path, so a Unix socket path fits `SUN_LEN`.
#[cfg(unix)]
pub struct ShortDir {
    path: PathBuf,
}

#[cfg(unix)]
impl ShortDir {
    pub fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from("/tmp").join(format!(
            "g13-app-{tag}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create short temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(unix)]
impl Drop for ShortDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Isolated single-instance endpoint for one test: a Unix socket inside a
/// short temporary directory, or a unique Windows named pipe. The endpoint
/// keeps its directory alive until it is dropped.
pub struct InstanceEndpoint {
    #[cfg(unix)]
    _dir: ShortDir,
    path: PathBuf,
}

impl InstanceEndpoint {
    /// A fresh endpoint that no other test or running app uses.
    pub fn new(tag: &str) -> Self {
        #[cfg(unix)]
        {
            let dir = ShortDir::new(tag);
            let path = dir.path().join("instance.sock");
            Self { _dir: dir, path }
        }
        #[cfg(windows)]
        {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos());
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = PathBuf::from(format!(
                r"\\.\pipe\gpui-foundry-app-it-{tag}-{}-{seq}-{nanos}",
                std::process::id()
            ));
            Self { path }
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = tag;
            Self {
                path: PathBuf::new(),
            }
        }
    }

    /// The path passed to the single-instance API.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// An endpoint the single-instance API cannot bind: a socket path under a
/// regular file on Unix, a malformed pipe path on Windows. Claiming it
/// degrades to a standalone primary instead of failing start-up.
pub fn invalid_instance_endpoint() -> InstanceEndpoint {
    #[cfg(unix)]
    {
        let dir = ShortDir::new("invalid");
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, b"not a directory").expect("write blocker file");
        let path = blocker.join("instance.sock");
        InstanceEndpoint { _dir: dir, path }
    }
    #[cfg(windows)]
    {
        InstanceEndpoint {
            path: PathBuf::from(r"\\.\pipe\gpui-foundry-app-it-invalid\bad"),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        InstanceEndpoint {
            path: PathBuf::new(),
        }
    }
}

/// Opens a test window wrapping `build`'s view in gpui-base's `Root`.
pub fn open_window<V: Render>(
    cx: &mut TestAppContext,
    size: Option<Size<Pixels>>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> (WindowHandle<Root>, Entity<V>) {
    let mut content = None;
    let build = |window: &mut Window, cx: &mut Context<Root>| {
        let view = build(window, cx);
        content = Some(view.clone());
        Root::new(view, window, cx)
    };
    let window = match size {
        Some(size) => cx.open_window(size, build),
        None => cx.add_window(build),
    };
    (window, content.expect("the window ran its builder"))
}
