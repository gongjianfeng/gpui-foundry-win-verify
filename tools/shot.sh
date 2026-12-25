#!/usr/bin/env bash
# Render deterministic PNG previews through `gpui_kit::driver` and the real
# app process (debug build, main thread).
#
# Usage:
#   mise run shot                           # main (plus palette and settings on standard/full)
#   mise run shot -- main                   # one screen: main
#   mise run shot -- main palette settings  # selected screens
#
# Output goes to target/shots/<name>.png (not committed). The app runs with a
# seeded temporary APP_DATA_DIR, so previews are repeatable and never touch
# your notes or settings.
#
# This is a local visual preview for people and coding agents. It is NOT a
# pixel baseline: images come from the host renderer (Metal on macOS), while
# `mise run screens` compares approved Linux baselines (standard/full). A
# driver preview never replaces approval.
#
# Skips with exit code 0 when `CI` is set or no desktop session is available.
# Set DRIVER_HEADLESS=1 to force the skip path.
#
# Environment:
#   SHOT_TIMEOUT       seconds before a stuck app is killed (default 90)
#   DRIVER_KEEP_DATA=1 keep the seeded data directory for inspection
#   DRIVER_HEADLESS=1  behave as if no desktop session is available
set -euo pipefail

# shellcheck source=tools/driver-common.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/driver-common.sh"
cd "$DRIVER_ROOT"

if reason="$(driver_skip_reason)"; then
  echo "shot: skipped: $reason"
  exit 0
fi

allowed="main"
#
allowed="main, palette, settings"
#
names=("$@")
if [ "${#names[@]}" -eq 0 ]; then
  names=(main)
#
  names=(main palette settings)
#
fi

for name in "${names[@]}"; do
  case "$name" in
    main) ;;
#
    palette|settings) ;;
#
    *)
      echo "shot: unknown screen '$name' (expected: $allowed)" >&2
      exit 2
      ;;
  esac
done

driver_build
driver_prepare_data
driver_env

out_dir="$DRIVER_ROOT/target/shots"
mkdir -p "$out_dir"

cmds=("windows")
for name in "${names[@]}"; do
  case "$name" in
    main)
      cmds+=("frame 8" "screenshot '$out_dir/main.png'")
      ;;
#
    palette)
      cmds+=(
        "key secondary-shift-p" "frame 8"
        "screenshot '$out_dir/palette.png'"
        "key escape" "frame 8"
      )
      ;;
    settings)
      cmds+=(
        "key secondary-," "frame 8"
        "screenshot '$out_dir/settings.png'"
        "key escape" "frame 8"
      )
      ;;
#
  esac
done
cmds+=("quit")

stdout_log="$(mktemp "${TMPDIR:-/tmp}/gpui-shot-out.XXXXXX")"
stderr_log="$(mktemp "${TMPDIR:-/tmp}/gpui-shot-err.XXXXXX")"
cleanup_logs() { rm -f "$stdout_log" "$stderr_log"; }
trap 'driver_cleanup; cleanup_logs' EXIT

timeout="${SHOT_TIMEOUT:-90}"
max_ticks=$((timeout * 5))
ticks=0
printf '%s\n' "${cmds[@]}" | "$DRIVER_BIN_PATH" >"$stdout_log" 2>"$stderr_log" &
app_pid=$!
while kill -0 "$app_pid" 2>/dev/null; do
  if [ "$ticks" -ge "$max_ticks" ]; then
    kill -KILL "$app_pid" 2>/dev/null || true
    wait "$app_pid" 2>/dev/null || true
    echo "shot: timed out after ${timeout}s waiting for the app to finish" >&2
    [ -s "$stderr_log" ] && tail -n 20 "$stderr_log" >&2
    exit 1
  fi
  sleep 0.2
  ticks=$((ticks + 1))
done
status=0
wait "$app_pid" || status=$?

if [ "$status" -ne 0 ]; then
  echo "shot: the app exited with status $status" >&2
  [ -s "$stderr_log" ] && tail -n 20 "$stderr_log" >&2
  exit 1
fi
if grep -q '^{"ok":false' "$stdout_log"; then
  echo "shot: the driver reported a failed command" >&2
  cat "$stdout_log" >&2
  exit 1
fi
replies="$(grep -c '^{' "$stdout_log" || true)"
if [ "$replies" -ne "${#cmds[@]}" ]; then
  echo "shot: expected ${#cmds[@]} driver replies, got $replies" >&2
  cat "$stdout_log" >&2
  [ -s "$stderr_log" ] && tail -n 20 "$stderr_log" >&2
  exit 1
fi

index=0
for name in "${names[@]}"; do
  index=$((index + 1))
  file="$out_dir/$name.png"
  if [ ! -s "$file" ]; then
    echo "shot: $file was not written" >&2
    [ -s "$stderr_log" ] && tail -n 20 "$stderr_log" >&2
    exit 1
  fi
  reply="$(grep -E '"width":[0-9]+,"height":[0-9]+' "$stdout_log" | sed -n "${index}p")"
  dims="$(printf '%s' "$reply" | sed -nE 's/.*"width":([0-9]+),"height":([0-9]+).*/\1x\2/p')"
  bytes="$(wc -c <"$file" | tr -d ' ')"
  echo "wrote target/shots/$name.png (${dims:-unknown}, ${bytes} bytes)"
done
