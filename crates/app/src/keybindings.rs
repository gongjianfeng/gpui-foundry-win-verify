//! Keyboard shortcut settings (standard/full).
//!
//! [`Keybindings`] stores per-action key overrides in `prefs.json` through
//! [`app_core::fsio`] atomic writes. It keeps every key it does not recognise:
//! unknown top-level settings, unknown action ids and unexpected values inside
//! the `keybindings` object all survive a save.
//!
//! [`KeybindingsPage`] lists the rows supplied by `app.rs` (built from the
//! action registry, the single source of truth), shows their effective keys,
//! and lets the user rebind or reset them. Only `app.rs` wires this module to
//! actions and applies the overrides to the keymap.

use std::{
    collections::BTreeMap,
    error::Error,
    fmt,
    path::{Path, PathBuf},
    rc::Rc,
};

use app_core::fsio::{self, Faults, FsioError};
use gpui_kit::base::TestTextExt as _;
use gpui_kit::component::{ActiveTheme as _, button::Button, kbd::Kbd};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, IntoElement, Keystroke, OperatingSystem, RenderOnce,
    TestSupportExt as _, Window, div, px,
};
use serde_json::{Map, Value};

/// Key inside `prefs.json` holding the per-action overrides.
pub const KEYBINDINGS_KEY: &str = "keybindings";

/// Error from loading or saving key preferences.
#[derive(Debug)]
pub enum KeybindingsError {
    /// The underlying file operation failed.
    Io(FsioError),
    /// The file did not contain valid JSON.
    Json(serde_json::Error),
    /// The file contained JSON other than an object.
    NotAnObject,
}

impl fmt::Display for KeybindingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "file error: {error}"),
            Self::Json(error) => write!(formatter, "invalid preferences JSON: {error}"),
            Self::NotAnObject => write!(formatter, "preferences must be a JSON object"),
        }
    }
}

impl Error for KeybindingsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::NotAnObject => None,
        }
    }
}

impl From<FsioError> for KeybindingsError {
    fn from(error: FsioError) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for KeybindingsError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

/// Key overrides backed by a JSON object in `prefs.json`.
#[derive(Debug, Clone)]
pub struct Keybindings {
    path: PathBuf,
    values: Map<String, Value>,
    faults: Faults,
    dry_run: bool,
}

impl Keybindings {
    /// Creates empty preferences for `path` without reading the file.
    #[must_use]
    pub fn empty(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            values: Map::new(),
            faults: Faults::none(),
            dry_run: false,
        }
    }

    /// Loads `path`. A missing or empty file yields empty preferences.
    ///
    /// # Errors
    ///
    /// Returns [`KeybindingsError`] when the file cannot be read, is not valid
    /// JSON, or is not a JSON object.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self, KeybindingsError> {
        let path = path.into();
        match fsio::read_to_string(&path)? {
            None => Ok(Self::empty(path)),
            Some(text) if text.trim().is_empty() => Ok(Self::empty(path)),
            Some(text) => match serde_json::from_str::<Value>(&text)? {
                Value::Object(values) => Ok(Self {
                    path,
                    values,
                    faults: Faults::none(),
                    dry_run: false,
                }),
                _ => Err(KeybindingsError::NotAnObject),
            },
        }
    }

    /// Replaces the save faults; intended for tests.
    #[must_use]
    pub fn with_faults(mut self, faults: Faults) -> Self {
        self.faults = faults;
        self
    }

    /// Skips writing `prefs.json` when saving; used by `APP_DRY_RUN`.
    #[must_use]
    pub fn with_dry_run(mut self, dry_run: bool) -> Self {
        self.dry_run = dry_run;
        self
    }

    /// Returns the preferences file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the recognised overrides, ignoring unknown-shaped entries and
    /// empty key lists. The map has the same shape as the action registry's
    /// `KeyOverrides` (action id -> key strokes).
    #[must_use]
    pub fn overrides(&self) -> BTreeMap<String, Vec<String>> {
        let Some(Value::Object(map)) = self.values.get(KEYBINDINGS_KEY) else {
            return BTreeMap::new();
        };
        map.iter()
            .filter_map(|(action_id, value)| {
                let keys: Vec<String> = value
                    .as_array()?
                    .iter()
                    .filter_map(|entry| entry.as_str().map(str::to_owned))
                    .collect();
                if keys.is_empty() {
                    None
                } else {
                    Some((action_id.clone(), keys))
                }
            })
            .collect()
    }

    /// Returns the stored override for `action_id`, if any.
    #[must_use]
    pub fn override_for(&self, action_id: &str) -> Option<Vec<String>> {
        self.overrides().remove(action_id)
    }

    /// Returns true when `action_id` has an override.
    #[must_use]
    pub fn is_overridden(&self, action_id: &str) -> bool {
        self.overrides().contains_key(action_id)
    }

    /// Sets the replacement keys for `action_id`, preserving every other entry.
    pub fn set(&mut self, action_id: &str, keys: impl IntoIterator<Item = String>) {
        let keys: Vec<Value> = keys.into_iter().map(Value::String).collect();
        if let Some(Value::Object(map)) = self.values.get_mut(KEYBINDINGS_KEY) {
            map.insert(action_id.to_owned(), Value::Array(keys));
        } else {
            let mut map = Map::new();
            map.insert(action_id.to_owned(), Value::Array(keys));
            self.values
                .insert(KEYBINDINGS_KEY.to_owned(), Value::Object(map));
        }
    }

    /// Removes the override for `action_id`, preserving every other entry.
    pub fn reset(&mut self, action_id: &str) {
        if let Some(Value::Object(map)) = self.values.get_mut(KEYBINDINGS_KEY) {
            map.remove(action_id);
        }
    }

    /// Removes every override, preserving unknown top-level settings.
    pub fn reset_all(&mut self) {
        if let Some(Value::Object(map)) = self.values.get_mut(KEYBINDINGS_KEY) {
            map.clear();
        }
    }

    /// Saves the preferences atomically, preserving unknown keys.
    ///
    /// A dry-run instance (see [`Self::with_dry_run`]) writes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`KeybindingsError`] when serialization or the atomic write
    /// fails.
    pub fn save(&self) -> Result<(), KeybindingsError> {
        if self.dry_run {
            return Ok(());
        }
        let mut bytes = serde_json::to_vec_pretty(&Value::Object(self.values.clone()))?;
        bytes.push(b'\n');
        fsio::write_atomic_with(&self.path, &bytes, &self.faults)?;
        Ok(())
    }
}

/// Converts a captured keystroke into a key stroke string for `KeyBinding`.
///
/// Returns `None` for modifier-only presses and bare printable keys (which
/// would steal normal typing). `secondary-` is used for the platform's
/// secondary modifier so saved bindings stay portable across macOS and Linux.
#[must_use]
pub fn binding_from_keystroke(keystroke: &Keystroke, os: OperatingSystem) -> Option<String> {
    if keystroke.is_modifier_key() || keystroke.key.is_empty() || keystroke.key.contains('-') {
        return None;
    }
    let modifiers = keystroke.modifiers;
    if !modifiers.modified() && keystroke.key.chars().count() <= 1 {
        return None;
    }
    let mac = matches!(os, OperatingSystem::Mac | OperatingSystem::Ios);
    let secondary = if mac {
        modifiers.platform && !modifiers.control
    } else {
        modifiers.control && !modifiers.platform
    };
    let mut parts: Vec<&str> = Vec::new();
    if modifiers.function {
        parts.push("fn");
    }
    if secondary {
        parts.push("secondary");
    } else {
        if modifiers.control {
            parts.push("ctrl");
        }
        if modifiers.platform {
            parts.push("cmd");
        }
    }
    if modifiers.alt {
        parts.push("alt");
    }
    if modifiers.shift {
        parts.push("shift");
    }
    let key = keystroke.key.as_str();
    if parts.is_empty() {
        return Some(key.to_owned());
    }
    let mut binding = parts.join("-");
    binding.push('-');
    binding.push_str(key);
    Some(binding)
}

/// One row shown on the keybindings page, built by `app.rs` from the registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingRow {
    /// Action identifier.
    pub id: String,
    /// Short action label.
    pub label: String,
    /// Sentence describing the action.
    pub sentence: String,
    /// Effective key strokes.
    pub keys: Vec<String>,
    /// Whether the keys come from a user override.
    pub overridden: bool,
}

/// Labels shown on the keybindings page, supplied by `app.rs` from i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeybindingsLabels {
    /// Page title.
    pub title: &'static str,
    /// Back button label.
    pub back: &'static str,
    /// Rebind button label.
    pub rebind: &'static str,
    /// Reset button label.
    pub reset: &'static str,
    /// Rebind button label while capturing a key.
    pub press_key: &'static str,
    /// Capture prompt; `{value}` is replaced with the action label.
    pub capture: &'static str,
}

impl KeybindingsLabels {
    fn capture_text(&self, label: &str) -> String {
        self.capture.replace("{value}", label)
    }
}

/// Callback invoked with the action id of the clicked row.
pub type RowHandler = Rc<dyn Fn(&str, &ClickEvent, &mut Window, &mut App)>;
/// Callback invoked when the Back button is clicked.
pub type BackHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Full-window keybinding settings page.
#[derive(IntoElement)]
pub struct KeybindingsPage {
    rows: Vec<BindingRow>,
    capturing: Option<String>,
    status: Option<String>,
    labels: KeybindingsLabels,
    on_rebind: RowHandler,
    on_reset: RowHandler,
    on_back: BackHandler,
}

impl KeybindingsPage {
    /// Builds the page from effective rows, localized labels and handlers
    /// supplied by `app.rs`.
    #[must_use]
    pub fn new(
        rows: Vec<BindingRow>,
        capturing: Option<String>,
        status: Option<String>,
        labels: KeybindingsLabels,
        on_rebind: RowHandler,
        on_reset: RowHandler,
        on_back: BackHandler,
    ) -> Self {
        Self {
            rows,
            capturing,
            status,
            labels,
            on_rebind,
            on_reset,
            on_back,
        }
    }
}

fn render_row(
    row: BindingRow,
    capturing: Option<&str>,
    labels: &KeybindingsLabels,
    cx: &App,
    on_rebind: &RowHandler,
    on_reset: &RowHandler,
) -> AnyElement {
    let theme = cx.theme();
    let os = cx.platform_info().os;
    let is_capturing = capturing == Some(row.id.as_str());
    let display_keys = row.keys.join(" ");
    let keys: Vec<_> = row
        .keys
        .iter()
        .filter_map(|key| Keystroke::parse_with_os(key, os).ok())
        .map(|keystroke| Kbd::new(keystroke).into_any_element())
        .collect();
    let rebind_id = format!("rebind-{}", row.id);
    let reset_id = format!("reset-{}", row.id);
    let rebind_handler = on_rebind.clone();
    let rebind_action = row.id.clone();
    let reset_handler = on_reset.clone();
    let reset_action = row.id.clone();
    div()
        .id(format!("binding-{}", row.id))
        .test_support()
        .aria_label(display_keys)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(theme.border)
        .when(is_capturing, |this| this.bg(theme.muted))
        .child({
            let label = row.label.clone();
            let sentence = row.sentence;
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().test_text(label.clone()).child(label))
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .test_text(sentence.clone())
                        .child(sentence),
                )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex().items_center().gap_1().children(keys))
                .child(
                    Button::new(rebind_id)
                        .label(if is_capturing {
                            labels.press_key
                        } else {
                            labels.rebind
                        })
                        .on_click(move |event, window, cx| {
                            rebind_handler(&rebind_action, event, window, cx);
                        }),
                )
                .when(row.overridden, |this| {
                    this.child(Button::new(reset_id).label(labels.reset).on_click(
                        move |event, window, cx| {
                            reset_handler(&reset_action, event, window, cx);
                        },
                    ))
                }),
        )
        .into_any_element()
}

impl RenderOnce for KeybindingsPage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().border;
        let muted = cx.theme().muted;
        let danger = cx.theme().danger;
        let labels = self.labels;
        let capturing_label = self
            .capturing
            .as_ref()
            .and_then(|id| self.rows.iter().find(|row| &row.id == id))
            .map(|row| row.label.clone());
        let capture_prompt = capturing_label
            .as_deref()
            .map(|label| labels.capture_text(label));
        let capturing = self.capturing;
        let on_rebind = self.on_rebind;
        let on_reset = self.on_reset;
        let rows = self.rows.into_iter().map(|row| {
            render_row(
                row,
                capturing.as_deref(),
                &labels,
                cx,
                &on_rebind,
                &on_reset,
            )
        });

        let back_handler = self.on_back;
        let status = self.status;
        div()
            .size_full()
            .flex()
            .flex_col()
            .when_some(capture_prompt, |this, prompt| {
                this.child(
                    div()
                        .id("capture-indicator")
                        .test_support()
                        .aria_label(prompt.clone())
                        .px_4()
                        .py_2()
                        .bg(muted)
                        .text_sm()
                        .child(prompt),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(border)
                    .child(div().text_lg().test_text(labels.title).child(labels.title))
                    .child(Button::new("keybindings-back").label(labels.back).on_click(
                        move |event, window, cx| {
                            back_handler(event, window, cx);
                        },
                    )),
            )
            .when_some(status, |this, status| {
                this.child(
                    div()
                        .id("keybindings-status")
                        .test_support()
                        .aria_label(status.clone())
                        .px_4()
                        .py_2()
                        .text_sm()
                        .text_color(danger)
                        .child(status),
                )
            })
            .child(
                div()
                    .id("keybindings-list")
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(div().flex().flex_col().children(rows)),
            )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::test_util::TempDir;

    fn write_prefs(path: &Path, json: &str) {
        std::fs::write(path, json).unwrap();
    }

    #[test]
    fn missing_preferences_are_empty() {
        let dir = TempDir::new("keybindings-missing");
        let keybindings = Keybindings::load(dir.path().join("prefs.json")).unwrap();
        assert!(keybindings.overrides().is_empty());
        assert!(keybindings.override_for("new-note").is_none());
        assert!(!keybindings.is_overridden("new-note"));
    }

    #[test]
    fn set_and_reset_preserve_unknown_keys() {
        let dir = TempDir::new("keybindings-unknown");
        let path = dir.path().join("prefs.json");
        write_prefs(
            &path,
            r#"{
                "future_setting": {"enabled": true},
                "count": 3,
                "keybindings": {
                    "future-action": ["secondary-f9"],
                    "new-note": ["secondary-alt-n"],
                    "odd": 42
                }
            }"#,
        );
        let mut keybindings = Keybindings::load(&path).unwrap();
        assert_eq!(
            keybindings.overrides().get("new-note").map(Vec::as_slice),
            Some(&["secondary-alt-n".to_owned()][..])
        );
        assert!(!keybindings.is_overridden("delete-note"));
        assert_eq!(keybindings.override_for("delete-note"), None);
        assert!(keybindings.is_overridden("new-note"));

        keybindings.set("delete-note", ["secondary-alt-d".to_owned()]);
        keybindings.save().unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(
            saved["future_setting"],
            serde_json::json!({"enabled": true})
        );
        assert_eq!(saved["count"], serde_json::json!(3));
        assert_eq!(
            saved["keybindings"]["future-action"],
            serde_json::json!(["secondary-f9"])
        );
        assert_eq!(saved["keybindings"]["odd"], serde_json::json!(42));
        assert_eq!(
            saved["keybindings"]["new-note"],
            serde_json::json!(["secondary-alt-n"])
        );
        assert_eq!(
            saved["keybindings"]["delete-note"],
            serde_json::json!(["secondary-alt-d"])
        );

        keybindings.reset("new-note");
        keybindings.save().unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(saved["keybindings"].get("new-note").is_none());
        assert_eq!(
            saved["keybindings"]["delete-note"],
            serde_json::json!(["secondary-alt-d"])
        );
        assert_eq!(
            saved["keybindings"]["future-action"],
            serde_json::json!(["secondary-f9"])
        );
        assert_eq!(
            saved["future_setting"],
            serde_json::json!({"enabled": true})
        );
    }

    #[test]
    fn reset_all_and_foreign_shapes_are_handled() {
        let dir = TempDir::new("keybindings-shapes");
        let path = dir.path().join("prefs.json");
        write_prefs(
            &path,
            r#"{"keybindings": {"new-note": ["secondary-alt-n"], "delete-note": [], "odd": 42}, "keep": true}"#,
        );
        let mut keybindings = Keybindings::load(&path).unwrap();
        assert_eq!(
            keybindings.overrides(),
            BTreeMap::from([("new-note".to_owned(), vec!["secondary-alt-n".to_owned()])]),
            "empty override arrays are ignored"
        );
        assert!(!keybindings.is_overridden("delete-note"));
        keybindings.set("delete-note", ["secondary-alt-d".to_owned()]);
        keybindings.save().unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["keybindings"]["odd"], serde_json::json!(42));
        assert_eq!(saved["keep"], serde_json::json!(true));

        keybindings.reset_all();
        keybindings.save().unwrap();
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["keybindings"], serde_json::json!({}));
        assert_eq!(saved["keep"], serde_json::json!(true));
    }

    #[test]
    fn invalid_files_and_full_disk_are_reported() {
        let dir = TempDir::new("keybindings-invalid");
        let path = dir.path().join("prefs.json");
        std::fs::write(&path, "{").unwrap();
        assert!(matches!(
            Keybindings::load(&path),
            Err(KeybindingsError::Json(_))
        ));
        std::fs::write(&path, "[]").unwrap();
        assert!(matches!(
            Keybindings::load(&path),
            Err(KeybindingsError::NotAnObject)
        ));

        let full =
            Keybindings::empty(dir.path().join("full.json")).with_faults(Faults::full_disk());
        assert!(matches!(full.save(), Err(KeybindingsError::Io(_))));
    }

    #[test]
    fn captured_keystrokes_map_to_portable_bindings() {
        let mac = OperatingSystem::Mac;
        let linux = OperatingSystem::Linux;
        let on_mac = Keystroke::parse_with_os("secondary-alt-n", mac).unwrap();
        assert_eq!(
            binding_from_keystroke(&on_mac, mac).as_deref(),
            Some("secondary-alt-n")
        );
        let explicit = Keystroke::parse_with_os("ctrl-alt-n", mac).unwrap();
        assert_eq!(
            binding_from_keystroke(&explicit, mac).as_deref(),
            Some("ctrl-alt-n")
        );
        let on_linux = Keystroke::parse_with_os("secondary-alt-n", linux).unwrap();
        assert_eq!(
            binding_from_keystroke(&on_linux, linux).as_deref(),
            Some("secondary-alt-n")
        );
        let bare = Keystroke::parse_with_os("n", mac).unwrap();
        assert_eq!(binding_from_keystroke(&bare, mac), None);
        let modifier = Keystroke::parse_with_os("shift", mac).unwrap();
        assert_eq!(binding_from_keystroke(&modifier, mac), None);
    }

    #[test]
    fn dry_run_save_skips_prefs_and_keeps_existing_bytes() {
        let dir = TempDir::new("keybindings-dry-run");
        let missing = dir.path().join("missing.json");
        let mut fresh = Keybindings::empty(&missing).with_dry_run(true);
        fresh.set("new-note", ["secondary-alt-n".to_owned()]);
        fresh.save().unwrap();
        assert!(!missing.exists(), "dry run must not create prefs.json");
        assert_eq!(
            fresh.override_for("new-note"),
            Some(vec!["secondary-alt-n".to_owned()])
        );

        let path = dir.path().join("prefs.json");
        std::fs::write(&path, r#"{"keybindings":{},"future":true}"#).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut existing = Keybindings::load(&path).unwrap().with_dry_run(true);
        existing.set("new-note", ["secondary-alt-n".to_owned()]);
        existing.save().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(existing.is_overridden("new-note"));
    }
}
