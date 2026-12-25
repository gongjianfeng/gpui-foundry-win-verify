#!/usr/bin/env bash
# Shared helpers for tools/shot.sh and tools/perf.sh (sourced, never run).
#
# Locates the app package and binary, builds it with the `driver` cargo
# feature, and prepares a seeded temporary data directory so previews never
# read or write the user's notes and settings.

DRIVER_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

driver_fail() {
  echo "error: $*" >&2
  exit 1
}

# Reads the app package name and its binary name from crates/app/Cargo.toml.
driver_names() {
  local manifest="$DRIVER_ROOT/crates/app/Cargo.toml"
  DRIVER_APP_PKG="$(awk '
    /^\[package\]/ { section = "package"; next }
    /^\[/ { section = "" }
    section == "package" && /^name = "/ { gsub(/^name = "|"$/, ""); print; exit }
  ' "$manifest")"
  DRIVER_BIN="$(awk '
    /^\[\[bin\]\]/ { section = "bin"; next }
    /^\[/ { section = "" }
    section == "bin" && /^name = "/ { gsub(/^name = "|"$/, ""); print; exit }
  ' "$manifest")"
  [ -n "$DRIVER_APP_PKG" ] || driver_fail "could not read the package name from $manifest"
  [ -n "$DRIVER_BIN" ] || driver_fail "could not read the binary name from $manifest"
}

# Prints a skip reason and returns 0 when a driver preview cannot run (CI or
# no desktop session); returns 1 when it can run. Call as:
#   if reason="$(driver_skip_reason)"; then echo "shot: skipped: $reason"; exit 0; fi
driver_skip_reason() {
  if [ -n "${CI+x}" ]; then
    echo "CI is set; driver previews only run in a local desktop session"
    return 0
  fi
  if [ "${DRIVER_HEADLESS:-0}" = "1" ]; then
    echo "no desktop session (DRIVER_HEADLESS=1)"
    return 0
  fi
  case "$(uname -s)" in
    Darwin)
      if ! launchctl print "gui/$(id -u)" >/dev/null 2>&1; then
        echo "no macOS desktop session (gui/$(id -u) is not available)"
        return 0
      fi
      ;;
    Linux)
      if [ -z "${DISPLAY:-}" ] && [ -z "${WAYLAND_DISPLAY:-}" ]; then
        echo "no desktop session (DISPLAY and WAYLAND_DISPLAY are unset)"
        return 0
      fi
      ;;
    *)
      echo "unsupported platform $(uname -s) for gpui_kit::driver previews"
      return 0
      ;;
  esac
  return 1
}

# Builds the app binary with `--features driver` and sets DRIVER_BIN_PATH.
# Compiler diagnostics stay on stderr; the executable path comes from Cargo's
# JSON messages, so CARGO_TARGET_DIR and custom target paths work.
driver_build() {
  driver_names
  local messages
  messages="$(mktemp "${TMPDIR:-/tmp}/gpui-driver-build.XXXXXX")"
  cd "$DRIVER_ROOT"
  if ! cargo build --locked -p "$DRIVER_APP_PKG" --features driver \
      --bin "$DRIVER_BIN" --message-format=json-render-diagnostics >"$messages"; then
    rm -f "$messages"
    driver_fail "building $DRIVER_BIN with the driver feature failed"
  fi
  DRIVER_BIN_PATH="$(sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' "$messages" | tail -n 1)"
  rm -f "$messages"
  if [ -z "$DRIVER_BIN_PATH" ] || [ ! -x "$DRIVER_BIN_PATH" ]; then
    driver_fail "could not locate the built $DRIVER_BIN binary"
  fi
}

# Creates a temporary data directory (removed by driver_cleanup unless
# DRIVER_KEEP_DATA=1) and seeds it with deterministic sample data.
driver_prepare_data() {
  DRIVER_DATA_DIR="$(mktemp -d "${TMPDIR:-/tmp}/gpui-driver-data.XXXXXX")"
  driver_seed_data
}

# Removes the temporary data directory unless DRIVER_KEEP_DATA=1.
driver_cleanup() {
  if [ -z "${DRIVER_DATA_DIR:-}" ]; then
    return 0
  fi
  if [ "${DRIVER_KEEP_DATA:-0}" = "1" ]; then
    echo "keeping seeded data directory: $DRIVER_DATA_DIR"
  else
    rm -rf "$DRIVER_DATA_DIR"
  fi
}

# Writes deterministic sample notes and settings into DRIVER_DATA_DIR. Safe to
# call between runs to reset the app state.
driver_seed_data() {
  rm -f "$DRIVER_DATA_DIR/notes.json" "$DRIVER_DATA_DIR/settings.json" \
    "$DRIVER_DATA_DIR/prefs.json" "$DRIVER_DATA_DIR/instance.sock"
  cat >"$DRIVER_DATA_DIR/notes.json" <<'JSON'
{
  "version": 1,
  "notes": [
    {
      "id": 1,
      "title": "Welcome",
      "body": "A small notes app built with gpui-kit. Edit me, or create a new note.",
      "updated_at": 1700000000
    },
    {
      "id": 2,
      "title": "Groceries",
      "body": "Milk, eggs, bread",
      "updated_at": 1700000100
    }
  ]
}
JSON
  printf '{"theme":"light"}\n' >"$DRIVER_DATA_DIR/settings.json"
}

# Exports the environment shared by every driven app process: isolated data
# directory and single-instance socket, the driver stdin protocol and a fixed
# logical window size.
driver_env() {
  export APP_DATA_DIR="$DRIVER_DATA_DIR"
  export APP_INSTANCE_SOCKET="$DRIVER_DATA_DIR/instance.sock"
  export GPUI_KIT_DRIVER=stdin
  export GPUI_KIT_DRIVER_SIZE=960x640
}
