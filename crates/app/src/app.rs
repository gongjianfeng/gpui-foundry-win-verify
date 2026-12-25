//! Root view, window setup and action handlers.
//!
//! This module is the only place that wires the sibling modules together:
//! [`crate::actions`] supplies labels, tooltips, bindings and menus,
//! [`crate::theme`] paints the palette, [`crate::settings`] persists the
//! appearance choice, [`crate::notes`] owns the document, and
//! [`crate::error_page`] takes over when the notes file cannot be loaded.

use std::rc::Rc;

use gpui_kit::{KeystrokeEvent, Menu};

use gpui_kit::base::TestTextExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _,
    button::Button,
    input::{Input, InputEditsEvent, InputState},
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, Context, Entity, IntoElement, Render, Subscription,
    TestSupportExt as _, TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions,
    div, point, px, size,
};

use app_core::{domain::NoteId, notes::NotesStore, now_unix, paths::AppPaths};

use crate::actions::{self, DeleteNote, NewNote, Quit, ToggleTheme};
use crate::env::Hooks;

use crate::about::{
    self, AboutInfo, AboutLabels, AboutPage, NoNetworkFetcher, UpdateFetcher, UpdateState,
    UpdateStatus,
};
use crate::actions::{
    CheckUpdates, ClosePalette, OpenAbout, OpenKeybindings, OpenPalette, Redo, ToggleLanguage, Undo,
};
use crate::deep_link::DeepLink;
use crate::history::History;
use crate::i18n::{self, Language, Text};
use crate::instance::Inbox;
use crate::keybindings::{self, BindingRow, Keybindings, KeybindingsLabels, KeybindingsPage};
use crate::palette::{Palette, PaletteEntry, PaletteLabels};

use crate::error_page::ErrorPage;
use crate::notes::NotesModel;
use crate::settings::{Settings, ThemePreference};
use crate::theme;

/// Application window title and Linux/Windows app id.
pub const WINDOW_TITLE: &str = app_core::APP_ID;

/// Launches the single application window.
///
/// In standard/full, a launch first asks [`crate::instance`] for the
/// single-instance endpoint: when another instance already owns it, the
/// arguments are forwarded there and this process exits without opening a
/// window. The primary instance starts the window and applies its own
/// `app://` arguments plus every URL forwarded by later launches.
pub fn run() {
    let paths = AppPaths::resolve(app_core::APP_ID);

    let args: Vec<String> = std::env::args().skip(1).collect();
    let inbox = Inbox::new();
    let server = match crate::instance::claim(&paths, &args, &inbox) {
        crate::instance::Startup::Forwarded => std::process::exit(0),
        crate::instance::Startup::Primary { server, warning } => {
            if let Some(warning) = warning {
                eprintln!("{warning}");
            }
            server
        }
    };

    gpui_kit::application()
        .with_assets(crate::assets::AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            let overrides = Keybindings::load(paths.prefs_file())
                .map_or_else(|_| actions::KeyOverrides::new(), |prefs| prefs.overrides());
            actions::register_with_overrides(cx, WINDOW_TITLE, &overrides);

            gpui_kit::open_window(window_options(), cx, move |window, cx| {
                let view = cx.new(|cx| AppView::new(window, cx, paths));
                spawn_link_delivery(
                    cx,
                    window.window_handle(),
                    view.clone(),
                    inbox,
                    args,
                    server,
                );
                view
            })
            .detach_and_log_err(cx);
        });
}

/// Delivers `app://` URLs from start-up arguments and forwarded launches to
/// the running window.
///
/// Runs on the foreground executor until the window closes. `server` keeps
/// the single-instance listener alive for as long as the task runs.
pub fn spawn_link_delivery(
    cx: &mut gpui_kit::App,
    window_handle: gpui_kit::AnyWindowHandle,
    view: Entity<AppView>,
    inbox: Inbox,
    initial_args: Vec<String>,
    server: Option<app_core::single_instance::ServerHandle>,
) {
    cx.spawn(async move |cx| -> gpui_kit::Result<()> {
        let _server = server;
        let initial = crate::deep_link::from_args(&initial_args);
        if !initial.is_empty() {
            let initial_view = view.clone();
            if window_handle
                .update(cx, move |_, window, cx| {
                    initial_view.update(cx, |view, cx| {
                        view.apply_deep_links(initial, window, cx);
                    });
                })
                .is_err()
            {
                return Ok(());
            }
        }
        loop {
            let args = inbox.recv().await;
            let links = crate::deep_link::from_args(&args);
            if links.is_empty() {
                continue;
            }
            let current_view = view.clone();
            let applied = window_handle.update(cx, move |_, window, cx| {
                current_view.update(cx, |view, cx| {
                    view.apply_deep_links(links, window, cx);
                });
            });
            if applied.is_err() {
                break;
            }
        }
        Ok(())
    })
    .detach_and_log_err(cx);
}

/// Builds the options for the single application window.
///
/// The screenshot test opens the same window through the headless renderer so
/// it captures the real title, size and app id rather than a copy.
#[must_use]
pub fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(120.), px(120.)),
            size: size(px(960.), px(640.)),
        })),
        titlebar: Some(TitlebarOptions {
            title: Some(WINDOW_TITLE.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        app_id: Some(WINDOW_TITLE.to_owned()),
        ..Default::default()
    }
}

fn window_is_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

/// Builds the notes store for the current run, honouring `APP_DRY_RUN`.
///
/// The initial load and the error page's Retry both construct their model
/// through this helper so a dry-run session never starts writing after a
/// retry.
fn build_notes_store(paths: &AppPaths, hooks: &Hooks) -> NotesStore {
    if hooks.dry_run() {
        NotesStore::with_dry_run(paths.notes_file())
    } else {
        NotesStore::new(paths.notes_file())
    }
}

/// What the root view is currently showing.
enum ViewState {
    Ready(NotesModel),
    Error { message: String },
}

/// Root view of the application.
pub struct AppView {
    paths: AppPaths,
    hooks: Hooks,
    settings: Settings,
    theme_preference: ThemePreference,
    state: ViewState,
    title_input: Entity<InputState>,
    body_input: Entity<InputState>,
    focus_handle: gpui_kit::FocusHandle,
    _subscriptions: Vec<Subscription>,
    status: Option<String>,

    language: Language,
    about_info: AboutInfo,
    about_open: bool,
    updates: UpdateState,
    update_fetcher: Rc<dyn UpdateFetcher>,
    history: History,
    keybindings: Keybindings,
    keybindings_open: bool,
    keybindings_status: Option<String>,
    capturing: Option<String>,
    palette: Palette,
}

impl AppView {
    /// Builds the view, loading settings and the notes file from `paths`.
    ///
    /// A corrupt settings file falls back to defaults; a corrupt notes file
    /// switches the view to [`ErrorPage`] until the user retries. Environment
    /// hooks (`APP_THEME`, `APP_DRY_RUN`) are read from the process
    /// environment; see [`crate::env`].
    pub fn new(window: &mut Window, cx: &mut Context<Self>, paths: AppPaths) -> Self {
        Self::new_with_hooks(window, cx, paths, Hooks::from_env())
    }

    /// Builds the view with explicit environment hooks; tests use this to
    /// exercise `APP_THEME` and `APP_DRY_RUN` without touching process globals.
    pub fn new_with_hooks(
        window: &mut Window,
        cx: &mut Context<Self>,
        paths: AppPaths,
        hooks: Hooks,
    ) -> Self {
        let settings_path = paths.settings_file();
        let settings = Settings::load(&settings_path)
            .unwrap_or_else(|_| Settings::empty(settings_path))
            .with_dry_run(hooks.dry_run());
        let system_dark = window_is_dark(window);
        let theme_preference = hooks
            .theme()
            .and_then(ThemePreference::parse)
            .unwrap_or_else(|| settings.theme());
        theme::apply(cx, theme_preference.is_dark(system_dark));

        let language = settings
            .get(i18n::SETTING_KEY)
            .and_then(serde_json::Value::as_str)
            .and_then(Language::parse)
            .unwrap_or_default();
        let title_placeholder = i18n::text(language, Text::TitlePlaceholder);
        let body_placeholder = i18n::text(language, Text::BodyPlaceholder);

        let title_input = cx.new(|cx| InputState::new(window, cx).placeholder(title_placeholder));
        let body_input = cx.new(|cx| InputState::new(window, cx).placeholder(body_placeholder));
        let subscriptions = vec![
            cx.subscribe(&title_input, Self::on_input_edits),
            cx.subscribe(&body_input, Self::on_input_edits),
            cx.observe_window_appearance(window, Self::on_window_appearance_changed),
        ];

        let mut subscriptions = subscriptions;
        let weak = cx.weak_entity();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            if let Some(view) = weak.upgrade() {
                view.update(cx, |this, cx| this.handle_keystroke(event, window, cx));
            }
        }));

        let notes_store = build_notes_store(&paths, &hooks);
        let state = match NotesModel::open_with_store(notes_store) {
            Ok(model) => ViewState::Ready(model),
            Err(error) => ViewState::Error {
                message: error.to_string(),
            },
        };
        let focus_handle = cx.focus_handle();

        let keybindings = Keybindings::load(paths.prefs_file())
            .unwrap_or_else(|_| Keybindings::empty(paths.prefs_file()))
            .with_dry_run(hooks.dry_run());
        actions::apply_overrides(cx, &actions::KeyOverrides::new(), &keybindings.overrides());
        let palette = Palette::new(window, cx);
        let updates = UpdateState::from_setting(settings.get(about::SETTING_KEY));
        let about_info = AboutInfo::bundled();

        let mut view = Self {
            paths,
            hooks,
            settings,
            theme_preference,
            state,
            title_input,
            body_input,
            focus_handle,
            _subscriptions: subscriptions,
            status: None,

            language,
            about_info,
            about_open: false,
            updates,
            update_fetcher: Rc::new(NoNetworkFetcher),
            history: History::new(),
            keybindings,
            keybindings_open: false,
            keybindings_status: None,
            capturing: None,
            palette,
        };
        if view.hooks.dry_run() {
            view.hooks.record("enabled (no files will be written)");
        }
        view.sync_inputs(window, cx);
        view.focus_handle.focus(window, cx);

        let menus = view.localized_menus();
        cx.set_menus(menus);

        view
    }

    /// Copies the selected note's text into the inputs.
    fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, body) = match &self.state {
            ViewState::Ready(model) => model.selected_note().map_or_else(
                || (String::new(), String::new()),
                |note| (note.title.clone(), note.body.clone()),
            ),
            ViewState::Error { .. } => return,
        };
        self.title_input
            .update(cx, |state, cx| state.set_value(title, window, cx));
        self.body_input
            .update(cx, |state, cx| state.set_value(body, window, cx));
    }

    /// Persists an input edit onto the selected note.
    ///
    /// `InputEditsEvent` carries an immutable snapshot of the text after the
    /// edit, so this works while the emitting input is still mid-update. The
    /// other input is only read, never mutated here.
    #[allow(clippy::needless_pass_by_value)] // entity subscription callbacks pass the emitter by value
    fn on_input_edits(
        &mut self,
        input: Entity<InputState>,
        event: &InputEditsEvent,
        cx: &mut Context<Self>,
    ) {
        let Some((_, snapshot)) = event.edits().last() else {
            return;
        };
        let edited = snapshot.to_string();
        let is_title = input.entity_id() == self.title_input.entity_id();
        let other = if is_title {
            self.body_input.read(cx).value().to_string()
        } else {
            self.title_input.read(cx).value().to_string()
        };
        let (title, body) = if is_title {
            (edited, other)
        } else {
            (other, edited)
        };
        let result = match &mut self.state {
            ViewState::Ready(model) => model.update_selected(title, body, now_unix()),
            ViewState::Error { .. } => return,
        };
        match result {
            Ok(Some(inverse)) => {
                self.history.record(inverse);

                self.hooks.record("EditNote");
                self.status = None;
            }
            Ok(None) => {}
            Err(error) => {
                self.status = Some(i18n::with(
                    self.language,
                    Text::CouldNotSaveNote,
                    &error.to_string(),
                ));
            }
        }
        cx.notify();
    }

    fn create_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = match &mut self.state {
            ViewState::Ready(model) => model.create("", "", now_unix()),
            ViewState::Error { .. } => return,
        };
        match result {
            Ok((_note, inverse)) => {
                self.history.record(inverse);

                self.hooks.record("NewNote");
                self.status = None;
                self.sync_inputs(window, cx);
            }
            Err(error) => {
                self.status = Some(i18n::with(
                    self.language,
                    Text::CouldNotCreateNote,
                    &error.to_string(),
                ));
            }
        }
        cx.notify();
    }

    fn delete_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = match &mut self.state {
            ViewState::Ready(model) => model.delete_selected(),
            ViewState::Error { .. } => return,
        };
        match result {
            Ok(Some(inverse)) => {
                self.history.record(inverse);

                self.hooks.record("DeleteNote");
                self.status = None;
                self.sync_inputs(window, cx);
            }
            Ok(None) => {}
            Err(error) => {
                self.status = Some(i18n::with(
                    self.language,
                    Text::CouldNotDeleteNote,
                    &error.to_string(),
                ));
            }
        }
        cx.notify();
    }

    fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = match &mut self.state {
            ViewState::Ready(model) => self.history.undo(|edit| model.apply_edit(edit)),
            ViewState::Error { .. } => return,
        };
        self.finish_history(result, window, cx, Text::CouldNotUndo);
    }

    fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let result = match &mut self.state {
            ViewState::Ready(model) => self.history.redo(|edit| model.apply_edit(edit)),
            ViewState::Error { .. } => return,
        };
        self.finish_history(result, window, cx, Text::CouldNotRedo);
    }

    fn finish_history(
        &mut self,
        result: Result<bool, app_core::notes::StoreError>,
        window: &mut Window,
        cx: &mut Context<Self>,
        message: Text,
    ) {
        match result {
            Ok(true) => {
                self.status = None;
                self.sync_inputs(window, cx);
            }
            Ok(false) => {}
            Err(error) => {
                self.status = Some(i18n::with(self.language, message, &error.to_string()));
            }
        }
        cx.notify();
    }

    fn on_undo_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.undo(window, cx);
    }

    fn on_redo_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.redo(window, cx);
    }

    fn on_action_undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        self.undo(window, cx);
    }

    fn on_action_redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        self.redo(window, cx);
    }

    fn action_sentence(&self, id: &'static str) -> &'static str {
        i18n::action_sentence(self.language, id)
            .or_else(|| actions::def(id).map(|def| def.sentence))
            .unwrap_or(id)
    }

    fn localized_menus(&self) -> Vec<Menu> {
        let language = self.language;
        let titles = actions::MenuTitles {
            edit: i18n::text(language, Text::MenuEdit).to_owned(),
            view: i18n::text(language, Text::MenuView).to_owned(),
            help: i18n::text(language, Text::MenuHelp).to_owned(),
        };
        actions::menus_with(WINDOW_TITLE, &titles, &|def| {
            i18n::action_label(language, def.id)
                .unwrap_or(def.label)
                .to_owned()
        })
    }

    fn toggle_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let language = self.language.next();
        self.language = language;
        self.settings.set(
            i18n::SETTING_KEY,
            serde_json::Value::String(language.as_str().to_owned()),
        );
        let saved = self.settings.save();
        self.hooks.record("ToggleLanguage");
        let title = i18n::text(language, Text::TitlePlaceholder);
        self.title_input
            .update(cx, |state, cx| state.set_placeholder(title, window, cx));
        let body = i18n::text(language, Text::BodyPlaceholder);
        self.body_input
            .update(cx, |state, cx| state.set_placeholder(body, window, cx));
        let menus = self.localized_menus();
        cx.set_menus(menus);
        self.status = saved
            .err()
            .map(|error| i18n::with(language, Text::CouldNotSaveSettings, &error.to_string()));
        cx.notify();
    }

    fn on_toggle_language_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_language(window, cx);
    }

    fn on_action_toggle_language(
        &mut self,
        _: &ToggleLanguage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_language(window, cx);
    }

    fn open_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.about_open = true;
        self.keybindings_open = false;
        self.capturing = None;
        self.palette.close();
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.about_open = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn check_updates(&mut self, cx: &mut Context<Self>) {
        let version = self.about_info.version;
        let fetcher = Rc::clone(&self.update_fetcher);
        self.updates.check(version, fetcher.as_ref());
        cx.notify();
    }

    fn toggle_update_checks(&mut self, cx: &mut Context<Self>) {
        let enabled = !self.updates.enabled();
        self.updates.set_enabled(enabled);
        self.settings
            .set(about::SETTING_KEY, serde_json::Value::Bool(enabled));
        let saved = self.settings.save();
        self.hooks.record("ToggleUpdateChecks");
        self.status = saved.err().map(|error| {
            i18n::with(
                self.language,
                Text::CouldNotSaveSettings,
                &error.to_string(),
            )
        });
        cx.notify();
    }

    fn update_status_text(&self) -> String {
        let language = self.language;
        if !self.updates.enabled() {
            return i18n::text(language, Text::AboutUpdatesDisabled).to_owned();
        }
        match self.updates.status() {
            UpdateStatus::Idle | UpdateStatus::Disabled => {
                i18n::text(language, Text::AboutNotChecked).to_owned()
            }
            UpdateStatus::UpToDate { version } => {
                i18n::with(language, Text::AboutUpToDate, version)
            }
            UpdateStatus::Available { version } => {
                i18n::with(language, Text::AboutUpdateAvailable, version)
            }
            UpdateStatus::Failed { message } => {
                i18n::with(language, Text::AboutUpdateFailed, message)
            }
        }
    }

    fn on_open_about_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.open_about(window, cx);
    }

    fn on_action_open_about(&mut self, _: &OpenAbout, window: &mut Window, cx: &mut Context<Self>) {
        self.open_about(window, cx);
    }

    fn on_action_check_updates(
        &mut self,
        _: &CheckUpdates,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.check_updates(cx);
    }

    #[allow(clippy::unused_self)]
    fn action_label(&self, id: &'static str) -> &'static str {
        i18n::action_label(self.language, id)
            .or_else(|| actions::def(id).map(|def| def.label))
            .unwrap_or(id)
    }

    #[allow(clippy::unused_self)]
    fn action_tooltip(&self, id: &'static str) -> String {
        let sentence = self.action_sentence(id);
        actions::def(id)
            .and_then(|def| def.keys.first())
            .map_or_else(|| sentence.to_owned(), |key| format!("{sentence} ({key})"))
    }

    fn select_note(&mut self, id: NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let selected = match &mut self.state {
            ViewState::Ready(model) => model.select(id),
            ViewState::Error { .. } => false,
        };
        if selected {
            self.sync_inputs(window, cx);
        }
        cx.notify();
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = self.theme_preference.next();
        let system_dark = window_is_dark(window);
        self.theme_preference = next;
        self.settings.set_theme(next);
        let save_result = self.settings.save();
        theme::apply(cx, next.is_dark(system_dark));
        self.hooks.record("ToggleTheme");
        self.status = save_result.err().map(|error| {
            i18n::with(
                self.language,
                Text::CouldNotSaveSettings,
                &error.to_string(),
            )
        });
        cx.notify();
    }

    /// Re-applies the theme for `system_dark` when the preference is
    /// [`ThemePreference::System`]; fixed `Light`/`Dark` preferences ignore
    /// operating-system appearance changes.
    ///
    /// The window appearance observer calls this with the window's current
    /// appearance. Tests call it directly because the test platform does not
    /// expose OS appearance changes publicly.
    pub fn apply_system_appearance(&mut self, system_dark: bool, cx: &mut Context<Self>) {
        if self.theme_preference == ThemePreference::System {
            theme::apply(cx, system_dark);
            cx.notify();
        }
    }

    fn on_window_appearance_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_system_appearance(window_is_dark(window), cx);
    }

    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match NotesModel::open_with_store(build_notes_store(&self.paths, &self.hooks)) {
            Ok(model) => {
                self.state = ViewState::Ready(model);
                self.status = None;
                self.sync_inputs(window, cx);
            }
            Err(error) => {
                self.state = ViewState::Error {
                    message: error.to_string(),
                };
            }
        }
        cx.notify();
    }

    fn on_new_note_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_delete_note_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.delete_note(window, cx);
    }

    fn on_toggle_theme_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_theme(window, cx);
    }

    fn on_open_keybindings_click(
        &mut self,
        _: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_keybindings(window, cx);
    }

    fn on_retry_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.retry(window, cx);
    }

    fn on_action_new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        self.create_note(window, cx);
    }

    fn on_action_delete_note(
        &mut self,
        _: &DeleteNote,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.delete_note(window, cx);
    }

    fn on_action_toggle_theme(
        &mut self,
        _: &ToggleTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_theme(window, cx);
    }

    #[allow(clippy::unused_self)]
    fn on_action_quit(&mut self, _: &Quit, _: &mut Window, cx: &mut Context<Self>) {
        cx.quit();
    }

    fn on_action_open_palette(
        &mut self,
        _: &OpenPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_palette(window, cx);
    }

    fn on_action_close_palette(
        &mut self,
        _: &ClosePalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_palette(window, cx);
    }

    fn on_action_open_keybindings(
        &mut self,
        _: &OpenKeybindings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_keybindings(window, cx);
    }

    /// Opens the command palette with an empty query and focuses its input.
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.open(window, cx);
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_open() {
            self.palette.close();
            self.focus_handle.focus(window, cx);
            cx.notify();
        }
    }

    /// Shows the keybindings settings page instead of the notes editor.
    pub fn open_keybindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keybindings_open = true;
        self.about_open = false;
        self.keybindings_status = None;
        self.capturing = None;
        self.palette.close();
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_keybindings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keybindings_open = false;
        self.capturing = None;
        self.keybindings_status = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn begin_capture(&mut self, action_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.capturing = Some(action_id.to_owned());
        self.keybindings_status = None;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn set_binding(&mut self, action_id: &str, binding: String, cx: &mut Context<Self>) {
        let previous = self.keybindings.overrides();
        self.keybindings.set(action_id, [binding]);
        let saved = self.keybindings.save();
        self.hooks.record("SetKeybinding");
        let next = self.keybindings.overrides();
        actions::apply_overrides(cx, &previous, &next);
        self.keybindings_status = saved.err().map(|error| {
            i18n::with(
                self.language,
                Text::CouldNotSaveKeybindings,
                &error.to_string(),
            )
        });
        self.capturing = None;
        cx.notify();
    }

    fn reset_binding(&mut self, action_id: &str, cx: &mut Context<Self>) {
        let previous = self.keybindings.overrides();
        self.keybindings.reset(action_id);
        let saved = self.keybindings.save();
        self.hooks.record("ResetKeybinding");
        let next = self.keybindings.overrides();
        actions::apply_overrides(cx, &previous, &next);
        self.keybindings_status = saved.err().map(|error| {
            i18n::with(
                self.language,
                Text::CouldNotSaveKeybindings,
                &error.to_string(),
            )
        });
        cx.notify();
    }

    fn handle_keystroke(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(action_id) = self.capturing.clone() {
            cx.stop_propagation();
            if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                self.capturing = None;
                self.keybindings_status = None;
                cx.notify();
                return;
            }
            if event.keystroke.is_modifier_key() {
                return;
            }
            let os = cx.platform_info().os;
            if let Some(binding) = keybindings::binding_from_keystroke(&event.keystroke, os) {
                self.set_binding(&action_id, binding, cx);
            } else {
                self.keybindings_status =
                    Some(i18n::text(self.language, Text::KeybindingsNeedsModifier).to_owned());
                cx.notify();
            }
            return;
        }
        if self.keybindings_open
            && !self.palette.is_open()
            && event.keystroke.key == "escape"
            && !event.keystroke.modifiers.modified()
        {
            cx.stop_propagation();
            self.close_keybindings(window, cx);
            return;
        }
        if self.about_open
            && !self.palette.is_open()
            && event.keystroke.key == "escape"
            && !event.keystroke.modifiers.modified()
        {
            cx.stop_propagation();
            self.close_about(window, cx);
        }
    }

    fn palette_entries(&self) -> Vec<PaletteEntry> {
        actions::ACTIONS
            .iter()
            .filter_map(|def| {
                let action = actions::action_for(def.id)?;
                Some(PaletteEntry::new(
                    def.id,
                    self.action_label(def.id),
                    self.action_sentence(def.id),
                    def.icon,
                    action,
                ))
            })
            .collect()
    }

    fn render_palette(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entity = cx.entity();
        let confirm = entity.clone();
        let labels = PaletteLabels {
            placeholder: i18n::text(self.language, Text::PalettePlaceholder),
            aria_label: i18n::text(self.language, Text::PaletteAria),
            empty: i18n::text(self.language, Text::PaletteEmpty),
        };
        self.palette.render(
            self.palette_entries(),
            &labels,
            move |window, cx| {
                confirm.update(cx, |this, cx| this.close_palette(window, cx));
            },
            move |window, cx| {
                entity.update(cx, |this, cx| this.close_palette(window, cx));
            },
        )
    }

    fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;
        let language = self.language;
        let labels = AboutLabels {
            title: i18n::text(language, Text::AboutTitle),
            version: i18n::text(language, Text::AboutVersion),
            license: i18n::text(language, Text::AboutLicense),
            build: i18n::text(language, Text::AboutBuild),
            update_checks: i18n::text(language, Text::AboutUpdateChecks),
            on: i18n::text(language, Text::AboutOn),
            off: i18n::text(language, Text::AboutOff),
            check_updates: self.action_label(actions::CHECK_UPDATES),
            back: i18n::text(language, Text::AboutBack),
        };
        let entity = cx.entity();
        let check = entity.clone();
        let toggle = entity.clone();
        let back = entity;
        let page = AboutPage::new(
            self.about_info.clone(),
            self.updates.enabled(),
            self.update_status_text(),
            labels,
            Rc::new(move |_, _, cx| {
                check.update(cx, AppView::check_updates);
            }),
            Rc::new(move |_, _, cx| {
                toggle.update(cx, AppView::toggle_update_checks);
            }),
            Rc::new(move |_, window, cx| {
                back.update(cx, |this, cx| this.close_about(window, cx));
            }),
        );
        div()
            .id("about-page")
            .test_support()
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .on_action(cx.listener(Self::on_action_new_note))
            .on_action(cx.listener(Self::on_action_delete_note))
            .on_action(cx.listener(Self::on_action_toggle_theme))
            .on_action(cx.listener(Self::on_action_quit))
            .on_action(cx.listener(Self::on_action_open_palette))
            .on_action(cx.listener(Self::on_action_close_palette))
            .on_action(cx.listener(Self::on_action_open_keybindings))
            .on_action(cx.listener(Self::on_action_undo))
            .on_action(cx.listener(Self::on_action_redo))
            .on_action(cx.listener(Self::on_action_toggle_language))
            .on_action(cx.listener(Self::on_action_open_about))
            .on_action(cx.listener(Self::on_action_check_updates))
            .child(page)
            .when_some(self.render_palette(cx), gpui_kit::ParentElement::child)
            .into_any_element()
    }

    fn render_keybindings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;
        let overrides = self.keybindings.overrides();
        let rows = actions::ACTIONS
            .iter()
            .map(|def| BindingRow {
                id: def.id.to_owned(),
                label: self.action_label(def.id).to_owned(),
                sentence: self.action_sentence(def.id).to_owned(),
                keys: actions::effective_keys(def, &overrides),
                overridden: overrides.contains_key(def.id),
            })
            .collect();
        let labels = KeybindingsLabels {
            title: i18n::text(self.language, Text::KeybindingsTitle),
            back: i18n::text(self.language, Text::KeybindingsBack),
            rebind: i18n::text(self.language, Text::KeybindingsRebind),
            reset: i18n::text(self.language, Text::KeybindingsReset),
            press_key: i18n::text(self.language, Text::KeybindingsPressKey),
            capture: i18n::text(self.language, Text::KeybindingsCapture),
        };
        let entity = cx.entity();
        let rebind = entity.clone();
        let reset = entity.clone();
        let back = entity;
        let page = KeybindingsPage::new(
            rows,
            self.capturing.clone(),
            self.keybindings_status.clone(),
            labels,
            Rc::new(move |id, _, window, cx| {
                rebind.update(cx, |this, cx| this.begin_capture(id, window, cx));
            }),
            Rc::new(move |id, _, _window, cx| {
                reset.update(cx, |this, cx| this.reset_binding(id, cx));
            }),
            Rc::new(move |_, window, cx| {
                back.update(cx, |this, cx| this.close_keybindings(window, cx));
            }),
        );
        div()
            .id("keybindings-page")
            .test_support()
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .on_action(cx.listener(Self::on_action_new_note))
            .on_action(cx.listener(Self::on_action_delete_note))
            .on_action(cx.listener(Self::on_action_toggle_theme))
            .on_action(cx.listener(Self::on_action_quit))
            .on_action(cx.listener(Self::on_action_open_palette))
            .on_action(cx.listener(Self::on_action_close_palette))
            .on_action(cx.listener(Self::on_action_open_keybindings))
            .on_action(cx.listener(Self::on_action_undo))
            .on_action(cx.listener(Self::on_action_redo))
            .on_action(cx.listener(Self::on_action_toggle_language))
            .on_action(cx.listener(Self::on_action_open_about))
            .on_action(cx.listener(Self::on_action_check_updates))
            .child(page)
            .when_some(self.render_palette(cx), gpui_kit::ParentElement::child)
            .into_any_element()
    }

    fn render_header(&self, model: &NotesModel, cx: &mut Context<Self>) -> AnyElement {
        let border = cx.theme().border;
        let mut delete_button = Button::new("delete-note")
            .label(self.action_label(actions::DELETE_NOTE))
            .tooltip(self.action_tooltip(actions::DELETE_NOTE))
            .on_click(cx.listener(Self::on_delete_note_click));
        if model.selected().is_none() {
            delete_button = delete_button.disabled(true);
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child({
                let title = i18n::text(self.language, Text::Notes);

                div()
                    .id("notes-title")
                    .test_support()
                    .test_text(title)
                    .text_lg()
                    .child(title)
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("undo")
                            .label(self.action_label(actions::UNDO))
                            .tooltip(self.action_tooltip(actions::UNDO))
                            .disabled(!self.history.can_undo())
                            .on_click(cx.listener(Self::on_undo_click)),
                    )
                    .child(
                        Button::new("redo")
                            .label(self.action_label(actions::REDO))
                            .tooltip(self.action_tooltip(actions::REDO))
                            .disabled(!self.history.can_redo())
                            .on_click(cx.listener(Self::on_redo_click)),
                    )
                    .child(
                        Button::new("toggle-theme")
                            .label(self.action_label(actions::TOGGLE_THEME))
                            .tooltip(self.action_tooltip(actions::TOGGLE_THEME))
                            .on_click(cx.listener(Self::on_toggle_theme_click)),
                    )
                    .child(
                        Button::new("open-keybindings")
                            .label(self.action_label(actions::OPEN_KEYBINDINGS))
                            .tooltip(self.action_tooltip(actions::OPEN_KEYBINDINGS))
                            .on_click(cx.listener(Self::on_open_keybindings_click)),
                    )
                    .child(
                        Button::new("toggle-language")
                            .label(self.action_label(actions::TOGGLE_LANGUAGE))
                            .tooltip(self.action_tooltip(actions::TOGGLE_LANGUAGE))
                            .on_click(cx.listener(Self::on_toggle_language_click)),
                    )
                    .child(
                        Button::new("open-about")
                            .label(self.action_label(actions::OPEN_ABOUT))
                            .tooltip(self.action_tooltip(actions::OPEN_ABOUT))
                            .on_click(cx.listener(Self::on_open_about_click)),
                    )
                    .child(
                        Button::new("new-note")
                            .label(self.action_label(actions::NEW_NOTE))
                            .tooltip(self.action_tooltip(actions::NEW_NOTE))
                            .on_click(cx.listener(Self::on_new_note_click)),
                    )
                    .child(delete_button),
            )
            .into_any_element()
    }

    #[allow(clippy::unused_self)]
    fn render_sidebar(&self, model: &NotesModel, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;
        let muted = theme.muted;
        let muted_foreground = theme.muted_foreground;
        let border = theme.border;

        let rows = model.notes().iter().map(|note| {
            let id = note.id;
            let row_background = if model.selected() == Some(id) {
                background
            } else {
                muted
            };

            let display_title = if note.title.trim().is_empty() {
                i18n::text(self.language, Text::Untitled)
            } else {
                note.display_title()
            };

            div()
                .id(format!("note-{}", id.get()))
                .test_support()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(row_background)
                .text_color(foreground)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.select_note(id, window, cx);
                }))
                .child(
                    div()
                        .test_text(display_title.to_owned())
                        .child(display_title.to_owned()),
                )
                .into_any_element()
        });

        div()
            .w(px(240.))
            .h_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .border_r_1()
            .border_color(border)
            .bg(muted)
            .children(rows)
            .when(model.notes().is_empty(), |this| {
                this.child({
                    let empty = i18n::text(self.language, Text::NoNotesYet);

                    div()
                        .id("notes-empty")
                        .test_support()
                        .test_text(empty)
                        .px_2()
                        .py_2()
                        .text_sm()
                        .text_color(muted_foreground)
                        .child(empty)
                })
            })
            .into_any_element()
    }

    fn render_editor(&self, model: &NotesModel, cx: &mut Context<Self>) -> AnyElement {
        let muted_foreground = cx.theme().muted_foreground;

        let title_aria = i18n::text(self.language, Text::NoteTitleAria);
        let body_aria = i18n::text(self.language, Text::NoteBodyAria);

        model.selected_note().map_or_else(
            || {
                let empty = i18n::text(self.language, Text::SelectOrCreateNote);

                div()
                    .id("editor-empty")
                    .test_support()
                    .test_text(empty)
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(muted_foreground)
                    .child(empty)
                    .into_any_element()
            },
            |_| {
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .child(
                        Input::new(&self.title_input)
                            .id("note-title")
                            .aria_label(title_aria),
                    )
                    .child(
                        Input::new(&self.body_input)
                            .id("note-body")
                            .aria_label(body_aria),
                    )
                    .into_any_element()
            },
        )
    }

    fn render_notes(&self, model: &NotesModel, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let background = theme.background;
        let foreground = theme.foreground;
        let danger = theme.danger;
        let header = self.render_header(model, cx);
        let sidebar = self.render_sidebar(model, cx);
        let editor = self.render_editor(model, cx);

        div()
            .id("notes-app")
            .test_support()
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(background)
            .text_color(foreground)
            .on_action(cx.listener(Self::on_action_new_note))
            .on_action(cx.listener(Self::on_action_delete_note))
            .on_action(cx.listener(Self::on_action_toggle_theme))
            .on_action(cx.listener(Self::on_action_quit))
            .relative()
            .on_action(cx.listener(Self::on_action_open_palette))
            .on_action(cx.listener(Self::on_action_close_palette))
            .on_action(cx.listener(Self::on_action_open_keybindings))
            .on_action(cx.listener(Self::on_action_undo))
            .on_action(cx.listener(Self::on_action_redo))
            .on_action(cx.listener(Self::on_action_toggle_language))
            .on_action(cx.listener(Self::on_action_open_about))
            .on_action(cx.listener(Self::on_action_check_updates))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .child(sidebar)
                    .child(editor),
            )
            .when_some(self.status.clone(), |this, status| {
                this.child(
                    div()
                        .id("status-message")
                        .test_support()
                        .test_text(status.clone())
                        .px_4()
                        .py_2()
                        .text_sm()
                        .text_color(danger)
                        .child(status),
                )
            })
            .when_some(self.render_palette(cx), gpui_kit::ParentElement::child)
            .into_any_element()
    }
}

impl AppView {
    /// Replaces the update fetcher used by "Check for Updates".
    ///
    /// The default [`NoNetworkFetcher`] stays offline; tests inject a fake
    /// fetcher here to observe checks without touching the network.
    #[must_use]
    pub fn with_update_fetcher(mut self, fetcher: Rc<dyn UpdateFetcher>) -> Self {
        self.update_fetcher = fetcher;
        self
    }

    /// Applies `app://` links from start-up arguments or a forwarded launch.
    ///
    /// - `app://note/<id>` selects an existing note; a missing id sets a
    ///   status message and leaves the selection alone.
    /// - `app://new?title=..&body=..` creates and selects a note and records
    ///   the inverse in the undo history.
    /// - Unknown `app://` URLs set a status message.
    ///
    /// Handled links bring the window to the front and request a redraw.
    pub fn apply_deep_links(
        &mut self,
        links: impl IntoIterator<Item = DeepLink>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        for link in links {
            match link {
                DeepLink::SelectNote(id) => match &mut self.state {
                    ViewState::Ready(model) => {
                        if model.select(id) {
                            self.status = None;
                            self.sync_inputs(window, cx);
                        } else {
                            self.status = Some(i18n::with(
                                self.language,
                                Text::DeepLinkUnknownNote,
                                &id.to_string(),
                            ));
                        }
                        changed = true;
                    }
                    ViewState::Error { .. } => {}
                },
                DeepLink::NewNote { title, body } => {
                    let result = match &mut self.state {
                        ViewState::Ready(model) => Some(model.create(title, body, now_unix())),
                        ViewState::Error { .. } => None,
                    };
                    if let Some(result) = result {
                        match result {
                            Ok((_note, inverse)) => {
                                self.history.record(inverse);
                                self.hooks.record("NewNote");
                                self.status = None;
                                self.sync_inputs(window, cx);
                            }
                            Err(error) => {
                                self.status = Some(i18n::with(
                                    self.language,
                                    Text::CouldNotCreateNote,
                                    &error.to_string(),
                                ));
                            }
                        }
                        changed = true;
                    }
                }
                DeepLink::Unknown(url) => {
                    self.status = Some(i18n::with(self.language, Text::DeepLinkUnsupported, &url));
                    changed = true;
                }
            }
        }
        if changed {
            window.activate_window();
            cx.notify();
        }
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.state {
            ViewState::Error { message } => {
                let page = ErrorPage::new(message.clone())
                    .title(i18n::text(self.language, Text::ErrorTitle))
                    .retry_label(i18n::text(self.language, Text::ErrorRetry));

                page.on_retry(cx.listener(Self::on_retry_click))
                    .into_any_element()
            }
            ViewState::Ready(model) => {
                if self.about_open {
                    self.render_about(cx)
                } else if self.keybindings_open {
                    self.render_keybindings(cx)
                } else {
                    self.render_notes(model, cx)
                }
            }
        }
    }
}
