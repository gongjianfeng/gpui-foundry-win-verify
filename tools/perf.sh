#!/usr/bin/env bash
# Measure startup and action latency through `gpui_kit::driver`.
#
# Usage:
#   mise run perf
#
# Each run launches the real debug app with a seeded temporary APP_DATA_DIR and
# talks the driver's stdin protocol on one connection:
#   startup_ms     process start -> first `windows` reply (window ready)
#   key_ms         `key secondary-n` (New Note shortcut) -> reply
#   click_ms       `click id:new-note` (button) -> reply
#   screenshot_ms  `screenshot` (render + PNG encode) -> reply
# Replies wait for one settled frame, so action numbers measure dispatch plus
# repaint latency, not raw input handling.
#
# The report is printed and written to target/perf/baseline.txt (not
# committed); raw per-sample lines stay in target/perf/runs.tsv. Skips with
# exit code 0 when `CI` is set or no desktop session is available.
#
# Environment:
#   PERF_RUNS         number of app launches (default 5)
#   PERF_ACTIONS      key+click pairs per launch (default 5)
#   PERF_TIMEOUT      seconds per launch before it is killed (default 60)
#   DRIVER_KEEP_DATA=1 keep the seeded data directory for inspection
#   DRIVER_HEADLESS=1  behave as if no desktop session is available
set -euo pipefail

# shellcheck source=tools/driver-common.sh
source "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/driver-common.sh"
cd "$DRIVER_ROOT"

if reason="$(driver_skip_reason)"; then
  echo "perf: skipped: $reason"
  exit 0
fi

runs="${PERF_RUNS:-5}"
actions="${PERF_ACTIONS:-5}"
timeout="${PERF_TIMEOUT:-60}"
for pair in "PERF_RUNS=$runs" "PERF_ACTIONS=$actions" "PERF_TIMEOUT=$timeout"; do
  name="${pair%%=*}"
  value="${pair#*=}"
  case "$value" in
    ''|*[!0-9]*|0)
      echo "perf: $name must be a positive integer (got '$value')" >&2
      exit 2
      ;;
  esac
done

driver_build
driver_prepare_data
driver_env

out_dir="$DRIVER_ROOT/target/perf"
mkdir -p "$out_dir"
raw="$out_dir/runs.tsv"
: >"$raw"
shot_path="$DRIVER_DATA_DIR/perf.png"

for run in $(seq 1 "$runs"); do
  driver_seed_data
  if ! perl - "$DRIVER_BIN_PATH" "$actions" "$shot_path" "$timeout" >>"$raw" <<'PERL'
use strict;
use warnings;
use IO::Handle;
use IPC::Open2 qw(open2);
use Time::HiRes qw(time);

my ($bin, $actions, $shot_path, $timeout) = @ARGV;
$actions = int($actions);
$timeout = int($timeout);

my $pid;
$SIG{ALRM} = sub {
  kill 'KILL', $pid if $pid;
  die "timed out after ${timeout}s\n";
};
END {
  if ($pid) {
    kill 'TERM', $pid;
    waitpid($pid, 0);
  }
}

alarm($timeout);
my ($out, $in);
my $start = time;
$pid = open2($out, $in, $bin);
$in->autoflush(1);

sub read_reply {
  my ($what) = @_;
  my $line = <$out>;
  die "no reply to `$what` (did the window open?)\n" unless defined $line;
  if ($line !~ /^\{"ok":true/) {
    chomp $line;
    die "`$what` failed: $line\n";
  }
  return $line;
}

print $in "windows\n";
read_reply('windows');
printf "startup_ms %.1f\n", (time - $start) * 1000;

for (1 .. $actions) {
  my $t = time;
  print $in "key secondary-n\n";
  read_reply('key secondary-n');
  printf "key_ms %.1f\n", (time - $t) * 1000;

  $t = time;
  print $in "click id:new-note\n";
  read_reply('click id:new-note');
  printf "click_ms %.1f\n", (time - $t) * 1000;
}

my $t = time;
print $in "screenshot '$shot_path'\n";
read_reply('screenshot');
printf "screenshot_ms %.1f\n", (time - $t) * 1000;

print $in "quit\n";
read_reply('quit');
close $in;
close $out;
waitpid($pid, 0);
my $status = $?;
$pid = 0;
alarm(0);
die "app exited with " . ($status >> 8) . "\n" if $status != 0;
PERL
  then
    echo "perf: run $run failed" >&2
    exit 1
  fi
done

report="$out_dir/baseline.txt"
metrics=(startup_ms key_ms click_ms screenshot_ms)
{
  echo "perf baseline (driver, $runs run(s) x $actions key+click pair(s))"
  echo
  for metric in "${metrics[@]}"; do
    stats="$(grep "^$metric " "$raw" | awk '{print $2}' | sort -n | awk '
      { values[NR] = $1 }
      END {
        if (NR == 0) { print "n=0"; exit }
        median = (NR % 2) ? values[(NR + 1) / 2] : (values[NR / 2] + values[NR / 2 + 1]) / 2;
        printf "median %8.1f  min %8.1f  max %8.1f  n=%d", median, values[1], values[NR], NR
      }')"
    printf '%-14s %s\n' "$metric" "$stats"
  done
} | tee "$report"
echo "report: target/perf/baseline.txt"
