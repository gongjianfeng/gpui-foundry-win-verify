# ADR 0003 — Agent feedback loop: driver previews, perf baseline and env hooks

- Status: accepted
- Date: 2026-12-25

## Context

People and coding agents need to look at the running UI and measure latency
without touching real user data, without a Docker daemon, and without making
CI depend on a desktop session. `gpui_kit::driver` controls the real app on
its main thread through `GPUI_KIT_DRIVER=stdin` and can capture PNGs, but it
requires the `driver` cargo feature, a debug build and a desktop session.
Offscreen screenshot regression (`mise run screens`) runs on the Linux
container renderer and owns the approved pixel baselines; the two must not be
confused.

## Decision

- `crates/app` exposes an opt-in `driver` cargo feature
  (`driver = ["gpui-kit/driver"]`), off by default. `Cargo.lock` lists the
  driver dependencies so default and `--features driver` builds both work with
  `--locked`.
- `tools/shot.sh` (`mise run shot`) drives the real debug app with a seeded
  temporary `APP_DATA_DIR` (and `APP_INSTANCE_SOCKET` on standard/full), a
  fixed logical window size, `frame 8` to settle and `screenshot` into
  `target/shots/<name>.png`. It never reads or writes user data and is not a
  pixel baseline; approval stays with `mise run screens`.
- `tools/perf.sh` (`mise run perf`) uses the same harness to report
  median/min/max for `startup_ms`, `key_ms`, `click_ms` and `screenshot_ms`
  into `target/perf/baseline.txt` (plus raw samples in `target/perf/runs.tsv`).
- Both scripts share `tools/driver-common.sh`, build the app with the driver
  feature, and skip with exit code 0 and a printed reason when `CI` is set or
  no desktop session is detected (macOS `launchctl print gui/<uid>`, Linux
  `DISPLAY`/`WAYLAND_DISPLAY`; `DRIVER_HEADLESS=1` forces the skip path).
  Neither runs in CI.
- `app::env::Hooks` centralises two environment hooks:
  - `APP_THEME` (`light`, `dark`, `system`) overrides the theme preference for
    the first frame without rewriting `settings.json`.
  - `APP_DRY_RUN` (truthy) skips every file write (notes, settings, keybinding
    overrides), keeps mutations in memory and prints `[dry-run] <Action>` to
    stderr so driver replies on stdout stay clean.
  `APP_DATA_DIR` stays in `app_core::paths`; the write-skipping lives in
  `NotesStore::with_dry_run`, `Settings::with_dry_run` and
  `Keybindings::with_dry_run` rather than in a global switch.
- Renovate (`.github/renovate.json`) schedules gpui-kit updates for Mondays
  (UTC, `["* * * * 1"]`), keeps the exact pin (`rangeStrategy: "replace"`),
  fetches the release notes into the PR body (`fetchChangeLogs: "pr"`) and
  adds an upgrade checklist; PRs are never automerged.

## Consequences

- Agents can inspect the UI and measure a latency baseline on a desktop
  machine with one command while approved baselines remain deterministic on
  the container renderer.
- Previews and perf reports are host-specific and stay under the gitignored
  `target/` directory.
- CI remains green on headless runners: the scripts skip before launching the
  app, and the `driver` feature is not enabled by normal builds or tests.
- Dry-run gives a safe way to drive mutating actions during previews and in
  tests without process-global environment variables.
- Adding a driver dependency to a future gpui-kit release requires regenerating
  the lock file in a generated project and copying the `gpui-kit` block back,
  or `--locked` builds with the feature will fail (see `docs/lessons.md`).
