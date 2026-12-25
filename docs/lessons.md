# GPUI lessons

Pitfalls and workarounds collected while building on GPUI and gpui-kit 1.1.0.
Keep this file updated when a subtle bug costs you time.

## `on_next_frame` instead of notifying during paint

Calling `cx.notify()` from code that runs *during* paint (inside an element's
`prepaint`/`paint`, a layout closure, or while a parent is rendering) can
request a frame while the frame is still being built and cause redraw loops or
warnings. When a paint-time observation needs to change state, schedule it
with `window.on_next_frame(cx, |window, cx| { ... })` and notify from there.
`Theme::update` and `cx.refresh_windows()` are safe from event handlers, not
from paint.

## The root view holds its own `FocusHandle`

Key bindings and `.on_action(...)` dispatch from the focused node up the
element tree. If nothing is focused, an action bound at the window level never
reaches your view. Give the root view a `FocusHandle` created with
`cx.focus_handle()`, attach it with `.track_focus(&self.focus_handle)` on the
root element, and call `self.focus_handle.focus(window, cx)` once the window
exists. Keep the handle on the view so child focus changes restore to it.

## Overlays: `deferred` + `occlude`

Elements drawn later in the tree paint above earlier siblings, but they still
receive hit tests only where they are actually laid out. A popover, tooltip or
overlay placed in normal flow can be clipped by its ancestor or let clicks
fall through to content underneath. Use GPUI's `deferred(...)` element to draw
the overlay in a later layer, and wrap it in `.occlude()` so pointer events are
captured instead of leaking to the view below. Prefer a full-window overlay
root (gpui-kit's `Root` already hosts dialogs and notifications this way).

## Image atlas: LRU + `drop_image`

GPUI caches decoded images in an atlas keyed by `ImageId`. Loading many images
(e.g. a virtualized list of thumbnails) without bound grows the atlas and GPU
memory. Keep a small LRU of live image ids and call
`cx.drop_image(image_id, window)` (or drop the `ImageSource` entity) for
evicted entries; dropping only the Rust handle is not enough while the atlas
still holds the entry. Re-rendering after eviction re-requests the image.

## `open_window` returns a `Task`

`gpui_kit::open_window` (like `App::open_window`) does not return a window
synchronously: it returns `Task<Result<(AnyWindowHandle, Entity<V>)>>` that
resolves after the window is created. Dropping the task before it resolves
cancels the request. Call `.detach_and_log_err(cx)` when you do not need the
handle, or hold the task and `cx.spawn(...).await` it. In tests,
`TestAppContext::open_window` is synchronous; `gpui_kit::open_window` needs
`cx.run_until_parked()` before polling the task.

## Register the `AssetSource` before opening a window

Icons and assets are looked up through the application's `AssetSource`. If
you forget to register one (or register it after the first frame), gpui-kit
components render blank icons and `load` errors are logged. Compose your own
assets with the bundled ones so component icons keep working:

```rust
gpui_kit::application()
    .with_assets(AppAssets) // AppAssets::load delegates to gpui_kit::assets::Assets
    .run(|cx| { gpui_kit::init(cx); /* open_window */ });
```

In tests that only render the view, `gpui_kit::init(cx)` is enough; register
assets when an asset is actually read.

## Test harness notes

- `#[gpui_kit::test]` runs on `TestPlatform`; it needs no display server or
  GPU and works on macOS, Linux and Windows CI. It does **not** render pixels.
- Prefer `window.click("id", cx)` and `window.input("text", cx)` from
  `gpui_kit::test::TestWindowExt`; give testable elements stable `.id(...)`
  and `.test_support()`.
- Use `cx.add_window_view(...)` and `VisualTestContext::update(|window, cx| ...)`
  when you want the window-level context; `dispatch_action` and
  `simulate_input` live on it.
- `InputState::set_value` clears undo history and does **not** emit
  `InputEvent::Change`, which is what keeps programmatic sync from looping
  back into change handlers.
- `window_texts(window)` only reports text that called `.test_text(...)` (or
  came from a component that records its own text, such as `Button` or
  `Command`). A plain `div().child("Notes")` is silently absent; wrap the text
  element with `.test_text(text)` from `gpui_kit::base::TestTextExt`, or give
  it an `.aria_label(...)` / control label and read `window.find(id).label()`.
  Input placeholders are observable with `window.find(id).placeholder()`.

## Offscreen screenshots and the Linux container

- **macOS cannot render on a test thread.** `MacPlatform::new` asserts it runs
  on the main thread (zed #67713), even with `headless = true`;
  `--test-threads=1` does not help because ordinary tests still run on a
  worker thread. The `screens` target therefore prints a skip reason and passes
  on macOS; real renders happen in the Linux container (`mise run screens`).
  Windows has no headless renderer at all: gpui 0.3's
  `current_headless_renderer()` returns `Ok(None)` and the test platform is a
  `NoopTextSystem`, so `tests/screens.rs` skips there too and Windows CI
  excludes the binary.
- **No Xvfb or display server.** `HeadlessAppContext` +
  `current_headless_renderer()` draws to an offscreen texture. On Linux the
  renderer is Mesa lavapipe (`mesa-vulkan-drivers`); without it the probe
  returns `Ok(None)`. `VK_DRIVER_FILES` is only needed for real X11 windows on
  old Mesa, not here.
- **A missing renderer must not turn CI green.** Without `CI`, the test prints
  what to install and skips; with `CI` set (the container sets `CI=1`, GitHub
  Actions sets it too) it asserts. Reproduce the failure on any machine with
  `CI=1 SCREENS_SIMULATE_NO_RENDERER=1 cargo nextest run -p <app> --test screens`.
- **Render the real window setup.** The screens test calls
  `app::window_options()` and only flips `focus`/`show` off, seeds
  `settings.json` so `AppView::new` applies the light/dark palette, and
  registers `AppAssets`. A hand-built copy of the window would drift from the
  app.
- **Wait 8 frames (`SETTLE`).** `run_until_parked()` plus `render_frame` in a
  loop, then capture. Screens that load images need extra care: GPUI's image
  atlas packs in draw order (zed #67729), so wait until image loads stop
  starting before capturing.
- **Keep screenshot output out of `CARGO_TARGET_DIR`.** `tools/screens.sh`
  points `CARGO_TARGET_DIR` at `<repo>/target/linux-<arch>` for build cache;
  the test derives the repo root from `CARGO_MANIFEST_DIR` and writes
  `target/screens/` so CI can upload it.
- **Root container, host files.** The container runs as root;
  `tools/screens.sh` installs an `EXIT` trap that chowns `target/screens`, the
  build cache and the baselines directory back to the host uid/gid, even when
  the test fails.
- **Never `--platform` emulate.** Build and run the container on the host
  architecture (native arm64 on Apple silicon); emulation is many times slower
  and produces different pixels.
- **Pin the fonts in the image.** Approved screenshots are only comparable on
  the same renderer *and* fonts; the image installs `fonts-dejavu-core` and
  `fonts-noto-cjk`. Local runs outside the container may render differently —
  never use them to approve baselines.
- **Compare and approve only in CI.** A run without `CI` writes
  `target/screens/` renders but never compares or rewrites baselines; the
  container sets `CI=1` and GitHub Actions sets it too. macOS skips before
  rendering, so pixel comparison only happens in the Linux container.
- **Compare only on the renderer that approved the baselines.** `CI` alone is
  not enough on a plain runner: `test-linux` and the template self-check
  exclude the `screens` binary with `-E 'not binary(screens)'`, because their
  Mesa version and font set are not the `tools/screens/` image. The
  screens-linux job runs `./tools/screens.sh`, the same image as local
  approval. Do not "fix" a comparison failure by rendering in a second
  environment — approve on the container renderer instead.
- **The thresholds do different jobs.** `PIXEL_TOLERANCE = 24` (per channel)
  absorbs anti-aliasing and font-hinting jitter. `CHANGED_SHARE = 0.002` is the
  checking limit: above 0.2% changed pixels the test fails and writes
  `target/screens/<name>.diff.png` (changed pixels red, unchanged dimmed to one
  third). `UPDATE_SHARE = 0.0003` is an order of magnitude lower so
  `GPUI_STACK_SHOTS=update` still rewrites real small changes for review, while
  render noise does not churn the files. A missing or resized baseline is never
  "close enough": checking fails and update writes it.
- **Approval is explicit, human-reviewed, and never in CI.** Pass
  `GPUI_STACK_SHOTS=update` (`mise run screens -- update`, or the manual
  `screens-update` workflow when you have no Docker) to rewrite changed
  baselines; the diff stays in `target/screens/` for review. Look at every
  changed PNG under `crates/app/tests/screens/linux/` before committing. CI
  only checks, so a stale baseline fails instead of silently approving.
- **Baselines are plain PNGs, not Git LFS.** Keep
  `crates/app/tests/screens/linux/` in the ordinary checkout so CI needs no
  LFS step. `minimal` has no baselines: cargo-generate's `ignore` takes exact
  paths, so adding a screen means listing each new PNG in
  `[conditional.'preset == "minimal"'] ignore` and the expected trees.
- **`HeadlessAppContext` is gpui 0.3.0 API.** Upstream gpui main replaced it
  with `TestAppContext::builder()...open_headless_window()`; when gpui-kit
  upgrades, migrate the capture helper in `tests/screens.rs` and re-approve
  baselines.

## Driver previews and perf baselines

- **The driver is opt-in and debug-only.** `mise run shot` and `mise run perf`
  build with the app's `driver` cargo feature (`driver = ["gpui-kit/driver"]`,
  off by default). The upstream driver only starts when `debug_assertions` is
  on and `GPUI_KIT_DRIVER=stdin` (or `socket:<path>`); release builds ignore it
  unless `driver-in-release` is enabled. Never turn the feature on for release
  artifacts.
- **Needs a desktop session; never in CI.** macOS headless runners have no
  `gui/<uid>` launchd domain and Linux runners have no `DISPLAY` or
  `WAYLAND_DISPLAY`. Both scripts check first, print a skip reason and exit 0;
  `CI` skips immediately. `DRIVER_HEADLESS=1` forces the skip path when testing
  that behavior.
- **Seed a temporary data directory.** The scripts point `APP_DATA_DIR` (and
  `APP_INSTANCE_SOCKET` on standard/full) at a fresh temp dir, seed fixed notes
  and light settings, fix the logical window size with
  `GPUI_KIT_DRIVER_SIZE=960x640`, and send `frame 8` before each screenshot.
  With the same seed on the same host the PNGs are byte-identical across runs.
  Never aim shot/perf at your real data directory.
- **Stdout belongs to the driver.** It answers one JSON line per command.
  Dry-run logging (`APP_DRY_RUN=1`) and warnings go to stderr so those replies
  stay parseable; `shot.sh` asserts one `{"ok":true...}` reply per command.
- **`secondary-` works in driver commands.** `key secondary-shift-p` and
  `key secondary-,` go through `Keystroke::parse_with_os`, so palette and
  settings shortcuts resolve per host OS like the bindings do.
- **Previews are not baselines.** Driver screenshots use the host renderer
  (Metal on macOS); approved baselines come only from the Linux container
  renderer (`mise run screens`). Look at `target/shots/*.png` while iterating,
  but approve changes in the container.
- **`--locked` needs driver dependencies in `Cargo.lock`.** Enabling a feature
  changes the `gpui-kit` dependency list in the lock file; the committed
  `Cargo.lock` already lists the driver dependencies so both default and
  `--features driver` builds pass `--locked`. If a future gpui-kit release
  changes them, build once without `--locked` in a generated project and copy
  the resulting `gpui-kit` block back into the template lock file.
- **Latency numbers include a settled frame.** Driver replies to `click` and
  `key` wait for one rendered frame, so `key_ms` / `click_ms` in
  `target/perf/baseline.txt` measure dispatch + repaint (~one frame), not raw
  input handling. Compare medians on the same machine; the first launch right
  after a build is an outlier.

## Keybinding overrides need `Unbind` for stale keys

GPUI's keymap is append-only: `bind_keys` never removes a binding, and a
binding added later wins at the same context depth. Re-binding an action
therefore means two things: append the new key binding, and append an
`Unbind(action.name())` for every old key that is no longer effective. Without
the `Unbind`, the default shortcut keeps working alongside the override; with
it, `bindings_for_action` hides the stale key from the palette/tooltip hints.
`actions::apply_overrides(previous, next)` does both from the previous and next
override maps.

## Capture new shortcuts with `intercept_keystrokes`

Key bindings are dispatched before element `on_key_down` listeners, so a
listener cannot stop a shortcut from firing while the keybindings page is
capturing a new key. Register an app-level interceptor with
`cx.intercept_keystrokes(...)` (view it through `WeakEntity::upgrade` so it can
call the view) and call `cx.stop_propagation()` there while capturing; the
interceptor runs before key binding resolution, so pressing an already-bound
key records it instead of triggering the action.

## Waking foreground tasks from a socket thread

`app::instance::Inbox` is a tiny single-consumer queue: `InboxSender::push`
runs on the single-instance listener thread, stores the message and calls the
stored `Waker`. With the real platform that is fine — the foreground
executor's `schedule_local` goes through `dispatch_on_main_thread`. GPUI's
`TestScheduler`, however, panics (`assert_correct_thread`) when a runnable is
scheduled from another thread. Tests therefore let forwarded messages queue in
the inbox *before* polling `Inbox::recv` (the first poll sees the queue and
returns `Ready` on the test thread), and only exercise the waker with a push
made on the test thread itself. Keep the same shape when adding tests around
`spawn_link_delivery`.

## Single-instance socket paths and shutdown

Unix socket paths are limited by `SUN_LEN` (about 104 bytes on macOS). The
production path is short (`$XDG_RUNTIME_DIR/<id>.sock` or
`<data_dir>/instance.sock`), but tests that build a temp directory under
`$TMPDIR` easily exceed it — use the short `/tmp/g13-...` helper in the tests.
`InstanceServer::start` polls a non-blocking listener every 5 ms instead of
blocking in `accept()`, so dropping `ServerHandle` joins promptly even if the
socket file was removed from underneath it. `ServerHandle` must stay alive for
the whole app run; in standard/full the delivery task owns it.


## Windows

- **CRLF breaks the gates; `.gitattributes` is required.** Without
  `.gitattributes` (`* text=auto eol=lf`, `*.sh text eol=lf`, `*.png binary`)
  a Windows checkout and every generated project come out CRLF; `cargo fmt
  --check` then reports "Incorrect newline style" and `taplo fmt --check` fails
  every TOML file. The file ships in all three presets and the expected trees
  list it; keep the index at LF (`git add --renormalize .` should show no
  diff).
- **Windows has no headless renderer.** gpui 0.3 returns `Ok(None)` from
  `current_headless_renderer()` and the test platform is a `NoopTextSystem`,
  so `tests/screens.rs` skips on `target_os = "windows"` via
  `platform_skip_reason()`, the Windows CI job excludes the binary with
  `-E 'not binary(screens)'`, and `mise run screens` prints a skip reason and
  exits 0. Never compare or approve screenshot baselines on Windows; the Linux
  container owns them.
- **Named pipes are not files (standard/full).** The Windows single-instance
  endpoint is `\\.\pipe\<app-id>-<16hex>`: never call `Path::exists()` on it
  (it opens the pipe), there is no stale file to delete, and the name is
  released when the listener handle drops. A non-blocking read of an empty pipe
  returns `Ok(0)` (not `WouldBlock`), and the default duplex buffer is 512
  bytes, so a bidirectional non-blocking exchange does not make progress: the
  server reads non-blocking until a 2 s deadline and switches to a blocking
  write for its small response; the client connects with
  `connect_by_path_with_wait_mode(..., ConnectWaitMode::Timeout(2s))` (the
  generic `local_socket` connect ignores the wait mode and blocks), writes its
  request blocking, then polls the response non-blocking. Pipe names live in a
  machine-wide, case-insensitive namespace, so the default name is derived per
  user from a hash of the data directory and the listener carries a restrictive
  SDDL DACL (`D:P(A;;GA;;;CO)(A;;GA;;;SY)(A;;GA;;;\x42\x41)`: current user,
  LocalSystem and built-in administrators) and rejects remote clients. A
  cross-user refused connection degrades to a warning plus a
  standalone primary window; cross-user access itself is not exercised in CI.
- **A slow primary can hold the Windows client's blocking write.** The client
  writes its request with a blocking `write_all` + flush and only then polls
  the response non-blocking (`interprocess` has no write timeout). If the
  primary does not drain a request larger than the pipe buffer (~512 B), the
  write can block past the 2 s deadline instead of degrading to the
  warning-and-standalone-primary path. Normal hand-offs (small argument lists)
  fit the buffer and are unaffected.
- **mise on Windows.** Inline tasks (`app`, `check`, `quick`) run through
  `cmd /c`; nextest filters must use double quotes
  (`-E "not binary(screens)"`) because cmd does not treat single quotes as
  quoting. Bash tasks (`screens`, `shot`, `perf`, and the hooks) need
  task-level `shell = "bash -c"` and Git for Windows (Git Bash); mise skips the
  WSL `bash.exe` unless `MISE_BASH_PATH` points elsewhere. `mise install`
  installs Rust without `rustfmt`/`clippy`: run
  `rustup component add rustfmt clippy` once. In GitHub Actions, append
  `cygpath -w "$HOME/.cargo/bin"` to `GITHUB_PATH` (Git Bash's `$HOME` is a
  POSIX path Windows tools cannot resolve) and clear `RUSTC_WRAPPER` when
  installing cargo-generate (`env -u RUSTC_WRAPPER`).
- **Platform tests are split by `cfg` (standard/full).** Protocol unit tests
  stay shared; Unix-specific tests (`SUN_LEN` short `/tmp` paths, stale socket
  file removal, `Path::exists()` assertions) are `#[cfg(unix)]` and Windows tests
  (unique pipe names, pipe-name release on drop, invalid pipe paths) are
  `#[cfg(windows)]` beside them in the same test binary. App test helpers pick
  the endpoint per platform and provide an invalid endpoint for the
  degradation case.

## Following OS appearance changes at runtime

GPUI 0.3 exposes `Context::observe_window_appearance(window, callback)`, which
runs the callback when the window's `WindowAppearance` changes; `window.appearance()`
returns `Light`/`VibrantLight`/`Dark`/`VibrantDark` (treat the `Vibrant*`
variants as dark). The app registers this observer in `AppView::new_with_hooks`
and re-applies the palette only while the saved preference is `System`.
GPUI's test platform can simulate an appearance change only through
`TestWindow::simulate_appearance_change`, which (like `TestAppContext::test_window`)
is `pub(crate)` inside gpui, so integration tests cannot trigger the observer
from the outside. `AppView::apply_system_appearance(system_dark, cx)` is the
public seam the observer calls; tests call it directly to cover the System
path, while `ThemePreference::next` and `is_dark` cover the pure state machine.
