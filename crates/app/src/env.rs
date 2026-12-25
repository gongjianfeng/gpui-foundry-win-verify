//! Environment-variable hooks for local runs, previews and coding agents.
//!
//! [`Hooks`] reads process environment variables once at start-up so the
//! behaviour stays out of the rest of the app:
//!
//! - `APP_THEME` (`light`, `dark` or `system`) overrides the theme preference
//!   for the first frame without rewriting `settings.json`.
//! - `APP_DRY_RUN` (truthy: `1`, `true`, `yes`, `on`) runs the app without
//!   writing any file (notes, settings, keybinding overrides). Mutating
//!   actions still update the window in memory and print one
//!   `[dry-run] <action>` line per action to stderr; nothing is printed to
//!   stdout, so `gpui_kit::driver` replies stay clean.
//!
//! `APP_DATA_DIR` lives in [`app_core::paths`]; `APP_INSTANCE_SOCKET`
//! (standard/full single-instance endpoint) lives in
//! [`app_core::paths::AppPaths::instance_socket`]. This module never imports
//! its sibling app modules; `app.rs` wires it in.

use std::{env, rc::Rc};

/// Environment variable that overrides the start-up theme.
pub const THEME_VARIABLE: &str = "APP_THEME";

/// Environment variable that enables dry-run mode.
pub const DRY_RUN_VARIABLE: &str = "APP_DRY_RUN";

/// Resolved environment hooks for one app process.
#[derive(Clone)]
pub struct Hooks {
    theme: Option<String>,
    dry_run: bool,
    sink: Rc<dyn Fn(&str)>,
}

impl Hooks {
    /// Reads `APP_THEME` and `APP_DRY_RUN` from the process environment and
    /// prints dry-run lines to stderr.
    #[must_use]
    pub fn from_env() -> Self {
        Self::resolve(|key| env::var(key).ok(), |line| eprintln!("{line}"))
    }

    /// Resolves hooks from a caller-supplied environment lookup and log sink,
    /// which keeps tests independent of process globals.
    ///
    /// Unknown `APP_THEME` values are ignored (the stored preference applies)
    /// and non-truthy `APP_DRY_RUN` values disable dry-run mode.
    #[must_use]
    pub fn resolve(lookup: impl Fn(&str) -> Option<String>, sink: impl Fn(&str) + 'static) -> Self {
        let theme = lookup(THEME_VARIABLE)
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| matches!(value.as_str(), "light" | "dark" | "system"));
        let dry_run = lookup(DRY_RUN_VARIABLE).is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        });
        Self {
            theme,
            dry_run,
            sink: Rc::new(sink),
        }
    }

    /// The validated `APP_THEME` override (`light`, `dark` or `system`).
    #[must_use]
    pub fn theme(&self) -> Option<&str> {
        self.theme.as_deref()
    }

    /// Whether `APP_DRY_RUN` is enabled.
    #[must_use]
    pub fn dry_run(&self) -> bool {
        self.dry_run
    }

    /// Records a mutating action. In dry-run mode this passes
    /// `[dry-run] <action>` to the log sink; otherwise it does nothing.
    pub fn record(&self, action: &str) {
        if self.dry_run {
            (self.sink)(&format!("[dry-run] {action}"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::*;

    fn lookup<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn theme_accepts_light_dark_system_and_ignores_other_values() {
        for (raw, expected) in [
            ("dark", Some("dark")),
            (" LIGHT ", Some("light")),
            ("System", Some("system")),
            ("sepia", None),
            ("", None),
        ] {
            let hooks = Hooks::resolve(lookup(&[(THEME_VARIABLE, raw)]), |_| {});
            assert_eq!(hooks.theme(), expected, "APP_THEME={raw:?}");
        }
        assert_eq!(Hooks::resolve(lookup(&[]), |_| {}).theme(), None);
    }

    #[test]
    fn dry_run_accepts_truthy_values_only() {
        for (raw, expected) in [
            ("1", true),
            ("true", true),
            ("YES", true),
            ("on", true),
            ("0", false),
            ("false", false),
            ("", false),
        ] {
            let hooks = Hooks::resolve(lookup(&[(DRY_RUN_VARIABLE, raw)]), |_| {});
            assert_eq!(hooks.dry_run(), expected, "APP_DRY_RUN={raw:?}");
        }
        assert!(!Hooks::resolve(lookup(&[]), |_| {}).dry_run());
    }

    #[test]
    fn record_logs_only_in_dry_run_mode() {
        let lines = Rc::new(RefCell::new(Vec::new()));
        let sink = {
            let lines = Rc::clone(&lines);
            move |line: &str| lines.borrow_mut().push(line.to_owned())
        };
        let normal = Hooks::resolve(lookup(&[]), sink.clone());
        normal.record("NewNote");
        assert!(lines.borrow().is_empty());

        let dry = Hooks::resolve(lookup(&[(DRY_RUN_VARIABLE, "1")]), sink);
        dry.record("NewNote");
        dry.record("ToggleTheme");
        assert_eq!(
            *lines.borrow(),
            vec![
                "[dry-run] NewNote".to_owned(),
                "[dry-run] ToggleTheme".to_owned()
            ]
        );
    }
}
