# gpui-foundry-win-verify

A small desktop notes app built with [gpui-kit](https://gpui-kit.com) 1.1.0 and
stable Rust 1.100.1. It is generated from the gpui-foundry template
(`cargo generate --git <template-repo> -n my-app -d preset=minimal|standard|full`).

The supported way to use the template is `cargo generate --git <template-repo>`.
GitHub's **Use this template** button copies the raw files, including leftover
Liquid conditional tags and project-name placeholders, so that copy is not
buildable as-is; render it with `cargo generate --path <clone>` or replace the
placeholders and conditional blocks by hand.

Minimal is a runnable skeleton, not a demo gallery: one window, light/dark
theme, a global action registry, persisted settings, an error page, and a
notes-like business layer (local JSON list with create/edit/delete) built on
the headless `core` crate's reversible edits and atomic file I/O.

The template has three presets, chosen at generation time with
`-d preset=<name>`: **minimal** (default, the skeleton above), **standard**
(adds the command palette, keybindings settings page, undo/redo, i18n,
approved screenshot regression, About/update checks and single instance +
`app://` URLs) and **full** (standard plus the release toolchain and room for
later ecosystem modules). See [docs/features.md](docs/features.md) for the
full comparison.


This project was generated with the **standard or full** preset. On top of minimal it
adds a command palette driven by the same action registry, a keybindings
settings page whose overrides persist to `prefs.json`, undo/redo over the
core reversible edits, an English/Simplified Chinese interface whose choice
persists in `settings.json`, an About page with opt-in update checks
(off by default, no network transport bundled), single-instance hand-off
(Unix domain socket on macOS/Linux, named pipe on Windows) and an `app://` URL
scheme (`app://note/<id>`, `app://new?title=..&body=..`). It also ships the
standard quality toolchain: `cargo machete`, `cargo deny check` (`deny.toml`),
`gitleaks` (`.gitleaks.toml`), `lefthook` Git hooks and local `sccache`
(`mise.toml` `[env]` sets `RUSTC_WRAPPER = "sccache"` for `mise run` and
`mise exec`, while the dist-generated release workflow builds without it).
`mise run check` runs all of them.


This project was generated with the **full** preset. On top of standard it
adds the release toolchain (`cargo-dist` 0.34, invoked as `dist`, and
`cargo-about`), build-commit injection (`crates/app/build.rs`; the About page
version row shows `version (commit)`), and the release pipeline:
release-please, cargo-dist and a macOS `.app` zip. See [Releasing](#releasing).


> **Supported platforms:** macOS 15+ (Xcode Command Line Tools), Linux
> (Ubuntu 24.04) and Windows 10/11 x64 (`x86_64-pc-windows-msvc`). All three
> presets are supported on every platform: a generated project builds, lints
> and tests its preset on each platform in CI (in the template repository
> itself, `test-macos` runs only the minimal preset, while `templates-matrix`
> on Linux and `test-windows` cover all three); Windows ARM64 is not
> supported. Approved screenshot baselines are rendered and compared only in
> the Linux container; see [docs/features.md](docs/features.md#platforms) for
> the per-platform matrix.

## Quick start

```sh
mise install        # installs rust 1.100.1, cargo-nextest, typos and taplo
mise run app        # builds and opens the window
```

On Linux, install the build dependencies first (Ubuntu 24.04):

```sh
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  build-essential cmake pkg-config clang \
  libfontconfig-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
  libwayland-dev libvulkan-dev libvulkan1 vulkan-validationlayers \
  libssl-dev libzstd-dev libasound2-dev libwebkit2gtk-4.1-dev \
  mesa-vulkan-drivers fonts-dejavu-core fonts-noto-cjk
```

`mesa-vulkan-drivers` provides the lavapipe software renderer and the fonts
keep offscreen screenshots stable; no display server or Xvfb is needed.

On Windows 10/11 x64, install Visual Studio Build Tools with the **Desktop
development with C++** workload and a Windows SDK, plus
[Git for Windows](https://gitforwindows.org/) (Git Bash); after `mise install`,
run `rustup component add rustfmt clippy` once. PowerShell and WSL are not
needed. See [SETUP.md §2](SETUP.md#2-platform-prerequisites).

See [SETUP.md](SETUP.md) for details, and [CONTRIBUTING.md](CONTRIBUTING.md)
before sending changes.

## Commands

| Command | What it does |
| --- | --- |
| `mise run app` | Run the desktop application. |
| `mise run quick` | Fast gate: `cargo fmt --check`, clippy `-D warnings`, nextest. |
| `mise run check` | Full gate, identical to CI: fmt, taplo, typos, clippy, nextest, build, plus `cargo machete`, `cargo deny check`, `gitleaks` and `lefthook validate`, plus `dist generate --check`. |
| `mise run screens` | Render light/dark PNG files offscreen in a Linux container (needs Docker, native arch); standard/full compare approved baselines, `mise run screens -- update` approves. |
| `mise run shot` | Deterministic PNG previews through `gpui_kit::driver` in `target/shots/` (local preview only; never a baseline; skips in CI or without a desktop session). |
| `mise run perf` | Startup / key / click / screenshot latency baseline in `target/perf/baseline.txt` (local only; skips in CI or without a desktop session). |

| `mise exec -- lefthook install` | Install the pre-commit (fmt + gitleaks), commit-msg (conventional commits) and pre-push (nextest `prepush`) hooks. |

| `APP_DATA_DIR=/tmp/notes mise run app` | Run against a disposable data directory. |
| `APP_THEME=dark APP_DRY_RUN=1 mise run app` | Override the start-up theme and run without writing any file. |

On Windows, `mise run app`, `mise run quick` and `mise run check` behave as
above (inline tasks run through `cmd /c`); `mise run screens` prints a skip
reason and exits 0 because screenshots render only in the Linux container, and
`mise run shot` / `mise run perf` print an unsupported-platform skip reason and
exit 0.

Notes and settings live in the per-user data directory
(`~/Library/Application Support/gpui-foundry-win-verify` on macOS,
`$XDG_DATA_HOME/gpui-foundry-win-verify` on Linux,
`%APPDATA%\gpui-foundry-win-verify` on Windows). Set `APP_DATA_DIR` to override it.
`APP_THEME=light|dark|system` overrides the theme for the first frame without
rewriting `settings.json`; `APP_DRY_RUN=1` (or `true`/`yes`/`on`) keeps every
mutation in memory, writes nothing and logs `[dry-run] <Action>` lines to
stderr. See [docs/features.md](docs/features.md) for the full hook table.

Shortcut overrides live in `prefs.json` next to `settings.json`; unknown keys
in both files are preserved on save. The interface language (`language`) and
the update-check preference (`update_checks`, off unless set to `true`) live
in `settings.json`.

### Single instance and `app://` URLs

The first launch binds the single-instance endpoint and becomes the primary.
On macOS and Linux it is a Unix domain socket (`$XDG_RUNTIME_DIR/<id>.sock`
when that directory exists, otherwise `<data_dir>/instance.sock`). On Windows
it is a per-user named pipe `\\.\pipe\<id>-<16hex>` derived from a hash of the
data directory; there is no socket file, the pipe is per user (not per
session), and `XDG_RUNTIME_DIR` is ignored. Set `APP_INSTANCE_SOCKET` to
override the endpoint (on Windows it must be a full `\\.\pipe\<name>` path).
Launching the app again with arguments forwards them to the running instance
and exits with code 0 before opening a window:

```sh
mise run app -- app://note/1
mise run app -- 'app://new?title=From+URL&body=Hello'
```

`app://note/<id>` selects an existing note (a missing id shows a status
message), `app://new?title=<text>&body=<text>` creates and selects a note, and
any other `app://` URL shows an "Unsupported link" status message. Arguments
that are not `app://` URLs are ignored. If another user owns the Windows pipe,
the connection is refused: the app prints a warning and starts as a standalone
primary instead of failing. Registering `app://` with the operating system is
out of scope — the app only reads its own command line.


## Project layout

```text
crates/
  core/   # no GPUI: domain model, reversible Edit, atomic fsio, paths, notes JSON store

          # + single_instance (single-instance hand-off)

  app/    # gpui-kit window: lib + thin main; actions, app, theme, settings, notes, error_page, assets

          # + palette, keybindings, history (undo/redo), i18n, about (About + update checks),
          #   deep_link (app:// parsing) and instance (single-instance glue + inbox)
deny.toml / .gitleaks.toml / lefthook.yml   # standard toolchain

docs/     # ADRs, architecture, features, GPUI lessons, upgrade guide
tools/    # rename.sh; shot.sh + perf.sh + driver-common.sh (driver previews/perf);
          # screens.sh + screens/Dockerfile (Linux screenshot container); check-commit-msg.sh; bundle/macos-release.sh (macOS .app zip)

dist-workspace.toml / release-please-config.json / .release-please-manifest.json / version.txt   # release pipeline

```

Every crate has one integration test binary (`tests/it.rs`, `autotests = false`);
the app adds a second binary, `tests/screens.rs`, for offscreen screenshots. The
app's `it` tests run on GPUI's `TestPlatform` (no display server or GPU) and
cover window interactions, persistence and the error page;
`tests/standard.rs` additionally covers the command palette, keybindings
persistence, undo/redo against core edits, language switching, the About page
and default-off update checks, `app://` link handling, start-up and forwarded
links reaching the running window through the single-instance endpoint (Unix
domain socket or Windows named pipe), unknown-key preservation and the WCAG AA
theme. `crates/core/tests/single_instance.rs`
covers the hand-off protocol itself. The
`full` preset adds a `full` module to `tests/it.rs` that checks the injected
build commit, the version display and that the release configuration files are
present.

The `screens` target renders light and dark PNGs through `HeadlessAppContext` +
`current_headless_renderer()` (Mesa lavapipe in the container), asserts the
image size and that it is not blank, and writes `target/screens/<name>.png` /
`<name>-dark.png`. On macOS it prints a skip reason and passes; on Windows it
also skips because gpui 0.3 has no headless renderer there. `mise run check`
and `mise run quick` exclude the `screens` binary on every platform, and the
Windows CI job excludes it too. `mise run screens` runs it in the Linux
container, the same script and image as CI's `screens-linux` job. `minimal` is
a smoke check for the notes window only.
standard/full render `notes`, `palette` and `settings` and, when `CI` is set,
compare them against the approved PNGs in `crates/app/tests/screens/linux/`
(plain files, no Git LFS). A changed screen fails with a red
`target/screens/<name>.diff.png`; approve the new look with `mise run screens
-- update` (Docker), or run the manual **Screens update** workflow
(`.github/workflows/screens-update.yml`) and download the `approved-screens`
artifact when you have no Docker. Review every changed PNG by hand before
committing it. A local run without `CI` never compares or rewrites baselines.

### Local previews and perf (`shot` / `perf`)

`mise run shot` builds the app with its opt-in `driver` cargo feature, launches
the real debug app with a seeded temporary `APP_DATA_DIR`, and captures
deterministic PNGs through `gpui_kit::driver` into `target/shots/` (`main`;
standard/full also capture `palette` and `settings`; pass screen names like
`mise run shot -- palette` to pick). `mise run perf` uses the same harness to
report `startup_ms`, `key_ms`, `click_ms` and `screenshot_ms` (median / min /
max) into `target/perf/baseline.txt`. Both print a skip reason and exit 0 when
`CI` is set or no desktop session is available, so they never block CI. They
render on the host (Metal on macOS) and are **not** pixel baselines: use
`mise run screens` to compare and approve baselines.


## Releasing

Conventional commits on `main` drive releases:

1. `release-please` (`.github/workflows/release-please.yml`) opens or updates a
   version PR that bumps `Cargo.toml` `[workspace.package] version`,
   `Cargo.lock`, `version.txt` and `CHANGELOG.md`.
2. Merging that PR creates a **draft** GitHub Release and the tag `vX.Y.Z`
   (`release-please-config.json`: `draft: true`, `force-tag-creation: true`),
   then dispatches `release.yml` and `macos-app.yml` with `-f tag=vX.Y.Z`.
   This explicit dispatch is required because tags and releases created with
   `GITHUB_TOKEN` do not trigger `push` or `release` workflows.
3. `.github/workflows/release.yml` is generated by cargo-dist from
   `dist-workspace.toml` (do not edit it by hand; run `dist generate`, or let
   `mise run check` run `dist generate --check`). On dispatch it builds Linux
   `x86_64` and `aarch64` archives and a Windows `x86_64` zip
   (`<app>-x86_64-pc-windows-msvc.zip`, exe at the zip root, on a
   `windows-2025` runner) with `.sha256` files, a CycloneDX SBOM
   (`cargo cyclonedx`) and cargo-auditable binaries, creates GitHub Artifact
   Attestations, uploads everything to the draft release and undrafts it.
4. `.github/workflows/macos-app.yml` builds the `.app` bundle and zip on a
   `macos-15` runner with `tools/bundle/macos-release.sh`, attests the zip and
   uploads it to the same release. It stays a separate workflow because
   cargo-dist has no macOS `.app` bundle packaging, so it cannot be merged
   into the dist-generated workflow.

Windows releases as a `.zip`: there is no installer (`.msi`/`.ps1`) and no
code signing in this phase, so unzip it and run the `.exe`. Attestations cover
the local artifacts (Linux archives, Windows zip, macOS `.app` zip); the global
SBOM, `sha256.sum` and `source.tar.gz` are not attested. Homebrew cask and
AppImage are reserved for later full work. Before the first release, replace
`OWNER` in `crates/app/Cargo.toml`'s `repository` URL with your GitHub user or
organization. Builds inject the commit SHA into `BUILD_COMMIT` (`GITHUB_SHA`,
a SHA-like `GITHUB_REF`, local `git rev-parse --short=7 HEAD`, otherwise
`dev`), and the About page shows `version (commit)`. Verify a downloaded
artifact with `gh attestation verify <file> --repo <owner>/<repo>` (for
example `gh attestation verify <app>-x86_64-pc-windows-msvc.zip --repo
<owner>/<repo>`).

The release-please config uses the `simple` strategy because this workspace
inherits its version from `[workspace.package]`; the shared `Cargo.toml` and
the two workspace entries in `Cargo.lock` are updated through `extra-files`.

```sh
tools/bundle/macos-release.sh --version 0.2.0   # build dist/macos/<app>.app + zip locally
```


## Rename

`cargo generate` already renders the project name. To rename the generated
project later:

```sh
./tools/rename.sh my-new-name
```

## Agent support and documentation

This project ships [AGENTS.md](AGENTS.md) with house rules, commands and
architecture notes; [CLAUDE.md](CLAUDE.md) simply points to it. Install the
official gpui-kit agent skill for up-to-date GPUI/gpui-kit guidance instead of
copying docs by hand:

```sh
npx skills add longbridge/gpui-kit
```

Documentation in this repository:

- [docs/features.md](docs/features.md) — preset comparison, module list,
  features, commands and environment hooks.
- [docs/architecture.md](docs/architecture.md) — layering, data flow, UI,
  persistence, previews and testing layout.
- [docs/lessons.md](docs/lessons.md) — GPUI / gpui-kit pitfalls and workarounds.
- [docs/upgrading.md](docs/upgrading.md) — the weekly Renovate gpui-kit upgrade
  routine and the 0.x → 1.x checklist.
- [docs/adr/](docs/adr/README.md) — architecture decision records.

`gpui-kit` is pinned exactly (`=1.1.0`) and `Cargo.lock` is committed. Renovate
(`.github/renovate.json`) opens one upgrade PR every Monday (UTC) with the
release notes excerpt and a checklist; PRs are never merged automatically. Run
`mise run check` and `mise run screens` before merging, and record breaks in
`docs/lessons.md` / `docs/upgrading.md`.

## Optional CLI

`crates/cli` is intentionally not generated in any preset. If you later want a
CLI that shares `core`, run `cargo new crates/cli`, depend on
`gpui-foundry-win-verify-core`, and add it to the workspace members. See
[AGENTS.md](AGENTS.md).

## License

MIT OR Apache-2.0 — see [LICENSE-MIT](LICENSE-MIT) and
[LICENSE-APACHE](LICENSE-APACHE).
