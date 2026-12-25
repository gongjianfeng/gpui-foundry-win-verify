# Features

What this project contains, how the three presets differ, and which command to
run for what. New to the project? Start with [SETUP.md](../SETUP.md) and
[AGENTS.md](../AGENTS.md).

## Preset

This project was generated with the **full** preset.
The template (`cargo generate --git <template-repo> -n my-app -d preset=...`)
writes only the files of the chosen tier; modules are never switched on at
runtime.

| Preset | Includes | Toolchain | Good for |
| --- | --- | --- | --- |
| `minimal` (default) | One window, light/dark theme, global action registry, settings persistence, error page, notes-like sample (local JSON: list, create/edit/delete, persisted via core `Edit` + `fsio`), tests, CI, screenshot smoke | mise, rustfmt, clippy, cargo-nextest, typos, taplo | Small tools, learning, quick prototypes |
| `standard` | minimal + command palette, keybindings settings page, undo/redo UI, i18n (English / Simplified Chinese), approved screenshot regression, About page with opt-in update checks, single instance + `app://` URL scheme | + cargo-deny, cargo-machete, gitleaks, sccache, lefthook | Desktop apps you plan to ship |
| `full` | standard + the release toolchain (`cargo-dist`, `cargo-about`, release workflows shipping Linux archives, a Windows x64 zip and a macOS `.app` zip); the P3 ecosystem modules (QA tools, fuzz, auto-update, tray, webview, wasm) are reserved for later iterations | + release tools | Product-level projects |

`crates/cli` is optional and never generated in any preset; see
[AGENTS.md](../AGENTS.md) for how to add one that shares `core`.
All three presets are supported on macOS, Linux and Windows x64; see
[Platforms](#platforms).

## Platforms

| Platform | CI jobs (generated / template) | Single-instance hand-off | Screenshot baselines | full release artifact |
| --- | --- | --- | --- | --- |
| macOS 15+ (Xcode CLT) | `test-macos` / `test-macos` | Unix domain socket | Linux container only (`screens` target skips on macOS) | `.app` zip (`macos-app.yml`, `macos-15`) |
| Linux x86_64 / aarch64 (Ubuntu 24.04) | `test-linux` / `test-linux`, `templates-matrix` | Unix domain socket | Linux container (`screens-linux`, `mise run screens`) | `.tar.xz` + `.sha256` (`ubuntu-24.04`, `ubuntu-24.04-arm`) |
| Windows 10/11 x64 (`x86_64-pc-windows-msvc`) | `test-windows` / `test-windows` | Named pipe (`\\.\pipe\<app_id>-<16hex>`) | Linux container only (`screens` skipped; binary excluded from nextest) | `.zip` + `.zip.sha256` (`windows-2025`) |

Windows ARM64, WSL as a CI target, native Windows screenshot rendering,
installers and code signing are out of scope; `app://` registration with the
operating system is out of scope on every platform.

## Modules in this project

### `crates/core` (no GPUI)
- `domain` — `Note`, `NoteId`, `NotesDocument`.
- `edit` — reversible `Edit` operations; `apply` returns the inverse edit.
- `fsio` — atomic writes (temporary file + sync + rename) with injectable
  full-disk, I/O and slow-disk faults.
- `paths` — per-user data directory (`APP_DATA_DIR` override) and file names.
- `notes` — `NotesStore`: load/save `notes.json` and apply edits with rollback;
  a dry-run store applies edits in memory without writing.

- `single_instance` — single-instance hand-off (Unix domain socket on
  macOS/Linux, named pipe on Windows).


### `crates/app`
- `actions` — global action registry (`id / label / sentence / keys / icon`);
  key bindings, menus, tooltips, the palette and the keybindings page all
  derive from it.
- `app` — root view, window setup, action handlers and module wiring.
- `assets` — embedded `theme.json` and `icon.svg` over the bundled gpui-kit
  icons.
- `env` — `APP_THEME` and `APP_DRY_RUN` hooks.
- `error_page` — fallback view shown when `notes.json` cannot load, with Retry.
- `notes` — `NotesModel`: selection and mutations persisted through core.
- `settings` — `settings.json` (theme preference) preserving unknown keys.
- `theme` — light/dark palettes with WCAG AA contrast tests.

- `about` — About metadata and opt-in update checks (off by default, offline).
- `deep_link` — `app://note/<id>` and `app://new?title=..&body=..` parsing.
- `history` — undo/redo stacks over core inverse edits.
- `i18n` — English / Simplified Chinese text and action translations.
- `instance` — single-instance start-up glue and the inbox for forwarded
  launches.
- `keybindings` — shortcut overrides in `prefs.json` and the keybindings page.
- `palette` — command palette over the action registry.


## Features

- One runnable notes window with create, edit, delete and persistence on every
  change (atomic writes, rollback when a save fails).
- Light and dark palettes loaded from `assets/theme.json`, meeting WCAG AA
  contrast. The theme preference cycles System → Light → Dark; `System` follows
  the OS appearance at start-up and when the OS appearance changes at runtime.
- Global action registry driving bindings, menus, tooltips and buttons.
- Error page with Retry when `notes.json` is corrupt.
- Settings persistence that keeps unknown keys from newer versions.

- Command palette over the action registry with keyboard hints.
- Keybindings settings page: rebind or reset shortcuts; overrides persist to
  `prefs.json` and unknown keys survive.
- Undo/redo for every note edit (including deletes and `app://` creations).
- English / Simplified Chinese interface, with localized menus and actions.
- About page; update checks are off by default and never touch the network.
- Single-instance hand-off (Unix domain socket on macOS/Linux, named pipe on
  Windows) and the `app://` URL scheme (registering the scheme with the OS is
  out of scope).
- Approved screenshot regression for `notes`, `palette` and `settings` in
  light and dark, compared only on the Linux container renderer.

- Agent feedback loop: deterministic driver previews (`mise run shot`), a
  startup/action latency baseline (`mise run perf`), and dry-run environment
  hooks (`APP_DRY_RUN=1`).

## Commands

| Command | What it does |
| --- | --- |
| `mise run app` | Run the desktop window. |
| `mise run quick` | Fast gate: `cargo fmt --check`, clippy `-D warnings`, nextest. |
| `mise run check` | Full gate, identical to CI: fmt, taplo, typos, clippy, nextest, build, plus cargo machete, cargo deny check, gitleaks and lefthook validate, plus `dist generate --check`. |
| `mise run screens` | Offscreen screenshots in a Linux container (Docker, native arch); standard/full compare approved baselines, `mise run screens -- update` approves. |
| `mise run shot` | Deterministic PNG previews through `gpui_kit::driver` into `target/shots/` (local preview only; not a pixel baseline; skips in CI or without a desktop session). |
| `mise run perf` | Startup / key / click / screenshot latency baseline into `target/perf/baseline.txt` (local only; skips in CI or without a desktop session). |

| `mise exec -- lefthook install` | Install the pre-commit, commit-msg and pre-push Git hooks. |

| `APP_DATA_DIR=/tmp/demo mise run app` | Run against a disposable data directory. |
| `APP_THEME=dark APP_DRY_RUN=1 mise run app` | Override the start-up theme and skip all file writes. |

`mise run shot` accepts screen names: `main` on every preset, plus `palette` and `settings` on standard/full
(`mise run shot -- palette`). The default captures all of them.

On Windows, `mise run app` / `quick` / `check` work normally; `mise run screens`
prints a skip reason and exits 0 (screenshots render only in the Linux
container), and `mise run shot` / `perf` print an unsupported-platform skip
reason and exit 0.

## Environment hooks

| Variable | Effect |
| --- | --- |
| `APP_DATA_DIR` | Overrides the data directory (notes, settings, prefs). |
| `APP_THEME` | `light`, `dark` or `system`: overrides the theme for the first frame without rewriting `settings.json`; unknown values are ignored. |
| `APP_DRY_RUN` | Truthy (`1`, `true`, `yes`, `on`): never writes files; mutating actions still update the window in memory and log `[dry-run] <Action>` to stderr. |

| `APP_INSTANCE_SOCKET` | Overrides the single-instance endpoint: Unix socket path on macOS/Linux, full `\\.\pipe\<name>` pipe path on Windows. |

| `GPUI_KIT_DRIVER` | Driver protocol (`stdin` or `socket:<path>`); set by `tools/shot.sh` and `tools/perf.sh`. |
| `CI` | Any value makes `mise run shot` / `mise run perf` skip; the screenshot container uses it to enable comparison. |

`[dry-run]` lines go to stderr so `gpui_kit::driver` JSON replies on stdout stay
parseable. Actions recorded in dry-run mode: `NewNote`, `EditNote`, `DeleteNote`,
`ToggleTheme`, `ToggleLanguage`, `ToggleUpdateChecks`,
`SetKeybinding` and `ResetKeybinding`.

## Upgrades

`gpui-kit` is pinned exactly (`=1.1.0`) and `Cargo.lock` is committed. Renovate
(`.github/renovate.json`) opens one PR every Monday (UTC) after a new gpui-kit
release, with the release notes excerpt and an upgrade checklist. PRs are never
merged automatically: run `mise run check` and `mise run screens`, review every
changed PNG, record breaks in `docs/lessons.md`, and merge. Details:
[docs/upgrading.md](upgrading.md).
