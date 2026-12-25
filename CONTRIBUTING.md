# Contributing

Thanks for helping improve this project. Read [AGENTS.md](AGENTS.md) first —
it lists the house rules, module conventions and common commands.

## Workflow

1. Install tools with `mise install` and run `mise run app` once to check your
   environment.
2. Create a branch and make a focused change.
3. Add or update tests at the public seam:
   - core behavior in `crates/core/tests/it.rs` (plus module unit tests),
   - UI behavior in `crates/app/tests/it.rs` with `#[gpui_kit::test]`,
   - offscreen screenshots in `crates/app/tests/screens.rs`; run them with
     `mise run screens` (needs Docker; they skip on macOS and Windows
     nextest),
   - command palette, keybindings persistence, undo/redo, language switching,
     About/update checks, `app://` link handling and single-instance hand-off,
     unknown-key preservation and theme contrast in
     `crates/app/tests/standard.rs`,
   - the single-instance protocol (Unix socket / Windows named pipe) in
     `crates/core/tests/single_instance.rs`.
4. Run `mise run quick` while iterating and `mise run check` before pushing.
   For a quick look at the real window, run `mise run shot` (deterministic
   previews in `target/shots/`, rendered with a seeded temporary data
   directory); measure startup and action latency with `mise run perf`
   (`target/perf/baseline.txt`). Both skip in CI and never replace `mise run
   screens` approval. Use `APP_DRY_RUN=1` to exercise mutating actions without
   writing files, or `APP_THEME=dark` to preview the dark palette. On Windows,
   `mise run screens`, `mise run shot` and `mise run perf` print a skip reason
   and exit 0; `mise run quick` / `check` run normally. CI
   (`.github/workflows/ci.yml`) runs the same checks on push to `main`, on
   pull requests and on manual dispatch; its `screens-linux` job runs
   `./tools/screens.sh`, the same script as `mise run screens`, and its
   `test-windows` job runs clippy, build and nextest (excluding `screens`) on
   `windows-2025`.
5. Use [Conventional Commits](https://www.conventionalcommits.org/) messages
   (`feat:`, `fix:`, `docs:`, `chore:`, ...).

## Pull request expectations

- No new clippy warnings: CI runs clippy with `-D warnings` over the whole
  workspace and all targets.
- Keep `crates/core` free of GPUI and of `crates/app` (ADR 0002).
- Keep app modules independent; wire new behavior in `crates/app/src/app.rs`.
- New user-facing actions go through the registry in
  `crates/app/src/actions.rs`, not ad-hoc bindings. Keybindings overrides,
  the palette and the settings page derive from the same entries.

- Keep the standard gates green: `deny.toml` allows only permissive licenses
  (narrow exceptions aside), `cargo deny check` also denies yanked crates and
  non-crates.io sources, `.gitleaks.toml` extends the default secret rules,
  and `lefthook.yml` runs fmt + gitleaks on commit, the conventional-commit
  check on commit messages and `nextest --profile prepush` on push.

- Every file write goes through `app_core::fsio` and stays atomic.
- `gpui-kit` stays pinned exactly (`=1.1.0`) and `Cargo.lock` is updated in
  the same change. Do not add git fork patches; see `docs/upgrading.md`.
- Architectural decisions get an ADR in `docs/adr/`; GPUI pitfalls and their
  workarounds go into `docs/lessons.md`.
- Changes that affect the UI should be checked with `mise run screens`
  (Docker, native architecture). `minimal` is a smoke render; standard/full
  compare `notes`, `palette` and `settings` against the approved PNG files
  under `crates/app/tests/screens/linux/`. On failure open the red
  `target/screens/<name>.diff.png`, then approve with `mise run screens --
  update`, open every changed PNG under `crates/app/tests/screens/linux/` and
  commit it. Without Docker, run the manual **Screens update** workflow,
  download the `approved-screens` artifact, copy it over the baseline
  directory, review each image, and commit. `gpui_kit::driver` previews are
  for looking only and never replace approval. Local runs without `CI` never
  compare or rewrite baselines.

## Dependency updates

- `gpui-kit` is pinned exactly (`=1.1.0`) and upgraded weekly through Renovate
  (`.github/renovate.json`). Renovate opens a PR on Monday (UTC) with the
  release notes excerpt and an upgrade checklist; PRs are never merged
  automatically. Read the notes, run `mise run check` and `mise run screens`,
  review every changed PNG under `crates/app/tests/screens/linux/`, update
  `docs/lessons.md` and `docs/upgrading.md`, and keep the updated `Cargo.lock`
  in the same commit. See [docs/upgrading.md](docs/upgrading.md) for the full
  routine.
- Other crate updates go through `cargo update -p <crate>` and the same gates.
  Do not add git fork patches; document any unavoidable workaround in an ADR.


## Releasing

Releases are automated from conventional commits: merge the release-please PR
to create the draft release and tag, which dispatches `release.yml`
(cargo-dist) and `macos-app.yml` (macOS `.app` zip). Change
`dist-workspace.toml` and run `dist generate` rather than editing
`.github/workflows/release.yml` by hand. See [README.md](README.md#releasing).


## Repository hygiene

- Do not commit `target/` (including `target/screens/` renders,
  `target/shots/` previews and `target/perf/` reports), local data
  directories (`notes.json`, `settings.json`, `prefs.json`) or
  `mise.local.toml`. Approved baselines, when your preset has
  them, live under `crates/app/tests/screens/linux/` and are committed as
  plain PNG files (no Git LFS).
- Secrets never belong in the repository; `SECURITY.md` explains reporting.

## Template maintenance

If you are working in the gpui-foundry template repository rather than a
generated project, the additional maintenance notes are in the "Template
maintenance" section of [AGENTS.md](AGENTS.md) (preset pruning rules and
Liquid placeholders).
