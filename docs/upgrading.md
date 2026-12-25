# Upgrading

This project follows an explicit upgrade discipline for `gpui-kit` and the
toolchain. Read this before bumping versions.

## Ground rules

- `gpui-kit` is pinned exactly in the root `Cargo.toml` workspace dependencies
  (`gpui-kit = "=1.1.0"`). Do not write a floating range like `"1"` — an
  unnoticed minor bump can change rendering or APIs.
- `Cargo.lock` is committed and must be updated in the same change as the
  manifest. `mise run check` runs cargo with `--locked`, so a stale lock file
  fails locally and in CI.
- No git fork patches. If an upstream fix is required, open an issue upstream;
  if a temporary patch is unavoidable, document it in an ADR and remove it as
  soon as the release lands.
- Rust is pinned in `mise.toml` (`rust = "1.100.1"`), which is also what CI
  uses through `jdx/mise-action`. Bump it there only, and update this file.
  The full preset's `dist-workspace.toml` repeats the version as
  `rust-toolchain-version` because the cargo-dist release workflow builds with
  rustup instead of mise; that value is derived, and the template self-check
  fails when it drifts from `mise.toml`.

## Upgrading gpui-kit

1. Read the gpui-kit release notes and the upstream CHANGELOG; note breaking
   changes and new minimum Rust version.
2. In a branch, update the exact pin in the root `Cargo.toml` and run
   `cargo update -p gpui-kit` (and any of its family crates the lock still
   resolves to older versions).
3. If the new release needs a newer stable Rust, bump `rust` in `mise.toml`
   first and run `mise install` (in the full preset also update
   `rust-toolchain-version` in `dist-workspace.toml`, which must match it).
4. Run `mise run check`. Fix compile errors in the thin glue first
   (`crates/app/src/app.rs`, `actions.rs`, `theme.rs`); keep `crates/core`
   untouched unless a domain API changed.
5. Run `mise run app` and click through: create a note, edit title and body,
   switch theme, delete a note, restart and confirm persistence.
6. Run `mise run screens` (needs Docker) and inspect any changed PNG files; a
   renderer or text-shaping change shows up here even when tests pass. On
   standard/full a changed screen fails with `target/screens/<name>.diff.png`
   (changed pixels in red); approve with `mise run screens -- update` and look
   at every changed PNG under `crates/app/tests/screens/linux/` before
   committing it. Without Docker, run the manual **Screens update** workflow
   and download the `approved-screens` artifact instead.
7. Write down every API break or workaround in `docs/lessons.md`, and update
   this file's checklist below if the shape repeats.

`mise run shot` renders the UI through the host driver for a quick look while
you work on the bump, and `mise run perf` records a startup/action baseline.
Both are local previews only: they never replace `mise run screens` approval.

## Weekly gpui-kit updates (Renovate)

`.github/renovate.json` configures Renovate to open a gpui-kit upgrade PR every
Monday (UTC):

- `schedule: ["* * * * 1"]` with `"timezone": "UTC"` lets Renovate create
  branches only on Mondays; it does not trigger Renovate itself, so the
  repository must have the Renovate app installed (renovatebot.com or a
  self-hosted runner).
- The gpui-kit `packageRules` entry matches the `cargo` manager for
  `gpui-kit`, keeps the exact `=x.y.z` pin (`rangeStrategy: "replace"`),
  groups all bumps into one PR (`groupName: "gpui-kit"`), attaches the
  `dependencies` and `gpui-kit` labels, and disables automerge.
- `fetchChangeLogs: "pr"` fetches the upstream release notes, and
  `prBodyTemplate` keeps the `changelogs` section in the PR body so the release
  notes excerpt sits next to the checklist from `prBodyNotes`. (Current
  Renovate config calls this `fetchChangeLogs` with the `changelogs` template
  section; older configs used the removed `fetchReleaseNotes` option.)
- GitHub Actions pinned to commit SHAs are updated by the same Renovate
  config on the same weekly schedule.

Monday routine for the PR:

1. Open the PR and read the release notes excerpt in the body (breaking
   changes, new minimum Rust version, changed features).
2. If the minimum Rust version moved, bump `rust` in `mise.toml` in the same
   branch and run `mise install` (CI reads the same table through
   `jdx/mise-action`; in the full preset update `dist-workspace.toml`'s
   `rust-toolchain-version` to match, re-run `dist generate`, and let
   templates-check confirm the two agree).
3. Run `mise run check` locally; fix compile breaks in the thin glue first
   (`crates/app/src/app.rs`, `actions.rs`, `theme.rs`), keeping `crates/core`
   untouched unless a domain API changed. `Cargo.lock` must be updated in the
   same commit as the pin.
4. Run `mise run screens` (Docker, native architecture). On standard/full a
   changed screen fails with `target/screens/<name>.diff.png`; review every
   changed PNG, approve intended changes with `mise run screens -- update`, and
   commit the baselines after looking at them by hand. Without Docker use the
   manual **Screens update** workflow and its `approved-screens` artifact.
5. Optionally check the UI first with `mise run shot` and record a latency
   point with `mise run perf`; neither replaces the container screens.
6. Record API breaks or workarounds in `docs/lessons.md` and update the
   historical checklist below when the shape repeats.
7. Merge only when `mise run check` and the PR's CI (including
   `screens-linux`, `test-windows` and `templates-matrix` on the template
   repository) are green.

### Historical checklist: 0.11 → 1.1

- Import everything from `gpui_kit::*` / `gpui_kit::prelude::*`; do not depend
  on `gpui` directly (ADR 0001).
- Window creation goes through `gpui_kit::open_window`, which wraps the view in
  gpui-base's `Root` (dialog/notification layers) and returns a `Task`.
- `gpui_kit::init(cx)` initializes component/base globals; call it once before
  opening windows.
- Register an `AssetSource` that delegates to `gpui_kit::assets::Assets` so
  component icons still resolve.
- `Theme::change` loads the registered default theme; apply custom colors in a
  second `Theme::update` call (see `crates/app/src/theme.rs`).
- `gpui-kit/test-support` in `[dev-dependencies]` is enough for
  `#[gpui_kit::test]`, `TestPlatform`, `TestWindow` and `VisualTestContext`.
- Offscreen screenshots use `HeadlessAppContext` +
  `gpui_kit::platform::current_headless_renderer()` (gpui 0.3.0). Upstream gpui
  main replaces `HeadlessAppContext` with
  `TestAppContext::builder()...open_headless_window()`; migrate the capture
  helper in `crates/app/tests/screens.rs` if that lands in a gpui-kit release.

## Upgrading the template itself

Generated projects own their code; there is no automatic template sync.

- If you regenerate from a newer template into a temporary directory, diff the
  file trees and port only what you need (`docs/adr/`, `docs/lessons.md`,
  test layout, workflows).
- Keep the same layout when porting: `core` stays GPUI-free, app modules stay
  independent, and tests stay as one `tests/it.rs` per crate.
- Conventional commits make the history readable when revisiting an upgrade
  later.

## Upgrading other dependencies

- Run `cargo update -p <crate>` for transitive bumps that stay within
  semver, then `mise run check`.
- New direct dependencies need a reason: prefer the standard library, then
  crates already in the lock. Keep `crates/core` free of UI crates and keep
  `gpui-kit` as the only GPUI entry point.
- Format and toml tool versions are pinned in `mise.toml`; bump them there and
  fix any new `typos` / `taplo` findings in the same change.
