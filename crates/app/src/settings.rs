//! Persistent application settings.
//!
//! Settings are stored as a JSON object so keys written by newer versions (or
//! by hand) survive a save from this version unchanged. The file is written
//! atomically through [`app_core::fsio`].

use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
};

use app_core::fsio::{self, Faults, FsioError};
use serde_json::{Map, Value};

const THEME_KEY: &str = "theme";

/// User's appearance preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    /// Follow the operating system appearance.
    #[default]
    System,
    /// Always use the light palette.
    Light,
    /// Always use the dark palette.
    Dark,
}

impl ThemePreference {
    /// Returns the value stored in `settings.json`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// Parses a stored value, returning `None` for unknown strings.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    /// Resolves the preference to a concrete dark/light choice.
    #[must_use]
    pub const fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }

    /// Returns the next preference in the toggle cycle:
    /// `System -> Light -> Dark -> System`.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
}

/// Error from loading or saving settings.
#[derive(Debug)]
pub enum SettingsError {
    /// The underlying file operation failed.
    Io(FsioError),
    /// The file did not contain valid JSON.
    Json(serde_json::Error),
    /// The file contained JSON other than an object.
    NotAnObject,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "file error: {error}"),
            Self::Json(error) => write!(formatter, "invalid settings JSON: {error}"),
            Self::NotAnObject => write!(formatter, "settings must be a JSON object"),
        }
    }
}

impl Error for SettingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::NotAnObject => None,
        }
    }
}

impl From<FsioError> for SettingsError {
    fn from(error: FsioError) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for SettingsError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// Loaded settings backed by a JSON object.
#[derive(Debug, Clone)]
pub struct Settings {
    path: PathBuf,
    values: Map<String, Value>,
    faults: Faults,
    dry_run: bool,
}

impl Settings {
    /// Creates empty settings for `path` without reading the file.
    #[must_use]
    pub fn empty(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            values: Map::new(),
            faults: Faults::none(),
            dry_run: false,
        }
    }

    /// Loads `path`. A missing or empty file yields empty settings.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsError`] when the file cannot be read, is not valid
    /// JSON, or is not a JSON object.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, SettingsError> {
        let path = path.into();
        match fsio::read_to_string(&path)? {
            None => Ok(Self::empty(path)),
            Some(text) if text.trim().is_empty() => Ok(Self::empty(path)),
            Some(text) => {
                let value: Value = serde_json::from_str(&text)?;
                match value {
                    Value::Object(values) => Ok(Self {
                        path,
                        values,
                        faults: Faults::none(),
                        dry_run: false,
                    }),
                    _ => Err(SettingsError::NotAnObject),
                }
            }
        }
    }

    /// Replaces the save faults; intended for tests.
    #[must_use]
    pub fn with_faults(mut self, faults: Faults) -> Self {
        self.faults = faults;
        self
    }

    /// Skips writing `settings.json` when saving; used by `APP_DRY_RUN`.
    ///
    /// Changes stay in memory for the session and the file on disk keeps its
    /// previous bytes (or stays absent).
    #[must_use]
    pub fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// Returns the settings file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the theme preference, defaulting to [`ThemePreference::System`]
    /// when the key is missing or unrecognised.
    #[must_use]
    pub fn theme(&self) -> ThemePreference {
        self.values
            .get(THEME_KEY)
            .and_then(Value::as_str)
            .and_then(ThemePreference::parse)
            .unwrap_or_default()
    }

    /// Stores the theme preference.
    pub fn set_theme(&mut self, preference: ThemePreference) {
        self.set(THEME_KEY, Value::String(preference.as_str().to_owned()));
    }

    /// Stores an arbitrary JSON value under `key`.
    ///
    /// Standard/full modules (language, update checks) use this through
    /// `app.rs`; every other key, known or unknown, is preserved on save.
    pub fn set(&mut self, key: impl Into<String>, value: Value) {
        self.values.insert(key.into(), value);
    }

    /// Returns a raw value by key, including keys this version does not know.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Saves the settings atomically, preserving unknown keys.
    ///
    /// A dry-run instance (see [`Self::with_dry_run`]) writes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`SettingsError`] when serialization or the atomic write fails.
    pub fn save(&self) -> Result<(), SettingsError> {
        if self.dry_run {
            return Ok(());
        }
        let mut bytes = serde_json::to_vec_pretty(&Value::Object(self.values.clone()))?;
        bytes.push(b'\n');
        fsio::write_atomic_with(&self.path, &bytes, &self.faults)?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::test_util::TempDir;

    #[test]
    fn theme_preference_maps_to_light_and_dark() {
        assert!(!ThemePreference::System.is_dark(false));
        assert!(ThemePreference::System.is_dark(true));
        assert!(!ThemePreference::Light.is_dark(true));
        assert!(ThemePreference::Dark.is_dark(false));
        assert_eq!(ThemePreference::parse("dark"), Some(ThemePreference::Dark));
        assert_eq!(ThemePreference::parse("sepia"), None);
        assert_eq!(ThemePreference::Dark.as_str(), "dark");
    }

    #[test]
    fn theme_preference_cycles_through_system_light_dark() {
        assert_eq!(ThemePreference::System.next(), ThemePreference::Light);
        assert_eq!(ThemePreference::Light.next(), ThemePreference::Dark);
        assert_eq!(ThemePreference::Dark.next(), ThemePreference::System);
        let mut preference = ThemePreference::System;
        for _ in 0..3 {
            preference = preference.next();
        }
        assert_eq!(preference, ThemePreference::System);
    }

    #[test]
    fn missing_settings_default_to_system_theme() {
        let dir = TempDir::new("settings-missing");
        let settings = Settings::load(dir.path().join("settings.json")).unwrap();
        assert_eq!(settings.theme(), ThemePreference::System);
        assert!(
            Settings::load(dir.path().join("settings.json"))
                .unwrap()
                .get("theme")
                .is_none()
        );
    }

    #[test]
    fn saving_preserves_unknown_keys() {
        let dir = TempDir::new("settings-unknown");
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"theme":"light","future_setting":{"enabled":true},"count":3}"#,
        )
        .unwrap();
        let mut settings = Settings::load(&path).unwrap();
        assert_eq!(settings.theme(), ThemePreference::Light);
        settings.set_theme(ThemePreference::Dark);
        settings.save().unwrap();

        let reloaded = Settings::load(&path).unwrap();
        assert_eq!(reloaded.theme(), ThemePreference::Dark);
        assert_eq!(
            reloaded.get("future_setting"),
            Some(&serde_json::json!({"enabled": true}))
        );
        assert_eq!(reloaded.get("count"), Some(&serde_json::json!(3)));
    }

    #[test]
    fn set_stores_values_without_dropping_unknown_keys() {
        let dir = TempDir::new("settings-set");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"future_setting":true}"#).unwrap();
        let mut settings = Settings::load(&path).unwrap();
        settings.set("language", serde_json::json!("zh"));
        settings.save().unwrap();

        let reloaded = Settings::load(&path).unwrap();
        assert_eq!(reloaded.get("language"), Some(&serde_json::json!("zh")));
        assert_eq!(
            reloaded.get("future_setting"),
            Some(&serde_json::json!(true))
        );
    }

    #[test]
    fn invalid_files_are_rejected() {
        let dir = TempDir::new("settings-invalid");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{").unwrap();
        assert!(matches!(Settings::load(&path), Err(SettingsError::Json(_))));
        std::fs::write(&path, "[]").unwrap();
        assert!(matches!(
            Settings::load(&path),
            Err(SettingsError::NotAnObject)
        ));
    }

    #[test]
    fn full_disk_reports_an_io_error() {
        let dir = TempDir::new("settings-full");
        let settings =
            Settings::empty(dir.path().join("settings.json")).with_faults(Faults::full_disk());
        assert!(matches!(settings.save(), Err(SettingsError::Io(_))));
    }

    #[test]
    fn dry_run_save_keeps_existing_settings_bytes_and_creates_no_file() {
        let dir = TempDir::new("settings-dry-run");
        let missing = dir.path().join("missing.json");
        let mut fresh = Settings::empty(&missing).with_dry_run(true);
        fresh.set_theme(ThemePreference::Dark);
        fresh.save().unwrap();
        assert!(!missing.exists(), "dry run must not create settings.json");
        assert_eq!(fresh.theme(), ThemePreference::Dark);

        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut existing = Settings::load(&path).unwrap().with_dry_run(true);
        existing.set_theme(ThemePreference::Dark);
        existing.save().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(existing.theme(), ThemePreference::Dark);
    }
}
