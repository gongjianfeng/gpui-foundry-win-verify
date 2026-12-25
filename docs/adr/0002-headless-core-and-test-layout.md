# ADR 0002 — Headless core and one integration test binary per crate

- Status: accepted
- Date: 2026-12-24

## Context

Desktop code tends to mix business rules into views, which makes the rules
testable only through a window and couples every change to the UI toolkit.
Separately, Cargo's default test discovery compiles one integration test binary
per file under `tests/`. Each binary links the whole dependency graph — for
GPUI that is expensive in link time and disk space, and it grows with every
test file.

## Decision

- Split the workspace into `crates/core` and `crates/app`.
  - `core` has no GPUI dependency and never imports `app`. It owns the domain
    model (`domain`), reversible `Edit` operations whose `apply` returns the
    inverse edit (`edit`), atomic file writes with injectable faults (`fsio`),
    per-user paths (`paths`) and JSON persistence (`notes`).
  - `app` is a library with a thin `main.rs`. Its feature modules (`actions`,
    `assets`, `error_page`, `notes`, `settings`, `theme`) do not reference
    each other; only `app.rs` wires them together.
- Every crate sets `autotests = false` and declares a single
  `[[test]] name = "it" path = "tests/it.rs"`. Additional test files are
  modules included from `it.rs` (`mod common;`). Unit tests stay inside the
  module they cover (`#[cfg(test)] mod tests`).
- Core integration tests cover the end-to-end notes lifecycle and `fsio`
  fault injection. App integration tests use `#[gpui_kit::test]` with
  `TestAppContext` / `TestWindow` / `VisualTestContext` to drive the window
  without a display server or GPU.
- Test code is exempt from `unwrap_used` via `#![allow(clippy::unwrap_used)]`
  in `tests/it.rs` or on the test module; production code keeps the warning.

## Consequences

- Business rules can be tested in milliseconds without linking GPUI.
- Test binaries and `target/` stay small: one heavy binary per crate instead
  of one per test file.
- The rule "no unsafe code" stays enforceable workspace-wide.
- An app that needs more test binaries (for example `screens.rs` for offscreen
  screenshots) adds an explicit `[[test]]` entry; it does not re-enable
  autodiscovery.
