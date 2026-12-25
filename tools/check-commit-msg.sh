#!/usr/bin/env bash
# Validates a commit message file against Conventional Commits.
#
# Usage: tools/check-commit-msg.sh <commit-message-file>
#
# Accepted subject (first line):
#   <type>(<optional scope>): <description>
# where type is feat, fix, docs, style, refactor, perf, test, build, ci,
# chore, revert or merge, with an optional `!` before `:` marking a breaking
# change. Only the first line is checked; Git's comment lines are ignored.
set -euo pipefail

if [ "$#" -lt 1 ]; then
  echo "usage: $0 <commit-message-file>" >&2
  exit 2
fi

subject="$(sed -n '1p' "$1")"
pattern='^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert|merge)(\([a-z0-9._/-]+\))?!?: .+'

if printf '%s\n' "$subject" | grep -Eq "$pattern"; then
  exit 0
fi

{
  echo "commit message does not follow Conventional Commits:"
  echo "  $subject"
  echo "expected: <type>(<optional scope>): <description>"
  echo "types: feat, fix, docs, style, refactor, perf, test, build, ci, chore, revert, merge"
} >&2
exit 1
