//! Interaction tests for the standard/full modules: the command palette, the
//! keybindings settings page and the bundled WCAG AA theme.

#![allow(clippy::unwrap_used)]

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use app::{
    about::{AboutInfo, UpdateFetcher},
    actions,
    app::{AppView, spawn_link_delivery},
    deep_link::{DeepLink, from_args},
    env::Hooks,
    i18n::{self, Language},
    instance::{Inbox, Startup, claim_with_socket},
    notes::NotesModel,
    theme::ThemeFile,
};
use app_core::{
    domain::{Note, NoteId, NotesDocument},
    notes::NotesStore,
    paths::AppPaths,
};
use gpui_kit::base::Root;
use gpui_kit::component::{IndexPath, Theme, kbd::Kbd};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AppContext as _, Entity, Keystroke, MenuItem, TestAppContext, Window, WindowHandle, px, size,
};
use serde_json::{Value, json};

use super::open_app;
use crate::common::{InstanceEndpoint, TempDir, invalid_instance_endpoint, open_window};

struct FakeFetcher {
    calls: Rc<Cell<usize>>,
    result: Result<String, String>,
}

impl UpdateFetcher for FakeFetcher {
    fn latest_version(&self) -> Result<String, String> {
        self.calls.set(self.calls.get() + 1);
        self.result.clone()
    }
}

fn open_app_with_fetcher(
    cx: &mut TestAppContext,
    paths: AppPaths,
    fetcher: Rc<dyn UpdateFetcher>,
) -> (WindowHandle<Root>, Entity<AppView>) {
    cx.update(gpui_kit::init);
    open_window(cx, Some(size(px(960.), px(640.))), |window, cx| {
        cx.new(|cx| AppView::new(window, cx, paths).with_update_fetcher(fetcher))
    })
}

fn stored_document(paths: &AppPaths) -> NotesDocument {
    NotesStore::new(paths.notes_file()).load().unwrap()
}

fn write_notes(paths: &AppPaths, notes: Vec<Note>) {
    NotesStore::new(paths.notes_file())
        .save(&NotesDocument::with_notes(notes))
        .unwrap();
}

fn note_count(paths: &AppPaths) -> usize {
    NotesModel::open(paths.notes_file()).unwrap().notes().len()
}

fn read_prefs(paths: &AppPaths) -> Value {
    serde_json::from_str(&std::fs::read_to_string(paths.prefs_file()).unwrap()).unwrap()
}

fn window_texts(window: &Window) -> Vec<String> {
    gpui_kit::base::test_support::texts(window)
        .into_iter()
        .map(|text| text.text().to_owned())
        .collect()
}

fn is_disabled(window: &Window, id: &'static str) -> bool {
    window.find(id).disabled() == Some(true)
}

fn action_index(id: &str) -> usize {
    actions::ACTIONS
        .iter()
        .position(|def| def.id == id)
        .expect("action is registered")
}

#[gpui_kit::test]
fn palette_opens_from_registry_shortcut_filters_runs_and_closes(cx: &mut TestAppContext) {
    let dir = TempDir::new("palette");
    let paths = AppPaths::from_root(dir.path());
    // Start from Light so the palette's Toggle Theme (Light -> Dark) visibly
    // changes the palette instead of cycling System -> Light.
    std::fs::write(paths.settings_file(), r#"{"theme":"light"}"#).unwrap();
    let (handle, _view) = open_app(cx, paths);
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("palette").is_none());
        window.press("secondary-shift-p", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("palette").visible());
        for (index, def) in actions::ACTIONS.iter().enumerate() {
            assert_eq!(
                window.find(IndexPath::new(index)).label(),
                Some(def.label),
                "registry action {} is listed",
                def.id
            );
        }
        let os = cx.platform_info().os;
        let hint = Kbd::format(&Keystroke::parse_with_os("secondary-n", os).unwrap());
        let texts = window_texts(window);
        assert!(
            texts.iter().any(|text| text.contains(&hint)),
            "palette shows the active key hint {hint:?}: {texts:?}"
        );
    })
    .unwrap();

    let theme_before = cx.update(|cx| Theme::global(cx).is_dark());
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.input("theme", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find(IndexPath::new(0)).is_none());
        let toggle_theme = action_index(actions::TOGGLE_THEME);
        assert_eq!(
            window.find(IndexPath::new(toggle_theme)).selected(),
            Some(true)
        );
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("palette").is_none());
    })
    .unwrap();
    assert_ne!(cx.update(|cx| Theme::global(cx).is_dark()), theme_before);

    // Clicking a row executes its action and hides the palette.
    cx.dispatch_action(window_handle, actions::OpenPalette);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("palette").visible());
        window.click(IndexPath::new(action_index(actions::NEW_NOTE)), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("palette").is_none());
        assert!(window.find("note-1").visible());
    })
    .unwrap();

    // The registry's close action hides the palette; Escape cancels it too.
    cx.dispatch_action(window_handle, actions::OpenPalette);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("palette").visible());
    })
    .unwrap();
    cx.dispatch_action(window_handle, actions::ClosePalette);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("palette").is_none());
    })
    .unwrap();

    cx.dispatch_action(window_handle, actions::OpenPalette);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("palette").visible());
        window.press("escape", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("palette").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn keybindings_page_rebinds_persists_and_resets(cx: &mut TestAppContext) {
    let dir = TempDir::new("keybindings");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.prefs_file(),
        r#"{"future_setting":{"enabled":true},"keybindings":{"future-action":["secondary-f9"]}}"#,
    )
    .unwrap();
    let (handle, _view) = open_app(cx, paths.clone());
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-keybindings", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("keybindings-page").visible());
        assert_eq!(window.find("binding-new-note").label(), Some("secondary-n"));
        assert_eq!(
            window.find("binding-delete-note").label(),
            Some("secondary-shift-d")
        );
        assert_eq!(
            window.find("binding-open-palette").label(),
            Some("secondary-shift-p")
        );
        assert!(window.try_find("binding-future-action").is_none());
        assert!(window.try_find("reset-new-note").is_none());
        window.click("rebind-new-note", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("capture-indicator").visible());
        window.press("secondary-alt-n", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("capture-indicator").is_none());
        assert_eq!(
            window.find("binding-new-note").label(),
            Some("secondary-alt-n")
        );
        assert!(window.find("reset-new-note").visible());
    })
    .unwrap();
    let saved = read_prefs(&paths);
    assert_eq!(saved["keybindings"]["new-note"], json!(["secondary-alt-n"]));
    assert_eq!(
        saved["keybindings"]["future-action"],
        json!(["secondary-f9"])
    );
    assert_eq!(saved["future_setting"], json!({"enabled": true}));

    // Escape cancels a capture without changing the binding.
    cx.update_window(window_handle, |_, window, cx| {
        window.click("rebind-delete-note", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("capture-indicator").visible());
        window.press("escape", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("capture-indicator").is_none());
        assert_eq!(
            window.find("binding-delete-note").label(),
            Some("secondary-shift-d")
        );
        window.click("reset-new-note", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("binding-new-note").label(), Some("secondary-n"));
        assert!(window.try_find("reset-new-note").is_none());
    })
    .unwrap();
    let saved = read_prefs(&paths);
    assert!(saved["keybindings"].get("new-note").is_none());
    assert_eq!(
        saved["keybindings"]["future-action"],
        json!(["secondary-f9"])
    );
    assert_eq!(saved["future_setting"], json!({"enabled": true}));
}

#[gpui_kit::test]
fn rebound_shortcut_from_page_takes_effect_after_back(cx: &mut TestAppContext) {
    let dir = TempDir::new("rebind-runtime");
    let paths = AppPaths::from_root(dir.path());
    let (handle, _view) = open_app(cx, paths.clone());
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-keybindings", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("rebind-new-note", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("secondary-alt-n", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("keybindings-back", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("notes-app").visible());
        window.press("secondary-n", cx);
    })
    .unwrap();
    assert_eq!(
        note_count(&paths),
        0,
        "the overridden default key is unbound"
    );
    cx.update_window(window_handle, |_, window, cx| {
        window.press("secondary-alt-n", cx);
    })
    .unwrap();
    assert_eq!(note_count(&paths), 1, "the new key runs the action");
}

#[gpui_kit::test]
fn persisted_keybindings_apply_after_restart_and_update_the_palette_hint(cx: &mut TestAppContext) {
    let dir = TempDir::new("restart");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.prefs_file(),
        r#"{"keybindings":{"new-note":["secondary-alt-n"]}}"#,
    )
    .unwrap();
    let mut restarted = cx.new_app();
    let (restarted_handle, _restarted_view) = open_app(&mut restarted, paths.clone());
    let restarted_window = restarted_handle.into();
    restarted
        .update_window(restarted_window, |_, window, cx| {
            window.render_frame(cx);
            window.press("secondary-n", cx);
        })
        .unwrap();
    assert_eq!(
        note_count(&paths),
        0,
        "restart keeps the default key unbound"
    );
    restarted
        .update_window(restarted_window, |_, window, cx| {
            window.press("secondary-alt-n", cx);
        })
        .unwrap();
    assert_eq!(note_count(&paths), 1, "restart keeps the override active");

    restarted.dispatch_action(restarted_window, actions::OpenPalette);
    restarted
        .update_window(restarted_window, |_, window, cx| {
            window.render_frame(cx);
            let os = cx.platform_info().os;
            let hint = Kbd::format(&Keystroke::parse_with_os("secondary-alt-n", os).unwrap());
            let texts = window_texts(window);
            assert!(
                texts.iter().any(|text| text.contains(&hint)),
                "palette reflects the overridden hint {hint:?}: {texts:?}"
            );
        })
        .unwrap();
}

#[test]
fn bundled_theme_has_accent_and_meets_wcag_aa_in_light_and_dark() {
    let theme = ThemeFile::bundled();
    assert_ne!(theme.light.accent, theme.dark.accent);
    for dark in [false, true] {
        let palette = theme.palette(dark);
        assert_ne!(palette.accent, palette.background);
        assert_ne!(palette.accent, palette.accent_foreground);
        for (pair, foreground, background) in palette.contrast_pairs() {
            let ratio = foreground.contrast_ratio(background);
            assert!(
                ratio >= 4.5,
                "{pair} in dark={dark} has contrast {ratio:.2}, expected >= 4.5"
            );
        }
        let accent_background = palette.accent.contrast_ratio(palette.background);
        assert!(
            accent_background >= 3.0,
            "accent/background in dark={dark} has contrast {accent_background:.2}, expected >= 3.0"
        );
    }
}

#[gpui_kit::test]
fn undo_redo_restore_the_exact_core_edit_states(cx: &mut TestAppContext) {
    let dir = TempDir::new("history");
    let paths = AppPaths::from_root(dir.path());
    let seeded = NotesDocument::with_notes(vec![Note::new(NoteId::new(1), "First", "body", 100)]);
    NotesStore::new(paths.notes_file()).save(&seeded).unwrap();
    let (handle, _view) = open_app(cx, paths.clone());
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(is_disabled(window, "undo"));
        assert!(is_disabled(window, "redo"));
        window.click("note-title", cx);
        window.input("X", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("FirstX"));
        assert!(!is_disabled(window, "undo"));
        assert!(is_disabled(window, "redo"));
    })
    .unwrap();
    let edited = stored_document(&paths);
    assert_eq!(edited.get(NoteId::new(1)).unwrap().title, "FirstX");
    assert_ne!(edited, seeded);

    // Undo through the registry shortcut restores the previous core document
    // (title, body and timestamp all come from the inverse `Edit::Update`).
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("secondary-z", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("First"));
        assert!(!is_disabled(window, "redo"));
    })
    .unwrap();
    assert_eq!(stored_document(&paths), seeded);

    // Redo through the registry action re-applies the edit.
    cx.dispatch_action(window_handle, actions::Redo);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("FirstX"));
    })
    .unwrap();
    assert_eq!(stored_document(&paths), edited);

    // The buttons drive the same history; a fresh edit clears the redo stack.
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("undo", cx);
    })
    .unwrap();
    assert_eq!(stored_document(&paths), seeded);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!is_disabled(window, "redo"));
        window.click("redo", cx);
    })
    .unwrap();
    assert_eq!(stored_document(&paths), edited);

    // Create a note, then undo/redo it with actions: the created note's id,
    // text and timestamp survive the round trip unchanged.
    cx.dispatch_action(window_handle, actions::NewNote);
    let after_create = stored_document(&paths);
    assert_eq!(after_create.notes().len(), 2);
    cx.dispatch_action(window_handle, actions::Undo);
    assert_eq!(stored_document(&paths), edited);
    cx.dispatch_action(window_handle, actions::Redo);
    assert_eq!(stored_document(&paths), after_create);

    // Delete the selected note, then undo/redo the removal.
    cx.dispatch_action(window_handle, actions::DeleteNote);
    let after_delete = stored_document(&paths);
    assert_eq!(after_delete.notes().len(), 1);
    cx.dispatch_action(window_handle, actions::Undo);
    assert_eq!(stored_document(&paths), after_create);
    cx.dispatch_action(window_handle, actions::Redo);
    assert_eq!(stored_document(&paths), after_delete);
}

#[test]
fn every_registered_action_has_localized_text() {
    for def in actions::ACTIONS {
        let english_label = i18n::action_label(Language::English, def.id)
            .unwrap_or_else(|| panic!("{} has no English label", def.id));
        let chinese_label = i18n::action_label(Language::Chinese, def.id)
            .unwrap_or_else(|| panic!("{} has no Chinese label", def.id));
        let english_sentence = i18n::action_sentence(Language::English, def.id)
            .unwrap_or_else(|| panic!("{} has no English sentence", def.id));
        let chinese_sentence = i18n::action_sentence(Language::Chinese, def.id)
            .unwrap_or_else(|| panic!("{} has no Chinese sentence", def.id));
        assert_eq!(
            english_label, def.label,
            "{} English label matches the registry",
            def.id
        );
        assert_eq!(
            english_sentence, def.sentence,
            "{} English sentence matches the registry",
            def.id
        );
        assert_ne!(
            chinese_label, english_label,
            "{} label is localized",
            def.id
        );
        assert_ne!(
            chinese_sentence, english_sentence,
            "{} sentence is localized",
            def.id
        );
    }
}

#[test]
fn i18n_and_the_action_registry_list_the_same_actions() {
    let registry: std::collections::BTreeSet<&str> =
        actions::ACTIONS.iter().map(|def| def.id).collect();
    let translated: std::collections::BTreeSet<&str> = i18n::action_ids().collect();
    assert_eq!(
        translated, registry,
        "i18n action texts and actions::ACTIONS must cover the same ids"
    );
}

#[gpui_kit::test]
#[allow(clippy::too_many_lines)]
fn language_switches_localize_ui_and_persist(cx: &mut TestAppContext) {
    let dir = TempDir::new("i18n");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.settings_file(),
        r#"{"future_setting":{"enabled":true},"count":3}"#,
    )
    .unwrap();
    let (handle, _view) = open_app(cx, paths.clone());
    let window_handle = handle.into();

    // Default language is English (no `language` key in settings.json).
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(texts.iter().any(|text| text == "Notes"), "{texts:?}");
        assert!(texts.iter().any(|text| text == "No notes yet"), "{texts:?}");
        assert_eq!(window.find("new-note").label(), Some("New Note"));
        window.click("new-note", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").placeholder(), Some("Title"));
        assert_eq!(window.find("note-body").placeholder(), Some("Content"));
        window.click("toggle-language", cx);
    })
    .unwrap();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(texts.iter().any(|text| text == "笔记"), "{texts:?}");
        assert_eq!(window.find("new-note").label(), Some("新建笔记"));
        assert_eq!(window.find("toggle-theme").label(), Some("切换主题"));
        assert_eq!(window.find("toggle-language").label(), Some("切换语言"));
        assert_eq!(window.find("note-title").placeholder(), Some("标题"));
        assert_eq!(window.find("note-body").placeholder(), Some("内容"));
        window.click("open-keybindings", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(texts.iter().any(|text| text == "键盘快捷键"), "{texts:?}");
        assert!(texts.iter().any(|text| text == "新建笔记"), "{texts:?}");
        assert_eq!(window.find("keybindings-back").label(), Some("返回"));
        window.click("keybindings-back", cx);
    })
    .unwrap();
    cx.dispatch_action(window_handle, actions::OpenPalette);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window
                .find(IndexPath::new(action_index(actions::NEW_NOTE)))
                .label(),
            Some("新建笔记")
        );
    })
    .unwrap();
    cx.dispatch_action(window_handle, actions::ClosePalette);

    cx.dispatch_action(window_handle, actions::OpenAbout);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(texts.iter().any(|text| text == "关于"), "{texts:?}");
        assert_eq!(window.find("update-toggle").label(), Some("更新检查: 关"));
        assert!(is_disabled(window, "check-updates"));
        assert_eq!(window.find("update-status").label(), Some("更新检查已关闭"));
        window.click("about-back", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-page").is_none());
    })
    .unwrap();

    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.settings_file()).unwrap()).unwrap();
    assert_eq!(saved["language"], json!("zh"));
    assert_eq!(saved["future_setting"], json!({"enabled": true}));
    assert_eq!(saved["count"], json!(3));

    // A fresh app context (restart) starts in the persisted language.
    let mut restarted = cx.new_app();
    let (restarted_handle, _restarted_view) = open_app(&mut restarted, paths.clone());
    let restarted_window = restarted_handle.into();
    restarted
        .update_window(restarted_window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("new-note").label(), Some("新建笔记"));
            assert_eq!(window.find("toggle-language").label(), Some("切换语言"));
            assert_eq!(window.find("note-title").placeholder(), Some("标题"));
            window.click("toggle-language", cx);
        })
        .unwrap();
    restarted
        .update_window(restarted_window, |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("new-note").label(), Some("New Note"));
            assert_eq!(window.find("note-title").placeholder(), Some("Title"));
        })
        .unwrap();
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.settings_file()).unwrap()).unwrap();
    assert_eq!(saved["language"], json!("en"));
    assert_eq!(saved["future_setting"], json!({"enabled": true}));
    assert_eq!(saved["count"], json!(3));
}

#[gpui_kit::test]
fn untitled_notes_use_the_localized_fallback(cx: &mut TestAppContext) {
    let dir = TempDir::new("untitled");
    let paths = AppPaths::from_root(dir.path());
    write_notes(&paths, vec![Note::new(NoteId::new(1), "   ", "body", 1)]);
    let (handle, _view) = open_app(cx, paths);
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(
            texts.iter().any(|text| text == "(Untitled)"),
            "English fallback: {texts:?}"
        );
        window.click("toggle-language", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let texts = window_texts(window);
        assert!(
            texts.iter().any(|text| text == "（未命名）"),
            "localized fallback: {texts:?}"
        );
        assert!(
            !texts.iter().any(|text| text == "(Untitled)"),
            "the English fallback is replaced: {texts:?}"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_page_shows_app_info_and_update_checks_default_off(cx: &mut TestAppContext) {
    let dir = TempDir::new("about");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.settings_file(),
        r#"{"future_setting":{"enabled":true}}"#,
    )
    .unwrap();
    let calls = Rc::new(Cell::new(0));
    let fetcher = Rc::new(FakeFetcher {
        calls: Rc::clone(&calls),
        result: Ok("9.9.9".to_owned()),
    });
    let (handle, _view) = open_app_with_fetcher(cx, paths.clone(), fetcher);
    let window_handle = handle.into();

    assert!(actions::def(actions::OPEN_ABOUT).is_some());
    assert!(actions::def(actions::CHECK_UPDATES).is_some());

    // Default: update checks are off, and asking for a check does not fetch.
    cx.dispatch_action(window_handle, actions::CheckUpdates);
    assert_eq!(
        calls.get(),
        0,
        "disabled update checks never call the fetcher"
    );
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.settings_file()).unwrap()).unwrap();
    assert!(saved.get("update_checks").is_none());

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-page").is_none());
        window.click("open-about", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("about-page").visible());
        let info = AboutInfo::bundled();
        assert_eq!(window.find("about-name").label(), Some(info.name));
        let version = window.find("about-version").label().unwrap().to_owned();
        assert!(version.contains(info.version), "{version}");
        assert!(version.contains(info.commit), "{version}");
        let license = window.find("about-license").label().unwrap().to_owned();
        assert!(license.contains(info.license), "{license}");
        let build = window.find("about-build").label().unwrap().to_owned();
        assert!(build.contains(info.commit), "{build}");
        let texts = window_texts(window);
        assert!(texts.iter().any(|text| text == info.name), "{texts:?}");
        assert_eq!(
            window.find("update-toggle").label(),
            Some("Update checks: Off")
        );
        assert!(is_disabled(window, "check-updates"));
        assert_eq!(
            window.find("update-status").label(),
            Some("Update checks are off")
        );
        window.click("update-toggle", cx);
    })
    .unwrap();
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.settings_file()).unwrap()).unwrap();
    assert_eq!(saved["update_checks"], json!(true));
    assert_eq!(saved["future_setting"], json!({"enabled": true}));

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("update-toggle").label(),
            Some("Update checks: On")
        );
        assert!(!is_disabled(window, "check-updates"));
        assert_eq!(
            window.find("update-status").label(),
            Some("Not checked yet")
        );
        window.click("check-updates", cx);
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        let status = window.find("update-status").label().unwrap().to_owned();
        assert!(status.contains("9.9.9"), "{status}");
        assert!(status.contains("Update available"), "{status}");
        window.click("about-back", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-page").is_none());
        assert!(window.find("notes-app").visible());
    })
    .unwrap();

    // The registry action is the menu/palette entry for the same check.
    cx.dispatch_action(window_handle, actions::CheckUpdates);
    assert_eq!(calls.get(), 2);
}

#[gpui_kit::test]
fn settings_updates_preserve_unknown_keys(cx: &mut TestAppContext) {
    let dir = TempDir::new("settings-merge");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.settings_file(),
        r#"{"theme":"light","future_setting":{"enabled":true},"count":3}"#,
    )
    .unwrap();
    let (handle, _view) = open_app(cx, paths.clone());
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("toggle-theme", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("toggle-language", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-about", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("update-toggle", cx);
    })
    .unwrap();

    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.settings_file()).unwrap()).unwrap();
    assert_eq!(saved["theme"], json!("dark"));
    assert_eq!(saved["language"], json!("zh"));
    assert_eq!(saved["update_checks"], json!(true));
    assert_eq!(saved["future_setting"], json!({"enabled": true}));
    assert_eq!(saved["count"], json!(3));
}

#[test]
fn localized_menus_use_i18n_titles_and_labels() {
    let titles = actions::MenuTitles {
        edit: i18n::text(Language::Chinese, i18n::Text::MenuEdit).to_owned(),
        view: i18n::text(Language::Chinese, i18n::Text::MenuView).to_owned(),
        help: i18n::text(Language::Chinese, i18n::Text::MenuHelp).to_owned(),
    };
    let menus = actions::menus_with("demo", &titles, &|def| {
        i18n::action_label(Language::Chinese, def.id)
            .unwrap_or(def.label)
            .to_owned()
    });
    let labels = |menu_index: usize| -> Vec<String> {
        menus[menu_index]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action { name, .. } => Some(name.to_string()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(labels(0), vec!["新建笔记", "切换主题", "退出"]);
    assert_eq!(menus[1].name, "编辑");
    assert_eq!(labels(1), vec!["撤销", "重做", "删除笔记"]);
    assert_eq!(menus[2].name, "视图");
    assert_eq!(
        labels(2),
        vec!["命令面板", "关闭命令面板", "键盘快捷键", "切换语言"]
    );
    assert_eq!(menus[3].name, "帮助");
    assert_eq!(labels(3), vec!["关于", "检查更新"]);
}

#[gpui_kit::test]
fn app_url_links_select_create_and_report_errors_in_the_running_window(cx: &mut TestAppContext) {
    let dir = TempDir::new("deep-link");
    let paths = AppPaths::from_root(dir.path());
    write_notes(
        &paths,
        vec![
            Note::new(NoteId::new(1), "First", "one", 1),
            Note::new(NoteId::new(2), "Second", "two", 2),
        ],
    );
    let (handle, view) = open_app(cx, paths.clone());
    let window_handle: gpui_kit::AnyWindowHandle = handle.into();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("First"));

        // Non-app arguments are ignored; `app://note/<id>` selects the note.
        let links = from_args(&["--ignored".to_owned(), "app://note/2".to_owned()]);
        assert_eq!(links, vec![DeepLink::SelectNote(NoteId::new(2))]);
        view.update(cx, |view, cx| view.apply_deep_links(links, window, cx));
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("Second"));
        assert_eq!(window.find("note-body").value(), Some("two"));

        // `app://new?title=..&body=..` creates and selects a note.
        let links = from_args(&["app://new?title=From+Link&body=Hello%20World".to_owned()]);
        view.update(cx, |view, cx| view.apply_deep_links(links, window, cx));
        window.render_frame(cx);
        assert!(window.find("note-3").visible());
        assert_eq!(window.find("note-title").value(), Some("From Link"));
        assert_eq!(window.find("note-body").value(), Some("Hello World"));

        // A missing note reports a status message and keeps the selection.
        let links = from_args(&["app://note/99".to_owned()]);
        view.update(cx, |view, cx| view.apply_deep_links(links, window, cx));
        window.render_frame(cx);
        assert!(
            window_texts(window)
                .iter()
                .any(|text| text == "Note 99 not found")
        );
        assert_eq!(window.find("note-title").value(), Some("From Link"));

        // Unknown routes are reported instead of silently ignored.
        let links = from_args(&["app://bogus/path".to_owned()]);
        view.update(cx, |view, cx| view.apply_deep_links(links, window, cx));
        window.render_frame(cx);
        assert!(
            window_texts(window)
                .iter()
                .any(|text| text == "Unsupported link: app://bogus/path")
        );
        assert_eq!(window.find("note-title").value(), Some("From Link"));

        // A valid link clears the previous status.
        let links = from_args(&["app://note/1".to_owned()]);
        view.update(cx, |view, cx| view.apply_deep_links(links, window, cx));
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("First"));
        assert!(window.try_find("status-message").is_none());
    })
    .unwrap();

    let document = stored_document(&paths);
    assert_eq!(document.notes().len(), 3);
    assert_eq!(document.notes()[0].id, NoteId::new(3));
    assert_eq!(document.notes()[0].title, "From Link");
    assert_eq!(document.notes()[0].body, "Hello World");
}

#[gpui_kit::test]
fn forwarded_launch_url_reaches_the_running_window_through_the_socket(cx: &mut TestAppContext) {
    let dir = TempDir::new("instance-delivery");
    let paths = AppPaths::from_root(dir.path());
    write_notes(
        &paths,
        vec![
            Note::new(NoteId::new(1), "First", "one", 1),
            Note::new(NoteId::new(2), "Second", "two", 2),
        ],
    );
    let (handle, view) = open_app(cx, paths);
    let window_handle: gpui_kit::AnyWindowHandle = handle.into();

    let endpoint = InstanceEndpoint::new("delivery");
    let inbox = Inbox::new();
    let startup = claim_with_socket(endpoint.path(), &["app://note/1".to_owned()], &inbox);
    let Startup::Primary {
        server: Some(server),
        warning: None,
    } = startup
    else {
        panic!("first launch should become the primary instance");
    };

    // A second launch connects to the primary and forwards its URL, then exits.
    // The server queues the argument list in the inbox; the foreground task is
    // started below so the test scheduler never sees a wake from another thread.
    let second = claim_with_socket(endpoint.path(), &["app://note/2".to_owned()], &Inbox::new());
    assert!(matches!(second, Startup::Forwarded));

    cx.update(|cx| {
        spawn_link_delivery(cx, window_handle, view.clone(), inbox, Vec::new(), None);
    });
    cx.run_until_parked();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("Second"));
        assert_eq!(window.find("note-body").value(), Some("two"));
    })
    .unwrap();
    drop(server);
}

#[gpui_kit::test]
fn startup_args_are_applied_once_the_window_opens(cx: &mut TestAppContext) {
    let dir = TempDir::new("startup-link");
    let paths = AppPaths::from_root(dir.path());
    write_notes(
        &paths,
        vec![
            Note::new(NoteId::new(1), "First", "one", 1),
            Note::new(NoteId::new(2), "Second", "two", 2),
        ],
    );
    let (handle, view) = open_app(cx, paths);
    let window_handle: gpui_kit::AnyWindowHandle = handle.into();
    cx.update(|cx| {
        spawn_link_delivery(
            cx,
            window_handle,
            view.clone(),
            Inbox::new(),
            vec!["app://note/2".to_owned()],
            None,
        );
    });
    cx.run_until_parked();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("note-title").value(), Some("Second"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn inbox_queues_cross_thread_messages_and_wakes_a_parked_waiter(cx: &mut TestAppContext) {
    fn assert_send<T: Send>() {}
    assert_send::<app::instance::InboxSender>();

    // A push from another thread while no waiter is parked is queued for the
    // next poll (the test scheduler rejects wakes from foreign threads).
    let inbox = Inbox::new();
    let sender = inbox.sender();
    std::thread::spawn(move || sender.push(vec!["from-thread".to_owned()]))
        .join()
        .unwrap();
    let received = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = Rc::clone(&received);
    let task = cx.spawn(move |_| async move {
        let args = inbox.recv().await;
        *sink.borrow_mut() = args;
    });
    cx.run_until_parked();
    assert_eq!(*received.borrow(), vec!["from-thread".to_owned()]);
    drop(task);

    // A parked waiter is woken by a push.
    let inbox = Inbox::new();
    let sender = inbox.sender();
    let woke = Rc::new(Cell::new(false));
    let done = Rc::clone(&woke);
    let task = cx.spawn(move |_| async move {
        let args = inbox.recv().await;
        assert_eq!(args, vec!["wake".to_owned()]);
        done.set(true);
    });
    cx.run_until_parked();
    assert!(!woke.get(), "waiter is still parked before any push");
    sender.push(vec!["wake".to_owned()]);
    cx.run_until_parked();
    assert!(woke.get(), "pushing a message wakes the foreground waiter");
    drop(task);
}

#[test]
fn claim_elects_primary_forwards_second_launch_and_degrades_on_errors() {
    let endpoint = InstanceEndpoint::new("claim");
    let inbox = Inbox::new();
    let startup = claim_with_socket(endpoint.path(), &["app://note/1".to_owned()], &inbox);
    let Startup::Primary {
        server: Some(server),
        warning: None,
    } = startup
    else {
        panic!("first launch should become the primary instance");
    };
    assert_eq!(server.path(), endpoint.path());

    let second = claim_with_socket(endpoint.path(), &["app://note/2".to_owned()], &Inbox::new());
    assert!(matches!(second, Startup::Forwarded));
    assert_eq!(inbox.try_recv(), Some(vec!["app://note/2".to_owned()]));
    assert_eq!(inbox.try_recv(), None);

    drop(server);
    #[cfg(unix)]
    assert!(!endpoint.path().exists());
    // Windows has no socket file to inspect: dropping the primary releases the
    // pipe name, so claiming the same endpoint becomes primary again.
    #[cfg(windows)]
    {
        let again = claim_with_socket(endpoint.path(), &[], &Inbox::new());
        let Startup::Primary {
            server: Some(server),
            warning: None,
        } = again
        else {
            panic!("re-claiming the released pipe should become primary");
        };
        assert_eq!(server.path(), endpoint.path());
    }

    // An endpoint that cannot be bound degrades to a normal launch.
    let broken = invalid_instance_endpoint();
    let degraded = claim_with_socket(broken.path(), &[], &Inbox::new());
    assert!(matches!(
        degraded,
        Startup::Primary {
            server: None,
            warning: Some(_)
        }
    ));
}

#[gpui_kit::test]
fn standard_dry_run_skips_prefs_and_logs_language_and_keybinding_actions(cx: &mut TestAppContext) {
    let dir = TempDir::new("standard-dry-run");
    let paths = AppPaths::from_root(dir.path());
    std::fs::write(
        paths.settings_file(),
        r#"{"theme":"light","language":"en","future_setting":{"enabled":true}}"#,
    )
    .unwrap();
    let settings_before = std::fs::read(paths.settings_file()).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink_log = Rc::clone(&log);
    let hooks = Hooks::resolve(
        |key| (key == "APP_DRY_RUN").then(|| "1".to_owned()),
        move |line| sink_log.borrow_mut().push(line.to_owned()),
    );
    cx.update(gpui_kit::init);
    let (handle, _view) = open_window(cx, Some(size(px(960.), px(640.))), |window, cx| {
        cx.new(|cx| AppView::new_with_hooks(window, cx, paths.clone(), hooks))
    });
    let window_handle = handle.into();

    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("toggle-language", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-about", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("update-toggle", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("about-back", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("open-keybindings", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("rebind-new-note", cx);
        window.press("secondary-alt-n", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("keybindings-back", cx);
        window.press("secondary-alt-n", cx);
    })
    .unwrap();
    cx.update_window(window_handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.find("note-1").visible(),
            "the rebound shortcut created the in-memory note"
        );
    })
    .unwrap();

    assert_eq!(
        std::fs::read(paths.settings_file()).unwrap(),
        settings_before,
        "dry run must not rewrite settings.json"
    );
    assert!(
        !paths.prefs_file().exists(),
        "dry run must not create prefs.json"
    );
    assert!(
        !paths.notes_file().exists(),
        "dry run must not create notes.json"
    );
    let lines = log.borrow();
    for expected in [
        "[dry-run] ToggleLanguage",
        "[dry-run] ToggleUpdateChecks",
        "[dry-run] SetKeybinding",
        "[dry-run] NewNote",
    ] {
        assert!(
            lines.iter().any(|line| line == expected),
            "missing {expected:?} in {lines:?}"
        );
    }
}
