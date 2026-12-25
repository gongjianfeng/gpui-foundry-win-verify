#!/usr/bin/env bash
# Render the offscreen screenshots in a Linux container.
#
# Usage:
#   mise run screens            # render and compare (minimal is a smoke check)
#   mise run screens -- update  # approve changed baselines (standard/full)
#
# `CI=1` is set inside the container: standard/full compare against the
# approved Linux baselines under `crates/app/tests/screens/linux/`, write
# `target/screens/<name>.diff.png` and fail when a screen changed, and only
# rewrite baselines in `update` mode (`GPUI_STACK_SHOTS=update`). Review every
# changed PNG by hand before committing it. A bare `cargo nextest` run outside
# CI only saves renders.
#
# Needs Docker (OrbStack or Docker Desktop). The container runs on the host
# architecture (native arm64 on Apple silicon; never `--platform` emulation).
# The image is defined in tools/screens/Dockerfile and pins Rust and
# cargo-nextest through mise.toml's `[tools]` table.
#
# Environment:
#   SCREENS_IMAGE         image tag (default: gpui-screens)
#   SCREENS_CARGO_VOLUME  named volume for the cargo registry (default:
#                         gpui-screens-cargo)
#
# On platforms other than macOS and Linux (for example Git Bash on Windows)
# it prints a skip reason and exits 0 before any Docker command runs.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

shots=""
case "${1:-}" in
  "") ;;
  update) shots="update" ;;
  *)
    echo "usage: $0 [update]" >&2
    exit 2
    ;;
esac

platform="$(uname -s)"
case "$platform" in
  Darwin|Linux) ;;
  *)
    echo "screens: skipped: unsupported platform $platform; screenshots render in a Linux container on Linux or macOS"
    exit 0
    ;;
esac

if ! command -v docker >/dev/null 2>&1; then
  echo "error: docker is required for 'mise run screens' (OrbStack or Docker Desktop)" >&2
  exit 1
fi

arch="$(uname -m)"
image="${SCREENS_IMAGE:-gpui-screens}"

# The build context only carries the [tools] table of mise.toml: editing other
# sections or source files does not invalidate the apt/toolchain layers.
ctx="$root/target/screens-image"
mkdir -p "$ctx"
awk '/^\[/{p=($0=="[tools]")} p' mise.toml >"$ctx/mise.toml"

echo "== building $image (linux/$arch, native) =="
docker build --tag "$image" --file tools/screens/Dockerfile "$ctx"

app_pkg="$(sed -nE 's/^name = "([^"]+)"$/\1/p' crates/app/Cargo.toml | head -n 1)"
if [ -z "$app_pkg" ]; then
  echo "error: could not read the app package name from crates/app/Cargo.toml" >&2
  exit 1
fi

host_uid="$(id -u)"
host_gid="$(id -g)"
# The container runs as root. Give the outputs and build cache back to the host
# user before exiting, whether the test passed or failed. The test writes
# target/screens relative to the repository root, not to CARGO_TARGET_DIR.
own="chown -R $host_uid:$host_gid /src/target/screens /src/target/linux-$arch /src/crates/app/tests/screens 2>/dev/null || true"

run_args=(
  --rm
  -v "$root":/src
  -w /src
  -v "${SCREENS_CARGO_VOLUME:-gpui-screens-cargo}:/root/.cargo/registry"
  -e "CARGO_TARGET_DIR=/src/target/linux-$arch"
  -e CARGO_INCREMENTAL=0
  -e CI=1
  -e MISE_IGNORED_CONFIG_PATHS=/src/mise.local.toml
)
if [ -n "$shots" ]; then
  echo "== approval mode: GPUI_STACK_SHOTS=$shots =="
  run_args+=(-e "GPUI_STACK_SHOTS=$shots")
fi

# `mise trust` makes the mounted mise.toml usable; `mise exec` runs the same
# Rust and cargo-nextest versions pinned for local runs and CI.
docker run "${run_args[@]}" "$image" \
  bash -euc "trap '$own' EXIT; mise trust -q && mise exec -- cargo nextest run -p '$app_pkg' --test screens --locked"
