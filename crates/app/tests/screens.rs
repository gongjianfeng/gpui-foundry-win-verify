//! Offscreen screenshot test for the notes window.
//!
//! This is a separate test binary (`[[test]] name = "screens"`) because it
//! starts a real headless renderer, unlike `tests/it.rs`, which runs on GPUI's
//! `TestPlatform` only. On Linux it renders the window in light and dark
//! through `HeadlessAppContext` + `current_headless_renderer()` (Mesa lavapipe
//! inside `tools/screens/`) and writes `target/screens/<name>.png` and
//! `target/screens/<name>-dark.png`.
//!
//! macOS and Windows always skip: the real Mac platform can only be created on
//! the main thread (zed #67713) and tests run on worker threads, and gpui 0.3
//! has no headless renderer on Windows (`current_headless_renderer()` returns
//! `Ok(None)`). On Linux a missing renderer skips locally, but fails when `CI`
//! is set so CI cannot go green without rendering.
//!
//! `minimal` smoke-renders the notes screen only (non-blank assertion, no
//! baseline). standard/full also render the palette and settings pages and,
//! when `CI` is set, compare every image against the approved Linux baselines
//! in `crates/app/tests/screens/linux/`; `GPUI_STACK_SHOTS=update`
//! (`mise run screens -- update`) approves changed images.

#![allow(clippy::unwrap_used)]

mod common;

// Lives beside the approved baseline PNGs in `tests/screens/`.
#[path = "screens/approved.rs"]
mod approved;

use std::{
    collections::HashSet,
    env,
    future::Future as _,
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
    task::{Context as TaskContext, Poll, Waker},
};

use app::{
    actions,
    app::{AppView, WINDOW_TITLE, window_options},
    assets::AppAssets,
    settings::{Settings, ThemePreference},
};
use app_core::{
    domain::{Note, NoteId, NotesDocument},
    notes::NotesStore,
    paths::AppPaths,
};
use common::TempDir;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, AssetSource, Entity, HeadlessAppContext, Task, WindowBounds,
    platform::{current_headless_renderer, current_platform},
    test::TestWindowExt as _,
};
use image::{GenericImageView as _, RgbaImage};

/// Frames rendered before a screenshot so late layout, fonts and assets land.
const SETTLE: usize = 8;

/// Test-only hook: set to `1` to behave as if no headless renderer exists,
/// which exercises the CI guard on machines that do have a renderer.
const SIMULATE_NO_RENDERER: &str = "SCREENS_SIMULATE_NO_RENDERER";

/// Switches the opened window to the UI state a screen captures.
type Prepare = fn(&mut HeadlessAppContext, AnyWindowHandle, &Entity<AppView>);

/// One screen: its output name, the data it shows and the UI state to enter.
struct Screen {
    name: &'static str,
    seed: fn(&AppPaths),
    /// Extra state after the window opens; `None` captures the notes view.
    prepare: Option<Prepare>,
}

// Screens captured in light and dark. Keep this list small: approved
// baselines are reviewed by hand, so only representative screens belong here.

const SCREENS: &[Screen] = &[
    Screen {
        name: "notes",
        seed: seed_notes,
        prepare: None,
    },
    Screen {
        name: "palette",
        seed: seed_notes,
        prepare: Some(prepare_palette),
    },
    Screen {
        name: "settings",
        seed: seed_notes,
        prepare: Some(prepare_settings),
    },
];

/// Opens the command palette over the seeded notes.
fn prepare_palette(cx: &mut HeadlessAppContext, handle: AnyWindowHandle, view: &Entity<AppView>) {
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.open_palette(window, cx));
    })
    .expect("open the palette for the palette screen");
}

/// Opens the keybindings settings page over the seeded notes.
fn prepare_settings(cx: &mut HeadlessAppContext, handle: AnyWindowHandle, view: &Entity<AppView>) {
    cx.update_window(handle, |_, window, cx| {
        view.update(cx, |view, cx| view.open_keybindings(window, cx));
    })
    .expect("open the settings page for the settings screen");
}

#[test]
fn renders_notes_window_in_light_and_dark() {
    if let Err(reason) = platform_gate() {
        println!("screens: skipped: {reason}");
        return;
    }
    render_all_screens();
}

#[test]
fn missing_renderer_skips_locally_but_fails_in_ci() {
    assert!(renderer_skip_reason(true, true).is_none());
    assert!(renderer_skip_reason(true, false).is_none());
    assert!(renderer_skip_reason(false, false).is_some());
    let panicked = std::panic::catch_unwind(|| renderer_skip_reason(false, true)).is_err();
    assert!(panicked, "CI must fail when the renderer is missing");
}

#[test]
fn platform_skip_reason_names_the_platform_without_a_renderer() {
    #[cfg(target_os = "macos")]
    assert!(platform_skip_reason().unwrap().contains("macOS"));
    #[cfg(target_os = "windows")]
    {
        let reason = platform_skip_reason().unwrap();
        assert!(reason.contains("Windows"));
        assert!(reason.contains("no headless renderer"));
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    assert!(platform_skip_reason().is_none());
}

/// Returns `Ok(())` when this platform can render, or the reason to skip.
fn platform_gate() -> Result<(), String> {
    if simulates_no_renderer() {
        return renderer_skip_reason(false, ci_set())
            .map_or(Ok(()), |reason| Err(format!("{reason} (simulated)")));
    }
    if let Some(reason) = platform_skip_reason() {
        return Err(reason);
    }
    match current_headless_renderer() {
        Ok(Some(_)) => Ok(()),
        Ok(None) => renderer_skip_reason(false, ci_set()).map_or(Ok(()), Err),
        Err(error) => {
            assert!(
                !ci_set(),
                "CI is set but the headless GPU renderer failed to start: {error}"
            );
            Err(format!("headless GPU renderer failed to start: {error}"))
        }
    }
}

/// Platforms that can never render the offscreen screens, with the reason.
fn platform_skip_reason() -> Option<String> {
    if cfg!(target_os = "windows") {
        return Some(
            "Windows: gpui 0.3 has no headless renderer \
             (current_headless_renderer() returns None); \
             run `mise run screens` in the Linux container"
                .to_owned(),
        );
    }
    if cfg!(target_os = "macos") {
        return Some(
            "macOS: GPUI's Mac platform can only be created on the main thread; \
             run `mise run screens` in the Linux container"
                .to_owned(),
        );
    }
    None
}

fn renderer_skip_reason(available: bool, ci: bool) -> Option<String> {
    if available {
        return None;
    }
    assert!(
        !ci,
        "CI is set but no headless GPU renderer is available; install \
         mesa-vulkan-drivers or run `mise run screens` in the Linux container"
    );
    Some(
        "no headless GPU renderer (install mesa-vulkan-drivers or run `mise run screens`)"
            .to_owned(),
    )
}

fn ci_set() -> bool {
    env::var_os("CI").is_some()
}

fn simulates_no_renderer() -> bool {
    env::var_os(SIMULATE_NO_RENDERER).is_some()
}

fn render_all_screens() {
    for screen in SCREENS {
        let light_name = format!("{}.png", screen.name);
        let dark_name = format!("{}-dark.png", screen.name);
        let light = save_and_check(screen, false, &light_name);
        let dark = save_and_check(screen, true, &dark_name);
        assert_ne!(
            light.as_raw(),
            dark.as_raw(),
            "screen `{}`: light and dark screenshots must differ",
            screen.name
        );
    }
}

fn save_and_check(screen: &Screen, dark: bool, file_name: &str) -> RgbaImage {
    let captured = capture(screen, dark);
    let (width, height) = captured.dimensions();
    assert!(
        width > 0 && height > 0,
        "{file_name}: screenshot must not be empty"
    );
    assert_eq!(
        (width, height),
        expected_size(),
        "{file_name}: screenshot size must match the window bounds at the headless 2x scale"
    );
    let colors = distinct_colors(&captured);
    assert!(
        colors > 2,
        "{file_name}: screenshot looks blank ({colors} distinct color(s))"
    );
    let path = save_png(file_name, &captured);
    let decoded = image::open(&path).expect("saved screenshot opens as an image");
    assert_eq!(
        decoded.dimensions(),
        (width, height),
        "{file_name}: saved PNG dimensions"
    );
    println!(
        "screens: wrote {} ({width}x{height}, {colors} colors)",
        path.display()
    );

    approved::check(file_name, &captured);

    captured
}

/// Pixel size of the real window on the headless test platform's fixed 2x
/// scale. Derived from `window_options()` so a window-size change shows up as
/// a deliberate baseline difference instead of passing silently.
fn expected_size() -> (u32, u32) {
    const SCALE: u32 = 2;
    let Some(WindowBounds::Windowed(bounds)) = window_options().window_bounds else {
        panic!("window_options sets windowed bounds");
    };
    (
        u32::from(bounds.size.width) * SCALE,
        u32::from(bounds.size.height) * SCALE,
    )
}

/// Seeds the notes file shown in the screenshot.
fn seed_notes(paths: &AppPaths) {
    let document = NotesDocument::with_notes(vec![
        Note::new(
            NoteId::new(1),
            "Welcome",
            "A small notes app built with gpui-kit. Edit me, or create a new note.",
            1_700_000_000,
        ),
        Note::new(
            NoteId::new(2),
            "Groceries",
            "Milk, eggs, bread",
            1_700_000_100,
        ),
    ]);
    NotesStore::new(paths.notes_file())
        .save(&document)
        .expect("seed notes.json");
}

/// Writes the theme preference so `AppView::new` applies the requested palette.
fn seed_settings(paths: &AppPaths, dark: bool) {
    let mut settings = Settings::empty(paths.settings_file());
    let preference = if dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    };
    settings.set_theme(preference);
    settings.save().expect("seed settings.json");
}

/// Opens the real main window offscreen and returns one settled frame.
fn capture(screen: &Screen, dark: bool) -> RgbaImage {
    let dir = TempDir::new(if dark {
        "screens-dark"
    } else {
        "screens-light"
    });
    let paths = AppPaths::from_root(dir.path());
    (screen.seed)(&paths);
    seed_settings(&paths, dark);

    let assets: Arc<dyn AssetSource> = Arc::new(AppAssets);
    let mut cx = HeadlessAppContext::with_platform(
        current_platform(true).text_system(),
        assets,
        current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        actions::register(cx, WINDOW_TITLE);
    });

    let opening = cx.update(|cx| {
        let mut options = window_options();
        options.focus = false;
        options.show = false;
        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| AppView::new(window, cx, paths))
        })
    });
    cx.run_until_parked();
    let (handle, view) = ready(opening).expect("open_window failed");
    if let Some(prepare) = screen.prepare {
        prepare(&mut cx, handle, &view);
        cx.run_until_parked();
    }

    settle(&mut cx, handle);
    cx.capture_screenshot(handle)
        .expect("capture_screenshot failed")
}

fn settle(cx: &mut HeadlessAppContext, handle: AnyWindowHandle) {
    for _ in 0..SETTLE {
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .expect("render_frame failed");
    }
    cx.run_until_parked();
}

fn ready<T: 'static>(task: Task<T>) -> T {
    let mut task = pin!(task);
    match task
        .as_mut()
        .poll(&mut TaskContext::from_waker(Waker::noop()))
    {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("task not ready after run_until_parked"),
    }
}

fn distinct_colors(image: &RgbaImage) -> usize {
    image
        .pixels()
        .map(|pixel| pixel.0)
        .collect::<HashSet<_>>()
        .len()
}

/// PNG output directory: always `<repo>/target/screens`.
///
/// Deliberately not `CARGO_TARGET_DIR`: `tools/screens.sh` points that at a
/// container build directory, and the PNG files must stay in the mounted
/// project so CI can upload them.
fn screens_dir() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .ancestors()
        .nth(2)
        .expect("crates/app lives two levels under the repository root");
    repo_root.join("target/screens")
}

fn save_png(file_name: &str, image: &RgbaImage) -> PathBuf {
    let dir = screens_dir();
    std::fs::create_dir_all(&dir).expect("create target/screens");
    let path = dir.join(file_name);
    image.save(&path).expect("save PNG");
    path
}
