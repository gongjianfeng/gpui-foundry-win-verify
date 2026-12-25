# Setup

This guide gets a generated project running locally. The template pins every
tool through [mise](https://mise.jdx.dev); you do not need a separate rustup
setup.

## 1. Install mise

```sh
curl https://mise.run | sh
# make sure ~/.local/bin is on PATH, then:
mise --version
```

## 2. Platform prerequisites

- **macOS 15+**: Xcode Command Line Tools (`xcode-select --install`).
- **Linux (Ubuntu 24.04)**:

  ```sh
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    build-essential cmake pkg-config clang \
    libfontconfig-dev libxkbcommon-x11-dev libxcb1-dev libx11-xcb-dev \
    libwayland-dev libvulkan-dev libvulkan1 vulkan-validationlayers \
    libssl-dev libzstd-dev libasound2-dev libwebkit2gtk-4.1-dev \
    mesa-vulkan-drivers fonts-dejavu-core fonts-noto-cjk
  ```

  A display server is only needed to open the real window. `mise run check`
  and the GPUI `TestPlatform` tests run without one. `mesa-vulkan-drivers`
  (lavapipe) and the fonts are what the offscreen `screens` target uses when
  `CI` is set; Xvfb is not needed.
- **Windows 10/11 x64** (`x86_64-pc-windows-msvc`; ARM64 is not supported):
  - Visual Studio Build Tools (or Visual Studio) with the **Desktop
    development with C++** workload and a Windows SDK. The SDK ships `rc.exe`
    and `fxc.exe`, which gpui-kit finds automatically; set `GPUI_FXC_PATH`
    only for a non-default SDK location.
  - [Git for Windows](https://gitforwindows.org/) (Git Bash). `mise run
    screens`/`shot`/`perf`, `tools/rename.sh`, `tools/check-commit-msg.sh`
    and the lefthook hooks run through bash; mise prefers the standard Git
    install and skips the WSL `bash.exe` (`MISE_BASH_PATH` overrides it).
  - mise (below) or rustup with Rust 1.100.1. The toolchain installed by mise
    lacks `rustfmt` and `clippy`; run `rustup component add rustfmt clippy`
    once after `mise install`.
  - PowerShell is not needed: inline tasks run through `cmd /c` and bash
    tasks/hooks through Git Bash. WSL is not required and is not a CI target.

## 3. Install tools and run the app

```sh
mise install      # rust 1.100.1, cargo-nextest, typos, taplo

mise install      # also installs cargo-deny, cargo-machete, gitleaks, lefthook and sccache
mise exec -- lefthook install   # optional: pre-commit / commit-msg / pre-push hooks

mise trust        # once, if mise asks you to trust this project config
mise run app      # build and open the window
```

The first build compiles gpui-kit and its dependencies and takes a few
minutes; later builds are incremental.

On Windows the `mise install` toolchain lacks `rustfmt` and `clippy`; run
`rustup component add rustfmt clippy` once after it. If you use rustup instead
of mise, install Rust 1.100.1 and the same two components.

## 4. Run the gates

```sh
mise run quick    # fmt --check, clippy -D warnings, nextest
mise run check    # quick + taplo fmt --check, typos, cargo build --locked,
                  # plus cargo machete, cargo deny check, gitleaks and lefthook validate,
                  # plus dist generate --check
```

CI runs the same commands through `jdx/mise-action`; passing `mise run check`
locally is the same gate as a pull request. On Windows the inline tasks run
through `cmd /c` (no WSL or bash needed), and `nextest` uses
`-E "not binary(screens)"` on all three platforms, so the counts match.

The standard toolchain adds `deny.toml` (cargo-deny: permissive licenses,
yanked crates and non-crates.io sources denied), `.gitleaks.toml` (default
secret rules, skipping `target/` and `.git/`), `lefthook.yml` and local
`sccache`: `mise.toml`'s `[env]` table sets `RUSTC_WRAPPER = "sccache"` for
`mise run` and `mise exec` (both local gates and CI), while the cargo-dist
release workflow does not go through mise and builds without the wrapper.
The commit-msg hook runs `tools/check-commit-msg.sh`, which accepts
Conventional Commits subjects such as `feat(palette): add command palette`.


## 5. Screenshots

```sh
mise run screens            # render in the Linux container (needs Docker)
mise run screens -- update  # approve changed baselines (standard/full)
```

`mise run screens` builds `tools/screens/Dockerfile` (Ubuntu 24.04 + Mesa
lavapipe + pinned fonts, no Xvfb), mounts the project into a **native
architecture** container (never `--platform` emulation), sets `CI=1`, and runs
the `screens` test target with nextest. Every screen is rendered light and dark
after 8 settle frames, checked for size and non-blank colors, and written to
`target/screens/<name>.png` / `<name>-dark.png`.

- **`minimal`** is a smoke check: it renders the notes window only and never
  compares baselines, and it ships no approved PNG files.
- **standard/full** render `notes`, `palette` and `settings` (the keybindings
  page) and compare each image against the approved PNGs in
  `crates/app/tests/screens/linux/`. Comparison happens only when `CI` is set
  (the container sets `CI=1`; GitHub Actions sets it too). Without `CI` a run
  only writes renders to `target/screens/` — it never compares or rewrites a
  baseline.
- Thresholds: a pixel counts as changed when any channel differs by more than
  24 (`PIXEL_TOLERANCE`); checking fails above 0.2% changed pixels
  (`CHANGED_SHARE`) and writes `target/screens/<name>.diff.png` (changed pixels
  red, the rest dimmed); `-- update` rewrites a baseline only above 0.03%
  (`UPDATE_SHARE`), so real small changes are still written for review while
  render noise does not churn files. A missing or resized baseline fails a
  check and is written by `-- update`.
- **Approving with Docker** (macOS or Linux):
  1. `mise run screens`; on failure open every `target/screens/<name>.diff.png`.
  2. `mise run screens -- update`; it rewrites the changed baselines and keeps
     the diffs in `target/screens/` for review.
  3. `git status` and open every changed PNG under
     `crates/app/tests/screens/linux/` by hand.
  4. Commit the PNGs you reviewed.
- **Approving without Docker** (macOS developers): push your branch, manually
  run the **Screens update** workflow (`.github/workflows/screens-update.yml`)
  from the Actions tab, download the `approved-screens` artifact, copy its PNG
  files over `crates/app/tests/screens/linux/`, review each changed image by
  hand, and commit. The workflow runs `./tools/screens.sh update` on
  `ubuntu-24.04`, the same container image as `screens-linux`.
- **Not an approval**: `gpui_kit::driver` previews render with the host
  renderer (Metal on macOS). They help you look at the UI, but they never
  compare or rewrite baselines.
- **macOS**: `cargo nextest run --workspace` includes the `screens` target,
  which prints a skip reason and passes (GPUI's Mac platform can only be created
  on the main thread). Pixel comparison happens only in the Linux container.
- **Linux**: without the `CI` environment variable a missing renderer prints a
  skip reason; with `CI` set it fails loudly instead of skipping. Install
  `mesa-vulkan-drivers` or use the container.
- **Windows**: `mise run screens` prints
  `screens: skipped: unsupported platform ...` and exits 0; baselines are
  rendered and compared only in the Linux container (gpui 0.3 has no headless
  renderer on Windows).
- **Failure artifacts**: CI's `screens-linux` job runs `./tools/screens.sh` and
  uploads `target/screens/` when it fails. Locally, look in `target/screens/`;
  outputs are owned by your user again after the container exits.
- `target/screens/` is generated output and is not committed. Approved
  baselines are committed as plain PNG files under
  `crates/app/tests/screens/linux/` — no Git LFS is used, and the ordinary
  checkout is enough for CI.

## 6. Local previews, perf and environment hooks

```sh
mise run shot                      # main.png in target/shots/ (standard/full: also palette, settings)
mise run shot -- palette           # capture one screen by name
mise run perf                      # startup / key / click latency -> target/perf/baseline.txt
```

- **`mise run shot`** builds the app with its opt-in `driver` cargo feature,
  launches the real debug app with a seeded temporary `APP_DATA_DIR`, sends
  `windows`, `frame 8`, `screenshot` and `quit` over `GPUI_KIT_DRIVER=stdin`,
  and writes PNGs to `target/shots/`. The seed and window size are fixed, so
  repeated runs on the same machine are byte-identical. It never reads or
  writes your notes or settings. It is a **local preview**: the host renderer
  (Metal on macOS) differs from the Linux container that owns the approved
  baselines, so use `mise run screens` to compare and approve.
- **`mise run perf`** reuses the same harness and reports median/min/max for
  `startup_ms` (launch to first `windows` reply), `key_ms` (`key
  secondary-n`), `click_ms` (`click id:new-note`) and `screenshot_ms`. Raw
  samples stay in `target/perf/runs.tsv`; the readable report is
  `target/perf/baseline.txt`. Both are generated output and are not committed.
- **Skips instead of failing.** When `CI` is set, or no desktop session is
  available (macOS `launchctl print gui/<uid>` fails, Linux has neither
  `DISPLAY` nor `WAYLAND_DISPLAY`), both commands print a skip reason and exit
  0. On Windows they print `unsupported platform MINGW64_NT-... for
  gpui_kit::driver previews` and exit 0. `DRIVER_HEADLESS=1 mise run shot`
  forces that path. They never run in CI.
- **Environment hooks** (all presets unless noted):

  | Variable | Effect |
  | --- | --- |
  | `APP_DATA_DIR` | Data directory override (`notes.json`, `settings.json`, `prefs.json`). |
  | `APP_THEME` | `light`, `dark` or `system`: overrides the theme for the first frame without rewriting `settings.json`; unknown values are ignored. |
  | `APP_DRY_RUN` | Truthy (`1`, `true`, `yes`, `on`): writes no files; mutating actions still update the window in memory and log `[dry-run] <Action>` to stderr (stdout stays clean for driver replies). |
  | `APP_INSTANCE_SOCKET` | Single-instance endpoint override: Unix socket path on macOS/Linux, full `\\.\pipe\<name>` pipe path on Windows. |
  | `DRIVER_HEADLESS` | `1` forces `shot`/`perf` to take the no-desktop skip path. |

  Example: `APP_DATA_DIR=/tmp/demo APP_THEME=dark APP_DRY_RUN=1 mise run app`
  opens the dark palette against a disposable directory and refuses to write
  anything. `docs/features.md` lists every hook and recorded dry-run action.

## 7. Where your data lives

- macOS: `~/Library/Application Support/gpui-foundry-win-verify/`
- Linux: `$XDG_DATA_HOME/gpui-foundry-win-verify/` or
  `~/.local/share/gpui-foundry-win-verify/`
- Windows: `%APPDATA%\gpui-foundry-win-verify\` (falling back to
  `USERPROFILE\AppData\Roaming\<app-id>`, then
  `HOME\AppData\Roaming\<app-id>`, then plain `<app-id>`)

Files: `notes.json` (the notes document) and `settings.json` (theme
preference, the interface language and update-check preference, plus any
unknown keys, preserved on save) and `prefs.json`
(keybinding overrides under `keybindings`, also preserving unknown
keys). Override the directory with `APP_DATA_DIR`:

```sh
APP_DATA_DIR=/tmp/notes-demo mise run app
```

Standard/full also keep a single-instance endpoint. On macOS/Linux it is a
Unix domain socket at `$XDG_RUNTIME_DIR/gpui-foundry-win-verify.sock` when
`XDG_RUNTIME_DIR` is set, or at `<data_dir>/instance.sock` otherwise. On
Windows it is a per-user named pipe `\\.\pipe\<app-id>-<16hex>`
derived from a hash of the data directory: there is no socket file, the pipe
is per user (not per session), and `XDG_RUNTIME_DIR` is ignored.
`APP_INSTANCE_SOCKET` overrides the full endpoint path (on Windows it must be a
complete `\\.\pipe\<name>` path). If another user owns the pipe, the
connection is refused: the app prints a warning and starts as a standalone
primary instead of failing. Cross-user access control is a known limitation
not exercised by CI (the runner has one user). See [README.md](README.md) for
the `app://` URL routes.


## 8. Generating a project (if you are not already in one)

```sh
cargo install cargo-generate --locked        # >= 0.23.14
cargo generate --git <template-repo-url> -n my-app -d preset=minimal
```

`preset` accepts `minimal` (default), `standard` and `full`. Preset-specific
files that are not shipped are pruned at generation time. After generating,
you can rename the project at any time with `./tools/rename.sh <new-name>`.
`standard`/`full` add the command palette, the keybindings settings page,
undo/redo, i18n (English / Simplified Chinese), the About page with opt-in
update checks (off by default), single-instance
hand-off and the `app://` URL scheme (`app://note/<id>`,
`app://new?title=..&body=..`), plus the standard toolchain
described above; `minimal` omits those files, tools and tasks. `full` reserves
the release toolchain and the P3 ecosystem modules. `docs/features.md` compares
the three presets.

`full` also installs `cargo-dist` (the `dist` binary) and
`cargo-about`, injects the build commit (`crates/app/build.rs`, shown as
`version (commit)` on the About page), and ships the release pipeline
(`release-please.yml`, `release.yml` generated from `dist-workspace.toml`, and
the `macos-15` `.app` zip workflow). `mise run check` also runs
`dist generate --check`. `pr-run-mode = "skip"` keeps the generated
`release.yml` off pull requests (releases are dispatched by release-please or
`workflow_dispatch`), and `dist-workspace.toml`'s `rust-toolchain-version` is a
derived copy of `mise.toml`'s `rust` pin checked by the template self-check.
`dist-workspace.toml` targets Linux x86_64/aarch64 and Windows x64
(`x86_64-pc-windows-msvc` on a `windows-2025` runner, shipped as a `.zip`).
See [README.md](README.md#releasing).


## Troubleshooting

- **`mise` refuses to run the config**: run `mise trust` in the project root.
- **Linux build fails finding system libraries**: install the apt packages
  above; gpui-kit links against fontconfig, xkbcommon, X11/xcb and Wayland.
- **`notes.json` is corrupted**: the app shows an error page with a Retry
  button; fix or delete the file, then click Retry.
- **`screens` skipped with "no headless GPU renderer"**: the `CI` variable is
  unset and Mesa lavapipe is missing. Install `mesa-vulkan-drivers` or run
  `mise run screens`, which uses its own container.
- **`CI` is set but no headless GPU renderer**: the test refuses to skip
  silently. Install `mesa-vulkan-drivers` (and the fonts) on the runner, or run
  the container script. To reproduce this guard on any machine:
  `CI=1 SCREENS_SIMULATE_NO_RENDERER=1 cargo nextest run -p <app> --test screens`.
- **`mise run screens` says Docker is required**: install OrbStack or Docker
  Desktop. The script runs a native-architecture container and never uses
  `--platform` emulation.
- **`screens` fails with "N of pixels changed" (standard/full)**: the UI
  differs from the approved baseline. Open `target/screens/<name>.diff.png`
  (changed pixels red); if the change is intended, run `mise run screens --
  update`, look at every changed PNG under `crates/app/tests/screens/linux/`,
  and commit them. Without Docker, run the **Screens update** workflow and
  download the `approved-screens` artifact.
- **`screens` fails with "approved baseline is unusable"**: a new screen has
  no approved PNG yet, or the window size changed. Approve it with
  `mise run screens -- update`.
- **`mise run shot` / `mise run perf` print "skipped"**: `CI` is set, or the
  host has no desktop session (macOS `gui/<uid>` missing, Linux
  `DISPLAY`/`WAYLAND_DISPLAY` unset), or `DRIVER_HEADLESS=1` is set. That is
  the expected exit-0 skip path; run them from a local desktop terminal.
- **`shot` / `perf` fail to build with the driver feature**: the app builds
  with `--features driver` and `--locked`; make sure `Cargo.lock` is committed
  and unchanged, then run `mise run check`. The driver needs a debug build.
- **`shot: unknown screen`**: `main` exists on every preset; `palette` and
  `settings` only on standard/full. Pass screen names after `--`:
  `mise run shot -- main palette`.
- **Weekly gpui-kit bump PR sits around**: Renovate (`.github/renovate.json`)
  runs only on Mondays (UTC) and needs the Renovate app installed on the
  repository. Follow the Monday routine in `docs/upgrading.md`; for other
  dependencies use `cargo update -p <crate>` and `mise run check`.
- **Slow first build**: dependencies are built without debug info and `png` /
  `fdeflate` at `opt-level = 3` (see root `Cargo.toml` profiles).
