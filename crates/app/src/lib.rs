//! Desktop application for gpui-foundry-win-verify.
//!
//! The window is built on `gpui-kit`; business rules live in `app_core` so
//! they can be tested without a UI. Modules in this crate are independent of
//! each other: only [`app`] wires them together.
//!
//! - [`actions`]: the global action registry (id, label, sentence, keys, icon)
//!   that drives key bindings, menus and tooltips.
//! - [`app`]: the root view, window setup and action handlers.
//! - [`assets`]: embedded `theme.json` and `icon.svg`, layered over gpui-kit's
//!   bundled icons.
//! - [`env`]: `APP_THEME` and `APP_DRY_RUN` environment hooks.
//! - [`error_page`]: the fallback view shown when the notes file cannot load.

//! - [`about`]: About page metadata and opt-in, offline-by-default update
//!   checks.
//! - [`deep_link`]: parsing of `app://` URLs (`app://note/<id>`,
//!   `app://new?title=..&body=..`).
//! - [`history`]: undo/redo stacks over the inverse core `Edit` operations.
//! - [`i18n`]: interface languages and localized text.
//! - [`instance`]: single-instance start-up glue and the inbox that carries
//!   forwarded launches into the running window.
//! - [`keybindings`]: shortcut overrides persisted to `prefs.json`, plus the
//!   keybindings settings page.
//! - [`palette`]: the command palette over the global action registry.

//! - [`notes`]: the notes view model built on core `Edit` and `fsio`.
//! - [`settings`]: persisted preferences that preserve unknown keys.
//! - [`theme`]: light/dark palettes loaded from `assets/theme.json`.

pub mod actions;
pub mod app;
pub mod assets;
pub mod env;
pub mod error_page;

pub mod about;
pub mod deep_link;
pub mod history;
pub mod i18n;
pub mod instance;
pub mod keybindings;
pub mod palette;

pub mod notes;
pub mod settings;
pub mod theme;

pub use app::AppView;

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
                "gpui-foundry-app-{tag}-{}-{seq}-{nanos}",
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
