# ADR 0001 — Build the desktop shell on gpui-kit

- Status: accepted
- Date: 2026-12-24

## Context

GPUI is the renderer and windowing layer behind Zed, published as a family of
`gpui-pre-*` crates that move together. Building an application directly on
bare GPUI means wiring the platform layer, component library, assets and
testing helpers by hand and tracking each crate's versions separately. The
pinned `gpui 0.3.0` family requires a recent stable Rust (1.100+) and changes
between releases.

## Decision

- Depend on `gpui-kit = "=1.1.0"` and nothing from the `gpui` family directly.
  `gpui-kit` re-exports GPUI as `gpui_kit::*`, plus the platform layer,
  `gpui-base`, the `gpui-component` library and bundled icons. Applications
  import from `gpui-kit` only and list no other GPUI crate.
- Pin `gpui-kit` exactly (`"=1.1.0"`) and commit `Cargo.lock`. Upgrades are
  deliberate and documented in `docs/upgrading.md`.
- Enable `gpui-kit/test-support` only in `[dev-dependencies]` so the test
  harness (`TestPlatform`, `TestWindow`, `VisualTestContext`) is available to
  tests without bloating production builds.
- Build the window with `gpui_kit::application().with_assets(...)` and
  `gpui_kit::open_window`, registering our `AppAssets` over the bundled icons.

## Consequences

- One dependency line carries the whole UI stack; switching backends (for
  example the `gpui-fast` feature) stays a feature decision rather than an
  import rewrite.
- Stable Rust 1.100.1 is enough; no nightly toolchain and no git fork patches
  are needed.
- We follow gpui-kit's release cadence. The exact pin and the lock file make
  an upgrade a reviewable diff instead of a silent break.
- Tests can run window interactions on `TestPlatform` without a display server
  or GPU; pixel-level checks belong to a separate `screens` target on Linux.
