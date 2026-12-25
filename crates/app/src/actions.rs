//! Global action registry.
//!
//! [`ACTIONS`] is the single source of truth for every application action:
//! identifier, label, sentence, key bindings and icon. Key bindings, the
//! application menu and button tooltips are all derived from it, so adding an
//! action means adding one entry and one handler in [`crate::app`].

use gpui_kit::{Action, App, KeyBinding, Menu, MenuItem};

use std::collections::BTreeMap;

gpui_kit::actions!(
    notes,
    [
        NewNote,
        DeleteNote,
        ToggleTheme,
        Quit,
        OpenPalette,
        ClosePalette,
        OpenKeybindings,
        Undo,
        Redo,
        ToggleLanguage,
        OpenAbout,
        CheckUpdates,
    ]
);

/// Identifier of the "New Note" action.
pub const NEW_NOTE: &str = "new-note";
/// Identifier of the "Delete Note" action.
pub const DELETE_NOTE: &str = "delete-note";
/// Identifier of the "Toggle Theme" action.
pub const TOGGLE_THEME: &str = "toggle-theme";
/// Identifier of the "Quit" action.
pub const QUIT: &str = "quit";

/// Identifier of the "Command Palette" action.
pub const OPEN_PALETTE: &str = "open-palette";
/// Identifier of the "Close Command Palette" action.
pub const CLOSE_PALETTE: &str = "close-palette";
/// Identifier of the "Keyboard Shortcuts" action.
pub const OPEN_KEYBINDINGS: &str = "open-keybindings";
/// Identifier of the "Undo" action.
pub const UNDO: &str = "undo";
/// Identifier of the "Redo" action.
pub const REDO: &str = "redo";
/// Identifier of the "Switch Language" action.
pub const TOGGLE_LANGUAGE: &str = "toggle-language";
/// Identifier of the "About" action.
pub const OPEN_ABOUT: &str = "open-about";
/// Identifier of the "Check for Updates" action.
pub const CHECK_UPDATES: &str = "check-updates";

/// One action's metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionDef {
    /// Stable identifier used by tests, handlers and menus.
    pub id: &'static str,
    /// Short label shown on buttons and in menus.
    pub label: &'static str,
    /// Sentence describing what the action does, shown in tooltips.
    pub sentence: &'static str,
    /// Key strokes in GPUI syntax (`secondary-n` resolves to Cmd on macOS and
    /// Ctrl elsewhere).
    pub keys: &'static [&'static str],
    /// Lucide icon name.
    pub icon: &'static str,
}

/// Every application action, in menu order.
pub const ACTIONS: &[ActionDef] = &[
    ActionDef {
        id: NEW_NOTE,
        label: "New Note",
        sentence: "Create a new note",
        keys: &["secondary-n"],
        icon: "file-plus",
    },
    ActionDef {
        id: DELETE_NOTE,
        label: "Delete Note",
        sentence: "Delete the selected note",
        keys: &["secondary-shift-d"],
        icon: "trash-2",
    },
    ActionDef {
        id: TOGGLE_THEME,
        label: "Toggle Theme",
        sentence: "Switch between light and dark appearance",
        keys: &["secondary-shift-l"],
        icon: "sun-moon",
    },
    ActionDef {
        id: QUIT,
        label: "Quit",
        sentence: "Quit the application",
        keys: &["secondary-q"],
        icon: "log-out",
    },
    ActionDef {
        id: OPEN_PALETTE,
        label: "Command Palette",
        sentence: "Open the command palette",
        keys: &["secondary-shift-p"],
        icon: "command",
    },
    ActionDef {
        id: CLOSE_PALETTE,
        label: "Close Command Palette",
        sentence: "Close the command palette",
        keys: &["escape"],
        icon: "x",
    },
    ActionDef {
        id: OPEN_KEYBINDINGS,
        label: "Keyboard Shortcuts",
        sentence: "Customize keyboard shortcuts",
        keys: &["secondary-,"],
        icon: "keyboard",
    },
    ActionDef {
        id: UNDO,
        label: "Undo",
        sentence: "Undo the last change",
        keys: &["secondary-z"],
        icon: "undo-2",
    },
    ActionDef {
        id: REDO,
        label: "Redo",
        sentence: "Redo the last undone change",
        keys: &["secondary-shift-z"],
        icon: "redo-2",
    },
    ActionDef {
        id: TOGGLE_LANGUAGE,
        label: "Switch Language",
        sentence: "Switch the interface language",
        keys: &[],
        icon: "languages",
    },
    ActionDef {
        id: OPEN_ABOUT,
        label: "About",
        sentence: "Open the About page",
        keys: &[],
        icon: "info",
    },
    ActionDef {
        id: CHECK_UPDATES,
        label: "Check for Updates",
        sentence: "Check for application updates",
        keys: &[],
        icon: "refresh-cw",
    },
];

/// Looks up an action definition by identifier.
#[must_use]
pub fn def(id: &str) -> Option<&'static ActionDef> {
    ACTIONS.iter().find(|def| def.id == id)
}

/// Returns the label for `id`, falling back to the identifier itself.
#[must_use]
pub fn label(id: &str) -> &str {
    def(id).map_or(id, |def| def.label)
}

/// Returns a tooltip combining the sentence and the primary key binding.
#[must_use]
pub fn tooltip(id: &str) -> String {
    def(id).map_or_else(
        || id.to_owned(),
        |def| {
            def.keys.first().map_or_else(
                || def.sentence.to_owned(),
                |key| format!("{} ({key})", def.sentence),
            )
        },
    )
}

/// Returns the concrete GPUI action for `id`.
#[must_use]
pub fn action_for(id: &str) -> Option<Box<dyn Action>> {
    match id {
        NEW_NOTE => Some(Box::new(NewNote)),
        DELETE_NOTE => Some(Box::new(DeleteNote)),
        TOGGLE_THEME => Some(Box::new(ToggleTheme)),
        QUIT => Some(Box::new(Quit)),

        OPEN_PALETTE => Some(Box::new(OpenPalette)),
        CLOSE_PALETTE => Some(Box::new(ClosePalette)),
        OPEN_KEYBINDINGS => Some(Box::new(OpenKeybindings)),
        UNDO => Some(Box::new(Undo)),
        REDO => Some(Box::new(Redo)),
        TOGGLE_LANGUAGE => Some(Box::new(ToggleLanguage)),
        OPEN_ABOUT => Some(Box::new(OpenAbout)),
        CHECK_UPDATES => Some(Box::new(CheckUpdates)),

        _ => None,
    }
}

/// Builds key bindings from the registry.
///
/// `secondary-` keys are resolved against the host operating system.
#[must_use]
pub fn bindings(cx: &App) -> Vec<KeyBinding> {
    ACTIONS
        .iter()
        .flat_map(|def| {
            let action = action_for(def.id);
            def.keys.iter().filter_map(move |key| {
                let action = action.as_ref()?.boxed_clone();
                KeyBinding::load(key, action, None, true, None, cx).ok()
            })
        })
        .collect()
}

/// User key overrides: action id -> replacement key strokes.
pub type KeyOverrides = BTreeMap<String, Vec<String>>;

/// Returns the effective keys for `def`: the non-empty override when present,
/// otherwise the registry defaults.
///
/// An empty override list is treated like no override, so a malformed
/// `"new-note": []` entry in `prefs.json` falls back to the default keys.
#[must_use]
pub fn effective_keys(def: &ActionDef, overrides: &KeyOverrides) -> Vec<String> {
    overrides
        .get(def.id)
        .filter(|keys| !keys.is_empty())
        .cloned()
        .unwrap_or_else(|| def.keys.iter().map(|key| (*key).to_owned()).collect())
}

fn unbind_key(cx: &App, action: &dyn Action, key: &str) -> Option<KeyBinding> {
    let name = action.name().to_owned();
    KeyBinding::load(
        key,
        Box::new(gpui_kit::Unbind(name.into())),
        None,
        true,
        None,
        cx,
    )
    .ok()
}

fn override_bindings(cx: &App, previous: &KeyOverrides, next: &KeyOverrides) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();
    for def in ACTIONS {
        let Some(action) = action_for(def.id) else {
            continue;
        };
        let previous_keys = effective_keys(def, previous);
        let next_keys = effective_keys(def, next);
        for key in &next_keys {
            if let Ok(binding) = KeyBinding::load(key, action.boxed_clone(), None, true, None, cx) {
                bindings.push(binding);
            }
        }
        let mut stale: Vec<&str> = def.keys.to_vec();
        for key in &previous_keys {
            if !stale.contains(&key.as_str()) {
                stale.push(key.as_str());
            }
        }
        for key in stale {
            if next_keys.iter().any(|active| active == key) {
                continue;
            }
            if let Some(unbind) = unbind_key(cx, action.as_ref(), key) {
                bindings.push(unbind);
            }
        }
    }
    bindings
}

/// Builds key bindings from the registry with user overrides applied.
///
/// Each overridden action uses its replacement keys; its defaults that are no
/// longer effective are unbound.
#[must_use]
pub fn bindings_with_overrides(cx: &App, overrides: &KeyOverrides) -> Vec<KeyBinding> {
    override_bindings(cx, &KeyOverrides::new(), overrides)
}

/// Applies a change from `previous` to `next` overrides at runtime.
///
/// New bindings are appended after the defaults so they take precedence, and
/// keys that are no longer effective are unbound for the affected action.
pub fn apply_overrides(cx: &mut App, previous: &KeyOverrides, next: &KeyOverrides) {
    let bindings = override_bindings(cx, previous, next);
    cx.bind_keys(bindings);
}

/// Registers key bindings (with overrides) and application menus for `app_name`.
pub fn register_with_overrides(cx: &mut App, app_name: &str, overrides: &KeyOverrides) {
    let bindings = bindings_with_overrides(cx, overrides);
    cx.bind_keys(bindings);
    cx.set_menus(menus(app_name));
}

/// Titles of the built-in menus, supplied by the caller so the interface
/// language can localize them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuTitles {
    /// Title of the Edit menu.
    pub edit: String,
    /// Title of the View menu (standard/full).
    pub view: String,
    /// Title of the Help menu (standard/full).
    pub help: String,
}

impl Default for MenuTitles {
    fn default() -> Self {
        Self {
            edit: "Edit".to_owned(),
            view: "View".to_owned(),
            help: "Help".to_owned(),
        }
    }
}

/// Builds the application menu from the registry with caller-supplied titles
/// and item labels.
///
/// `label` maps each [`ActionDef`] to the text shown for its menu item, which
/// lets standard/full localize the menu through the i18n module. [`menus`]
/// uses the English defaults.
#[must_use]
pub fn menus_with(
    app_name: &str,
    titles: &MenuTitles,
    label: &dyn Fn(&ActionDef) -> String,
) -> Vec<Menu> {
    let item = |id: &str| -> Option<MenuItem> {
        let def = def(id)?;
        let action = action_for(id)?;
        Some(MenuItem::Action {
            name: label(def).into(),
            action,
            os_action: None,
            checked: false,
            disabled: false,
        })
    };
    let menus = vec![
        Menu::new(app_name.to_owned()).items(
            [
                item(NEW_NOTE),
                item(TOGGLE_THEME),
                Some(MenuItem::separator()),
                item(QUIT),
            ]
            .into_iter()
            .flatten(),
        ),
        Menu::new(titles.edit.clone()).items(
            [
                item(UNDO),
                item(REDO),
                Some(MenuItem::separator()),
                item(DELETE_NOTE),
            ]
            .into_iter()
            .flatten(),
        ),
    ];

    let mut menus = menus;
    menus.push(
        Menu::new(titles.view.clone()).items(
            [
                item(OPEN_PALETTE),
                item(CLOSE_PALETTE),
                Some(MenuItem::separator()),
                item(OPEN_KEYBINDINGS),
                item(TOGGLE_LANGUAGE),
            ]
            .into_iter()
            .flatten(),
        ),
    );
    menus.push(
        Menu::new(titles.help.clone()).items(
            [item(OPEN_ABOUT), item(CHECK_UPDATES)]
                .into_iter()
                .flatten(),
        ),
    );

    menus
}

/// Builds the application menu from the registry with English labels.
#[must_use]
pub fn menus(app_name: &str) -> Vec<Menu> {
    menus_with(app_name, &MenuTitles::default(), &|def| {
        def.label.to_owned()
    })
}

/// Registers key bindings and application menus for `app_name`.
pub fn register(cx: &mut App, app_name: &str) {
    register_with_overrides(cx, app_name, &KeyOverrides::new());
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_keys_and_labels_are_unique_and_complete() {
        let mut ids: Vec<_> = ACTIONS.iter().map(|def| def.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), ACTIONS.len());

        let mut keys: Vec<_> = ACTIONS.iter().flat_map(|def| def.keys).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            ACTIONS.iter().map(|def| def.keys.len()).sum::<usize>()
        );

        for def in ACTIONS {
            assert!(!def.label.is_empty(), "{} has a label", def.id);
            assert!(!def.sentence.is_empty(), "{} has a sentence", def.id);
            assert!(!def.icon.is_empty(), "{} has an icon", def.id);
            assert!(action_for(def.id).is_some(), "{} has an action", def.id);
        }
    }

    #[test]
    fn tooltips_and_labels_come_from_the_registry() {
        assert_eq!(label(NEW_NOTE), "New Note");
        assert_eq!(tooltip(NEW_NOTE), "Create a new note (secondary-n)");
        assert_eq!(label("missing"), "missing");
    }

    #[test]
    fn effective_keys_uses_overrides_and_falls_back_for_empty_ones() {
        let def = def(NEW_NOTE).expect("new-note is registered");
        let empty = KeyOverrides::new();
        assert_eq!(effective_keys(def, &empty), vec!["secondary-n".to_owned()]);

        let overridden =
            KeyOverrides::from([(NEW_NOTE.to_owned(), vec!["secondary-alt-n".to_owned()])]);
        assert_eq!(
            effective_keys(def, &overridden),
            vec!["secondary-alt-n".to_owned()]
        );

        let blank = KeyOverrides::from([(NEW_NOTE.to_owned(), Vec::new())]);
        assert_eq!(
            effective_keys(def, &blank),
            vec!["secondary-n".to_owned()],
            "an empty override falls back to the defaults"
        );

        let other = KeyOverrides::from([("missing".to_owned(), vec!["secondary-f9".to_owned()])]);
        assert_eq!(effective_keys(def, &other), vec!["secondary-n".to_owned()]);
    }

    #[test]
    fn menus_are_built_from_the_registry() {
        let menus = menus("demo");

        assert_eq!(menus.len(), 4);

        assert_eq!(menus[0].name, "demo");
        let file_labels: Vec<_> = menus[0]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(file_labels, vec!["New Note", "Toggle Theme", "Quit"]);
        assert_eq!(menus[1].name, "Edit");
        let edit_labels: Vec<_> = menus[1]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();

        assert_eq!(edit_labels, vec!["Undo", "Redo", "Delete Note"]);

        assert_eq!(menus[2].name, "View");
        let view_labels: Vec<_> = menus[2]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(
            view_labels,
            vec![
                "Command Palette",
                "Close Command Palette",
                "Keyboard Shortcuts",
                "Switch Language"
            ]
        );
        assert_eq!(menus[3].name, "Help");
        let help_labels: Vec<_> = menus[3]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(help_labels, vec!["About", "Check for Updates"]);
    }

    #[test]
    fn menus_with_uses_caller_titles_and_labels() {
        let titles = MenuTitles {
            edit: "Edition".to_owned(),
            view: "Affichage".to_owned(),
            help: "Aide".to_owned(),
        };
        let menus = menus_with("demo", &titles, &|def| format!("{}!", def.label));
        assert_eq!(menus[0].name, "demo");
        assert_eq!(menus[1].name, "Edition");
        let first: Vec<_> = menus[1]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect();
        assert!(first.iter().all(|name| name.ends_with('!')));

        assert_eq!(menus[2].name, "Affichage");
        assert_eq!(menus[3].name, "Aide");
    }
}
