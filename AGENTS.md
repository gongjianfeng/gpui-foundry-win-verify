# gpui-foundry-win-verify — agent guide

This is the primary guide for everyone working here, humans and coding agents.
[CLAUDE.md](CLAUDE.md) is a short pointer to this file.

## House rules

- Rust stable **1.100.1**, edition 2024. `gpui-kit` is pinned exactly to
  `=1.1.0` in `Cargo.toml`, and `Cargo.lock` is committed. Do not add git fork
  patches; follow [docs/upgrading.md](docs/upgrading.md).
- Workspace lints: `unsafe_code = "forbid"`, clippy `all` + `pedantic` warn,
  `unwrap_used = "warn"`. CI runs clippy with `-D warnings`. Tests are exempt
  from `unwrap_used` with `#![allow(clippy::unwrap_used)]` (or on the test
  module); production code returns errors instead.
- `crates/core` never depends on GPUI or on `crates/app` (ADR 0002). Business
  rules and file I/O belong there.
- App modules (`actions`, `app`, `assets`, `error_page`, `notes`, `settings`,
  `theme`) do not reference their siblings. Only `crates/app/src/app.rs` wires
  them together.
- One integration test binary per crate: `autotests = false` plus a single
  `[[test]] name = "it"`. Put extra test files as modules under `tests/`. The
  app adds a second binary, `tests/screens.rs`, for offscreen screenshots: it
  starts a real headless renderer on Linux, prints a skip reason on macOS and
  Windows, and only smoke-renders in `minimal` (non-blank assertion).
  `mise run check`/`quick` exclude the `screens` binary on every platform, and
  the Windows CI job excludes it too. standard/full render
  `notes`, `palette` and `settings` and, when `CI` is set, compare them against
  the approved PNGs in `crates/app/tests/screens/linux/`; a changed screen
  fails with `target/screens/<name>.diff.png`, and
  `GPUI_STACK_SHOTS=update` (`mise run screens -- update`) approves new
  baselines for hand review. With `CI` set, a missing renderer fails the test
  instead of skipping.
- All file writes go through `app_core::fsio` (temporary file + sync + rename)
  and its injectable faults. Domain mutations are `app_core::edit::Edit`
  values whose `apply` returns the inverse edit; `NotesModel` returns that
  inverse from every mutation, standard/full keep them in a `History` for
  undo/redo, and failed saves roll back with the same inverse.
- Actions live in the registry in `crates/app/src/actions.rs`
  (id / label / sentence / keys / icon). Key bindings, menus, tooltips, the
  command palette and the keybindings settings page are derived from it — add
  an action there first.
- Environment hooks live in `crates/app/src/env.rs` (`APP_THEME`,
  `APP_DRY_RUN`) and `app_core::paths` (`APP_DATA_DIR`,
  `APP_INSTANCE_SOCKET`). `APP_DRY_RUN=1` must keep every write in
  memory and log `[dry-run] <Action>` to stderr; never print to stdout, where
  `gpui_kit::driver` sends its JSON replies.
- The app crate's `driver` cargo feature (`driver = ["gpui-kit/driver"]`) is
  opt-in and off by default; `tools/shot.sh` and `tools/perf.sh` enable it for
  local previews only. Do not enable it in release builds.

- Standard/full add app modules: `palette.rs` (the command palette over
  the registry), `keybindings.rs` (shortcut overrides stored under
  `keybindings` in `prefs.json`, preserving unknown keys), `history.rs`
  (undo/redo stacks of core inverse edits), `i18n.rs` (English / Simplified
  Chinese text and action translations, stored under `language` in
  `settings.json`), `about.rs` (About metadata plus opt-in update checks
  stored under `update_checks`, off by default; tests inject an
  `UpdateFetcher`), `deep_link.rs` (`app://` URL parsing) and `instance.rs`
  (single-instance start-up glue plus the inbox that carries forwarded
  launches to the window). Core gains `single_instance.rs` (single-instance
  hand-off: Unix socket on macOS/Linux, named pipe on Windows). Overrides are
  applied to the keymap through
  `actions::apply_overrides`. `mise run check` also runs `cargo machete`,
  `cargo deny check`, `gitleaks` and `lefthook validate`; install the Git
  hooks once with `mise exec -- lefthook install`. Local and CI cargo runs use
  `sccache` through `mise.toml`'s `[env]` (`RUSTC_WRAPPER = "sccache"`); the
  dist-generated release workflow does not go through mise and builds without
  the wrapper.
- Standard/full single instance: the first launch binds the endpoint from
  `AppPaths::instance_socket` and becomes the primary; a second launch
  forwards its arguments and exits with code 0 before opening a window. The
  primary applies `app://` URLs (`app://note/<id>`,
  `app://new?title=..&body=..`) from its own arguments and from forwarded
  launches to the running window; unknown `app://` URLs and missing note ids
  set a status message. Registering `app://` with the OS is out of scope.
  Both backends share the JSON-line protocol, the 64 KiB request cap, the 2 s
  timeout, stale-instance reclaim and concurrent election, and the listener
  survives malformed requests. On macOS/Linux the endpoint is a Unix socket at
  `$XDG_RUNTIME_DIR/<id>.sock` when set, otherwise
  `<data_dir>/instance.sock` (`APP_INSTANCE_SOCKET` overrides it); the socket
  file is removed on drop. On Windows it is a named pipe
  `\\.\pipe\<app-id>-<16hex>` derived from a hash of the data directory;
  `APP_INSTANCE_SOCKET` must be a full `\\.\pipe\<name>` path and
  `XDG_RUNTIME_DIR` is ignored. The pipe has no socket file, is per user (not
  per session), and a cross-user refused connection prints a warning and
  starts a standalone primary window instead of failing (cross-user DACL is a
  known limitation not exercised in CI). `InstanceError::UnsupportedPlatform`
  is only for platforms that are neither Unix nor Windows.
- `settings.json` keeps unknown keys: `Settings` edits a JSON object and
  writes it back whole, so keys written by newer versions survive. The
  language and update-check preferences are stored the same way.
- Update checks never touch the network by default: `NoNetworkFetcher` is the
  bundled `UpdateFetcher`, and `UpdateState` does not call any fetcher while
  the preference is off.

- Before changing GPUI-facing code, read [docs/lessons.md](docs/lessons.md).

## Common commands

```sh
mise install       # install rust 1.100.1, cargo-nextest, typos, taplo
mise run app       # run the desktop window
mise run quick     # fmt --check + clippy -D warnings + nextest
mise run check     # full gate: same steps as CI (fmt, taplo, typos, clippy, nextest, build)
mise run screens   # render notes light/dark PNG files in a Linux container (Docker, native arch)
mise run shot      # deterministic driver previews in target/shots/ (local only; skips in CI)
mise run perf      # startup / key / click latency baseline in target/perf/baseline.txt
APP_DRY_RUN=1 mise run app   # drive mutating actions without writing any file
APP_THEME=dark mise run app  # preview the dark palette without changing settings.json

mise exec -- lefthook install   # optional: pre-commit, commit-msg and pre-push hooks


tools/bundle/macos-release.sh --version <v>  # build dist/macos/<app>.app + zip

```

`mise run check` is the contract: if it is green locally, CI is green.
`mise run shot` and `mise run perf` skip with exit 0 when `CI` is set or no
desktop session exists (`DRIVER_HEADLESS=1` forces that path); on Windows they
also skip with exit 0 (`unsupported platform ... for gpui_kit::driver
previews`), and `mise run screens` prints a skip reason and exits 0 there.
On Windows inline tasks run through `cmd /c`; the bash tasks and hooks need
Git for Windows (Git Bash). Driver previews render on the host (Metal on
macOS) and never replace `mise run screens` approval; see
[docs/features.md](docs/features.md) for the hook table.

## Directory conventions

| Path | Purpose |
| --- | --- |
| `crates/core/src/domain.rs` | `Note`, `NoteId`, `NotesDocument` (pure data). |
| `crates/core/src/edit.rs` | Reversible `Edit` operations and their inverses. |
| `crates/core/src/fsio.rs` | Atomic writes with injectable disk-full / I/O / slow faults. |
| `crates/core/src/paths.rs` | Per-user data directory and file names. |
| `crates/core/src/notes.rs` | `NotesStore`: load/save JSON and apply edits with rollback. |

| `crates/core/src/single_instance.rs` | Single-instance hand-off protocol shared by the Unix-socket and Windows named-pipe backends: primary binds, later launches forward arguments. |

| `crates/app/src/actions.rs` | Global action registry, bindings and menus. |
| `crates/app/src/app.rs` | Root view, window setup, action handlers, module glue. |
| `crates/app/src/env.rs` | `APP_THEME` and `APP_DRY_RUN` environment hooks. |
| `crates/app/src/theme.rs` | `assets/theme.json` palettes and WCAG AA contrast tests. |
| `crates/app/src/settings.rs` | Persisted settings that preserve unknown keys. |
| `crates/app/src/notes.rs` | `NotesModel`: selection + mutations persisted via core. |
| `crates/app/src/error_page.rs` | Fallback view when `notes.json` cannot load. |

| `crates/app/src/palette.rs` | Command palette overlay over the action registry. |
| `crates/app/src/keybindings.rs` | Shortcut overrides in `prefs.json` and the keybindings settings page. |
| `crates/app/src/history.rs` | Undo/redo stacks over core `Edit` inverses. |
| `crates/app/src/i18n.rs` | Interface languages (English / Simplified Chinese) and action translations. |
| `crates/app/src/about.rs` | About page metadata and opt-in, offline-by-default update checks. |
| `crates/app/src/deep_link.rs` | `app://` URL parsing (`app://note/<id>`, `app://new?title=..&body=..`). |
| `crates/app/src/instance.rs` | Single-instance start-up claim and the cross-thread inbox for forwarded launches. |
| `crates/app/tests/standard.rs` | Interaction tests for the palette, keybindings, undo/redo, i18n, About/update checks, `app://` links and single-instance hand-off, unknown-key preservation and WCAG AA theme. |
| `crates/app/tests/screens/approved.rs` | Approved-baseline comparison: thresholds, red diff images, CI/update gates and their unit tests. |
| `crates/app/tests/screens/linux/` | Approved light/dark baseline PNGs for notes, palette and settings (plain files, no Git LFS; review every change by hand). |
| `.github/workflows/screens-update.yml` | Manual workflow that runs `./tools/screens.sh update` and uploads the `approved-screens` artifact for developers without Docker. |


| `crates/app/build.rs` | Injects `BUILD_COMMIT` (CI SHA, git short SHA or `dev`) at compile time; About shows `version (commit)`. |
| `crates/app/tests/it.rs` (full preset: `mod full`) | The single app integration binary; full adds checks for the injected commit, version display and presence of the release configuration. |
| `dist-workspace.toml` | cargo-dist config; source of truth for the generated `.github/workflows/release.yml`. |
| `release-please-config.json` / `.release-please-manifest.json` / `version.txt` | release-please manifest config and version tracking. |
| `.github/workflows/release-please.yml` | Release PRs, draft release + tag, `gh workflow run` dispatch of the release workflows. |
| `.github/workflows/release.yml` | cargo-dist generated workflow: Linux archives, Windows x64 zip, sha256, SBOM, auditable, attestations. |
| `.github/workflows/macos-app.yml` | macOS `.app` zip on `macos-15`; separate because cargo-dist cannot bundle `.app`. |
| `tools/bundle/macos-release.sh` | Builds the `.app` bundle (`Info.plist`, binary) and its zip + sha256. |

| `crates/app/assets/` | `theme.json`, `icon.svg` served by `AppAssets`. |
| `crates/*/tests/it.rs` | The single integration test binary per crate. |
| `crates/app/tests/screens.rs` | Offscreen screenshots (Linux container; skips on macOS): `minimal` smoke-renders the notes window, standard/full compare approved baselines; writes `target/screens/`. |

| `deny.toml` | cargo-deny policy: permissive license allow list, yanked deny, registry/git deny. |
| `.gitleaks.toml` | gitleaks config (default rules; skips `target/` and `.git/`). |
| `lefthook.yml` | pre-commit (fmt + gitleaks), commit-msg (conventional commits), pre-push (nextest `prepush`). |
| `tools/check-commit-msg.sh` | Conventional Commits subject check used by the commit-msg hook. |

| `docs/adr/` | Architecture decisions (0001 build on gpui-kit, 0002 headless core + test layout, 0003 agent feedback loop, 0004 Windows support). |
| `docs/features.md` | Preset comparison, module inventory, features, commands and environment hooks. |
| `docs/lessons.md` | GPUI pitfalls and workarounds. |
| `.github/renovate.json` | Weekly Monday gpui-kit upgrade PR with release notes excerpt and checklist. |
| `tools/rename.sh` | One-time project rename. |
| `tools/shot.sh` | `mise run shot`: deterministic driver previews into `target/shots/` (local only; skips in CI/no desktop). |
| `tools/perf.sh` | `mise run perf`: startup/key/click/screenshot latency baseline into `target/perf/baseline.txt`. |
| `tools/driver-common.sh` | Shared build/skip/seeding helpers sourced by `shot.sh` and `perf.sh`. |
| `tools/screens.sh` | Host entry for `mise run screens` and CI's `screens-linux` job. |
| `tools/screens/Dockerfile` | Ubuntu 24.04 + lavapipe + pinned fonts; no Xvfb, native arch only. |

## Agent loop

1. Read the relevant ADR and `docs/lessons.md` before touching GPUI code.
2. Make the smallest change; keep modules independent; test at the public seam
   (`as it.rs` / `#[gpui_kit::test]` for UI, `tests/it.rs` for core).
3. Iterate with `mise run quick`; run `mise run check` before handing off. To
   look at the real window without approving a baseline, run `mise run shot`
   (`target/shots/*.png`; `mise run shot -- palette` on standard/full); to
   measure startup and action latency run `mise run perf`
   (`target/perf/baseline.txt`). Drive mutating actions with `APP_DRY_RUN=1` so
   nothing is written, and preview the dark palette with `APP_THEME=dark`. If
   you changed the UI and have Docker, run `mise run screens` too (macOS and
   Windows nextest skip the `screens` target; `mise run shot`/`perf` also skip
   on Windows). On a standard/full failure, look at the
   red `target/screens/<name>.diff.png`, approve with `mise run screens --
   update`, open every changed PNG under `crates/app/tests/screens/linux/`, and
   commit; without Docker use the manual **Screens update** workflow and its
   `approved-screens` artifact. A driver preview never replaces approval.
4. Record surprises in `docs/lessons.md` and decisions in `docs/adr/`.
5. For GPUI/gpui-kit API facts, install the official skill rather than
   guessing or vendoring docs: `npx skills add longbridge/gpui-kit`.
6. gpui-kit upgrades arrive as weekly Renovate PRs (`.github/renovate.json`);
   follow the Monday routine in `docs/upgrading.md` (release notes → `mise run
   check` → `mise run screens` → record breaks → merge).

## Optional `crates/cli`

No preset generates `crates/cli`. If you need a command-line entry point that
shares `core`, create `crates/cli` with `cargo new`, depend on
`gpui-foundry-win-verify-core`, add it to `[workspace] members`, and keep its tests in
its own `tests/it.rs`.

## Template maintenance (template repository only)

These notes apply when working on the gpui-foundry template itself; they are
harmless in a generated project.

- Template-repository-only tooling (the template self-check, its expected
  manifests and the template CI) is ignored by cargo-generate and never
  reaches generated projects.
- `cargo-generate.toml` selects `preset` (`minimal` default, `standard`,
  `full`). File pruning uses exact relative paths in `[conditional]` `ignore`
  arrays — no globs, and a typo fails silently, so the template self-check
  asserts the generated file tree for each preset. The expected trees live in
  `tools/templates-expected/<preset>.txt`; update them together with
  `cargo-generate.toml` when files move between presets (currently 60, 82 and
  91 files for minimal, standard and full).
- `.gitattributes` ships in every preset (`* text=auto eol=lf`, `*.sh text
  eol=lf`, `*.png binary`) and contains no Liquid. It keeps the repository,
  generated projects and Windows checkouts at LF so `cargo fmt --check` and
  `taplo fmt --check` pass on Windows; without it Windows CI fails on CRLF.
  The expected trees include it.
- Single-file preset differences use Liquid content conditionals (an `if`
  block checking `preset`) in `Cargo.toml`, `crates/core/Cargo.toml`,
  `Cargo.lock` and `mise.toml`. Never branch file names on Liquid. The
  standard/full-only Windows packages (`interprocess`, `widestring`) live in
  `crates/core/Cargo.toml`, and their `Cargo.lock` entries are wrapped in the
  same preset conditional so minimal's `--locked` builds stay valid. In
  `mise.toml` the tag lines are prefixed with `#` so the
  template repository's own `mise.toml` is valid TOML (`mise run
  templates-check` must work); the rendered project simply keeps empty `#`
  comment lines. In `.github/workflows/ci.yml`, GitHub Actions expressions are
  wrapped in Liquid `raw`/`endraw` tags: cargo-generate skips a file's Liquid
  rendering entirely when an unescaped GitHub expression makes the Liquid
  parse fail, which would leave condition tags in generated projects.
- Standard/full files are pruned in `minimal` through
  `[conditional.'preset == "minimal"'] ignore`: `.gitleaks.toml`,
  `deny.toml`, `lefthook.yml`, `tools/check-commit-msg.sh`,
  `crates/app/src/about.rs`, `crates/app/src/history.rs`,
  `crates/app/src/i18n.rs`, `crates/app/src/keybindings.rs`,
  `crates/app/src/palette.rs` and `crates/app/tests/standard.rs`,
  plus `crates/app/src/deep_link.rs`, `crates/app/src/instance.rs`,
  `crates/core/src/single_instance.rs`,
  `crates/core/tests/single_instance.rs`, `.github/workflows/screens-update.yml`,
  `crates/app/tests/screens/approved.rs` and the six approved PNGs under
  `crates/app/tests/screens/linux/` (ignore entries are exact paths, one per
  PNG).
  Content conditionals in shared files cover the extra `mise.toml` tools/check
  steps, the standard registry actions, the standard module wiring in
  `app.rs`/`lib.rs`/`paths.rs`/`tests/it.rs` and the standard CI lint step in
  `.github/workflows/ci.yml`.

- Full-only files are pruned in minimal and standard through
  `[conditional.'preset != "full"'] ignore`: `crates/app/build.rs`,
  `dist-workspace.toml`, `release-please-config.json`,
  `.release-please-manifest.json`, `version.txt`,
  `.github/workflows/release.yml` (generated by cargo-dist; never hand-edit),
  `.github/workflows/release-please.yml`,
  `.github/workflows/macos-app.yml` and `tools/bundle/macos-release.sh`.
  The three release workflows are also in `[template] exclude` because they
  contain GitHub Actions expressions (`${{ ... }}`) that
  must be copied verbatim.
  `release.yml` comes from `dist generate` (cargo-dist 0.34,
  `dispatch-releases = true` + `create-release = false`: release-please creates
  the draft release, dist uploads into it and undrafts it; `pr-run-mode =
  "skip"` drops the `pull_request` trigger so PRs never run `dist plan`). The
  macOS `.app` zip stays a separate workflow because cargo-dist cannot bundle
  `.app`; release-please dispatches both workflows with `gh workflow run`.
  `release-please.yml` carries a `preflight` guard that skips the real job in
  the template repository (it is copied verbatim, so no Liquid is involved).
  Full `mise run check` runs `dist generate --check`; templates-check verifies
  the `dist`/`cargo-about` tools, that minimal/standard `mise.toml` exclude
  them, and that `dist-workspace.toml`'s `rust-toolchain-version` equals
  `mise.toml`'s `rust` pin (that value is derived, not a second source).
  `dist-workspace.toml` targets Linux x86_64/aarch64 and
  `x86_64-pc-windows-msvc` (`windows-2025` runner, zip); the generated
  `release.yml` does not change when a target is added because the matrix is
  computed from `dist plan` at run time, and templates-check asserts the
  Windows target is present.

- Shell scripts that need per-preset Liquid use hash-prefixed Liquid
  conditional comments (the same trick as `mise.toml`), so `bash -n` passes on
  the template root; the template lint job runs `bash -n` on every shell script
  under `tools/` (including `tools/bundle/macos-release.sh`), and generated
  projects' self-check recurses with `find tools -name '*.sh'`. `.github/renovate.json`
  is copied verbatim via `[template] exclude` because its triple-brace PR body
  placeholders are not Liquid tags. `Cargo.lock` lists the `gpui-kit/driver`
  dependencies so `--locked` builds work both with and without `--features
  driver`; if a gpui-kit release changes them, regenerate the lock in a
  generated project and copy the `gpui-kit` block back.
- `LICENSE-MIT` and `LICENSE-APACHE` (MIT OR Apache-2.0, generic "the project
  contributors" copyright) ship in every preset and are excluded from `typos`
  in `_typos.toml`.
- `tools/shot.sh`, `tools/perf.sh` and `tools/driver-common.sh` ship in every
  preset (they need the app's `driver` cargo feature and a desktop session,
  and skip in CI). Update `tools/templates-expected/<preset>.txt` for the
  preset that changes when adding or moving any file.
- Template self-check: `cargo install cargo-generate --locked --version 0.26.1`
  once, then `mise run templates-check` (all three presets, full gate:
  file tree + fmt, taplo, typos, standard gates, clippy, nextest, build) or
  `mise run templates-check -- minimal` / `mise run templates-check -- minimal
  --static` for a single preset. Standard/full add `cargo machete`,
  `cargo deny check`, `gitleaks` and `lefthook validate` (and sccache for the
  compile steps), mirroring the generated project's `mise run check`. It also
  checks `-d preset=bogus` fails and that the silent default is minimal, plus
  (full) a `tools/rename.sh` regression pass on a copy of the generated
  project. Running all three presets in one invocation (`-- --static` or the
  full gate) also asserts the generated-tree chain minimal ⊂ standard ⊂ full;
  the template lint job uses `mise run templates-check -- --static` so the
  chain assertion runs in CI. A full three-preset run reports
  `summary: ok=80 FAIL=0`. The self-check probes `python3` and falls back to
  `python` for the renovate JSON check (Windows often has only `python.exe`).
- Template CI is `.github/workflows/templates.yml` (lint, test-linux,
  test-macos, test-windows, templates-matrix, screens-linux; push to main,
  pull requests and manual dispatch). The Windows job runs on `windows-2025`
  with a job-level `bash` shell and runs the full three-preset `mise run
  templates-check`: it installs `rustfmt`/`clippy` with `rustup component
  add` (mise's Windows Rust lacks them), installs cargo-generate with
  `RUSTC_WRAPPER` cleared (`env -u RUSTC_WRAPPER`) and appends
  `cygpath -w "$HOME/.cargo/bin"` to `GITHUB_PATH`, and needs no apt
  packages, chocolatey or `GPUI_FXC_PATH`. All jobs share the rust-cache
  `prefix-key` `v0-rust-templates-check-2`; bump it when the pinned Rust,
  gpui-kit or `Cargo.lock` changes. `.github/workflows/ci.yml` is a template
  file: in the template repository its `preflight` job detects
  `cargo-generate.toml` and skips the build jobs, so it never tries to build
  the unrendered template root. Generated projects also get a `test-windows`
  CI job (clippy, build, nextest excluding `screens`) on `windows-2025`.
- `gpui-foundry-win-verify` placeholders are rendered by cargo-generate; keep the
  project name in package names, `APP_ID`, `mise.toml` tasks and the README
  title in sync with `tools/rename.sh`.
- Template-only tooling (generation checks, `templates-check`, its expected
  manifests and the template CI in `.github/workflows/templates.yml`) lives in
  the template repository and never reaches generated projects. The release
  workflows (`release-please.yml`, the cargo-dist generated `release.yml`,
  `macos-app.yml`) are full-preset files owned by generated projects:
  `release.yml` comes from `dist generate` and is never hand-edited, and
  `release-please.yml` in the template repository skips its real job via the
  `preflight` guard. The screenshot container (`tools/screens.sh`,
  `tools/screens/Dockerfile`) ships in every preset because generated projects
  use it for `mise run screens` and `screens-linux`.
