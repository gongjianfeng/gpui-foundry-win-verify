//! Per-user application data paths.
//!
//! The data directory follows platform conventions: Application Support on
//! macOS, `XDG_DATA_HOME` on Linux, and Roaming `AppData` on Windows. Tests
//! and portable runs can override it with the `APP_DATA_DIR` environment
//! variable.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Resolved locations for the application's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    data_dir: PathBuf,
}

impl AppPaths {
    /// Builds paths rooted at an explicit data directory.
    #[must_use]
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: root.into(),
        }
    }

    /// Resolves the default data directory for `app_id`, honouring
    /// `APP_DATA_DIR` from the process environment.
    #[must_use]
    pub fn resolve(app_id: &str) -> Self {
        Self::resolve_with(app_id, |key| env::var_os(key))
    }

    /// Resolves the default data directory using a caller-supplied environment
    /// lookup, which keeps tests independent of process globals.
    #[must_use]
    pub fn resolve_with(app_id: &str, lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        if let Some(override_dir) = lookup("APP_DATA_DIR").filter(|value| !value.is_empty()) {
            return Self::from_root(PathBuf::from(override_dir));
        }
        Self::from_root(default_data_dir(app_id, &lookup))
    }

    /// Returns the resolved data directory.
    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Returns the path of the notes JSON file.
    #[must_use]
    pub fn notes_file(&self) -> PathBuf {
        self.data_dir.join("notes.json")
    }

    /// Returns the path of the settings JSON file.
    #[must_use]
    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    /// Returns the path of the user preferences file (`prefs.json`), which
    /// holds keyboard shortcut overrides in the standard/full presets.
    #[must_use]
    pub fn prefs_file(&self) -> PathBuf {
        self.data_dir.join("prefs.json")
    }

    /// Returns the endpoint path used for single-instance hand-off
    /// (standard/full; see [`crate::single_instance`]).
    ///
    /// On Unix this is a Unix domain socket path: `APP_INSTANCE_SOCKET`
    /// overrides it for tests and portable runs, otherwise
    /// `$XDG_RUNTIME_DIR/<app-id>.sock` is used when that directory is set
    /// (typical on Linux desktops), falling back to
    /// `<data_dir>/instance.sock`.
    ///
    /// On Windows this is a named pipe path: `APP_INSTANCE_SOCKET` must be a
    /// full `\\.\pipe\<name>` path and is used verbatim, otherwise the name is
    /// derived from `app_id` and a hash of `data_dir` as
    /// `\\.\pipe\<app-id>-<16 hex>`. `XDG_RUNTIME_DIR` is ignored.
    #[must_use]
    pub fn instance_socket(&self, app_id: &str) -> PathBuf {
        self.instance_socket_with(app_id, |key| env::var_os(key))
    }

    /// Same as [`Self::instance_socket`] with a caller-supplied environment
    /// lookup, which keeps tests independent of process globals.
    #[must_use]
    pub fn instance_socket_with(
        &self,
        app_id: &str,
        lookup: impl Fn(&str) -> Option<OsString>,
    ) -> PathBuf {
        if let Some(override_path) = lookup("APP_INSTANCE_SOCKET").filter(|value| !value.is_empty())
        {
            return PathBuf::from(override_path);
        }
        #[cfg(unix)]
        {
            if let Some(runtime_dir) = lookup("XDG_RUNTIME_DIR").filter(|value| !value.is_empty()) {
                return PathBuf::from(runtime_dir).join(format!("{app_id}.sock"));
            }
            self.data_dir.join("instance.sock")
        }
        #[cfg(windows)]
        {
            windows_pipe_path(&self.data_dir, app_id)
        }
        #[cfg(not(any(unix, windows)))]
        {
            self.data_dir.join("instance.sock")
        }
    }
}

/// Derives a per-user named pipe path from the data directory and app id.
#[cfg(windows)]
fn windows_pipe_path(data_dir: &Path, app_id: &str) -> PathBuf {
    let name = sanitize_pipe_name(app_id);
    let suffix = fnv1a64_wide(data_dir.as_os_str());
    PathBuf::from(format!(r"\\.\pipe\{name}-{suffix:016x}"))
}

/// Keeps ASCII letters, digits, `-`, `_` and `.`; replaces everything else
/// with `_` and truncates to 48 characters.
#[cfg(windows)]
fn sanitize_pipe_name(app_id: &str) -> String {
    app_id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .take(48)
        .collect()
}

/// FNV-1a 64 over the little-endian bytes of the UTF-16 code units of `path`.
///
/// Implemented locally because `DefaultHasher` is not stable across Rust
/// versions and the pipe name must stay the same across upgrades.
#[cfg(windows)]
fn fnv1a64_wide(path: &std::ffi::OsStr) -> u64 {
    use std::os::windows::ffi::OsStrExt as _;

    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for unit in path.encode_wide() {
        for byte in unit.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    hash
}

fn default_data_dir(app_id: &str, lookup: &impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let home = || lookup("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home().map_or_else(
            || PathBuf::from(".local/share").join(app_id),
            |home| home.join("Library/Application Support").join(app_id),
        )
    } else if cfg!(target_os = "windows") {
        lookup("APPDATA")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                lookup("USERPROFILE")
                    .filter(|value| !value.is_empty())
                    .map(|profile| PathBuf::from(profile).join("AppData/Roaming"))
            })
            .or_else(|| {
                home()
                    .filter(|home| !home.as_os_str().is_empty())
                    .map(|home| home.join("AppData/Roaming"))
            })
            .map_or_else(|| PathBuf::from(app_id), |base| base.join(app_id))
    } else {
        lookup("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".local/share")))
            .map_or_else(
                || PathBuf::from(".local/share").join(app_id),
                |base| base.join(app_id),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let owned: Vec<(String, OsString)> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), OsString::from(value)))
            .collect();
        move |key| {
            owned
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn from_root_derives_file_names() {
        let paths = AppPaths::from_root("/data/demo");
        assert_eq!(paths.data_dir(), Path::new("/data/demo"));
        assert_eq!(paths.notes_file(), PathBuf::from("/data/demo/notes.json"));
        assert_eq!(
            paths.settings_file(),
            PathBuf::from("/data/demo/settings.json")
        );
    }

    #[test]
    fn prefs_file_lives_next_to_settings() {
        let paths = AppPaths::from_root("/data/demo");
        assert_eq!(paths.prefs_file(), PathBuf::from("/data/demo/prefs.json"));
    }

    #[cfg(unix)]
    #[test]
    fn instance_socket_prefers_override_then_runtime_dir_then_data_dir() {
        let paths = AppPaths::from_root("/data/demo");
        let override_path = paths.instance_socket_with(
            "demo",
            env(&[
                ("APP_INSTANCE_SOCKET", "/tmp/custom.sock"),
                ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ]),
        );
        assert_eq!(override_path, PathBuf::from("/tmp/custom.sock"));
        let runtime =
            paths.instance_socket_with("demo", env(&[("XDG_RUNTIME_DIR", "/run/user/1000")]));
        assert_eq!(runtime, PathBuf::from("/run/user/1000/demo.sock"));
        let fallback = paths.instance_socket_with("demo", env(&[]));
        assert_eq!(fallback, PathBuf::from("/data/demo/instance.sock"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_instance_socket_uses_override_and_derives_pipe_names() {
        let paths = AppPaths::from_root(r"C:\Users\me\AppData\Roaming\demo");
        let override_path = paths.instance_socket_with(
            "demo",
            env(&[
                ("APP_INSTANCE_SOCKET", r"\\.\pipe\custom-pipe"),
                ("XDG_RUNTIME_DIR", r"C:\runtime"),
            ]),
        );
        assert_eq!(override_path, PathBuf::from(r"\\.\pipe\custom-pipe"));

        let derived =
            paths.instance_socket_with("demo", env(&[("XDG_RUNTIME_DIR", r"C:\runtime")]));
        let text = derived.to_str().unwrap();
        let name = text
            .strip_prefix(r"\\.\pipe\demo-")
            .unwrap_or_else(|| panic!("unexpected pipe path: {text}"));
        assert_eq!(name.len(), 16, "suffix is 16 hex digits: {name}");
        assert!(
            name.chars()
                .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_uppercase()),
            "suffix is lowercase hex: {name}"
        );

        // Same data directory: stable, and `XDG_RUNTIME_DIR` is ignored.
        assert_eq!(derived, paths.instance_socket_with("demo", env(&[])));

        // Different data directories and app ids do not collide.
        let other_data = AppPaths::from_root(r"C:\Users\me\AppData\Roaming\other");
        assert_ne!(derived, other_data.instance_socket_with("demo", env(&[])));
        assert_ne!(derived, paths.instance_socket_with("other", env(&[])));
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_names_are_sanitized_and_bounded() {
        let paths = AppPaths::from_root(r"C:\Users\me\AppData\Roaming\demo");

        let allowed = paths.instance_socket_with("demo.v1-beta_2", env(&[]));
        let allowed_text = allowed.to_str().unwrap();
        assert!(
            allowed_text.starts_with(r"\\.\pipe\demo.v1-beta_2-"),
            "got {allowed_text}"
        );

        let sanitized = paths.instance_socket_with("My App/With:Bad*Chars?", env(&[]));
        let sanitized_text = sanitized.to_str().unwrap();
        let sanitized_name = sanitized_text
            .strip_prefix(r"\\.\pipe\")
            .unwrap_or_else(|| panic!("unexpected pipe path: {sanitized_text}"));
        assert!(
            sanitized_name.starts_with("My_App_With_Bad_Chars_-"),
            "got {sanitized_name}"
        );
        assert!(!sanitized_name.contains('\\'));
        assert!(sanitized_text.len() <= 256);

        let long = paths.instance_socket_with(&"a".repeat(80), env(&[]));
        let long_text = long.to_str().unwrap();
        let long_name = long_text.strip_prefix(r"\\.\pipe\").unwrap();
        assert_eq!(long_name.len(), 48 + 1 + 16);
        assert!(!long_name.contains('\\'));
        assert!(long_text.len() <= 256);
    }

    #[cfg(windows)]
    #[test]
    fn windows_default_data_dir_falls_back_through_appdata_userprofile_home_app_id() {
        let appdata = AppPaths::resolve_with(
            "demo",
            env(&[
                ("APPDATA", r"C:\Users\me\AppData\Roaming"),
                ("USERPROFILE", r"C:\Users\me"),
                ("HOME", r"C:\Users\home"),
            ]),
        );
        assert_eq!(
            appdata.data_dir(),
            Path::new(r"C:\Users\me\AppData\Roaming\demo")
        );

        let userprofile = AppPaths::resolve_with(
            "demo",
            env(&[("USERPROFILE", r"C:\Users\me"), ("HOME", r"C:\Users\home")]),
        );
        assert_eq!(
            userprofile.data_dir(),
            Path::new(r"C:\Users\me\AppData\Roaming\demo")
        );

        let home = AppPaths::resolve_with("demo", env(&[("HOME", r"C:\Users\home")]));
        assert_eq!(
            home.data_dir(),
            Path::new(r"C:\Users\home\AppData\Roaming\demo")
        );

        let fallback = AppPaths::resolve_with("demo", env(&[]));
        assert_eq!(fallback.data_dir(), Path::new("demo"));
    }

    #[test]
    fn app_data_dir_override_wins() {
        let paths = AppPaths::resolve_with(
            "demo",
            env(&[("APP_DATA_DIR", "/custom/dir"), ("HOME", "/home/me")]),
        );
        assert_eq!(paths.data_dir(), Path::new("/custom/dir"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn macos_uses_application_support() {
        let paths = AppPaths::resolve_with("demo", env(&[("HOME", "/Users/me")]));
        assert_eq!(
            paths.data_dir(),
            Path::new("/Users/me/Library/Application Support/demo")
        );
    }

    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn linux_prefers_xdg_data_home_then_home() {
        let xdg = AppPaths::resolve_with("demo", env(&[("XDG_DATA_HOME", "/xdg")]));
        assert_eq!(xdg.data_dir(), Path::new("/xdg/demo"));
        let home = AppPaths::resolve_with("demo", env(&[("HOME", "/home/me")]));
        assert_eq!(home.data_dir(), Path::new("/home/me/.local/share/demo"));
    }
}
