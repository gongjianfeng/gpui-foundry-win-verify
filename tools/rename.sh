#!/usr/bin/env bash
# One-time project rename: updates package names, the binary name, APP_ID,
# documentation paths and Cargo.lock entries. Template placeholders are already
# rendered by cargo-generate; this script is for renaming the generated project
# later.
#
# Usage: tools/rename.sh <new-name>
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 <new-name> (e.g. $0 acme-notes)" >&2
  exit 2
fi

new_name="$1"
if ! printf '%s\n' "$new_name" | grep -Eq '^[a-z][a-z0-9]*(-[a-z0-9]+)*$'; then
  echo "error: '$new_name' must be kebab-case (lowercase letters, digits, single hyphens)" >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
core_manifest="$root/crates/core/Cargo.toml"
if [ ! -f "$core_manifest" ]; then
  echo "error: cannot find $core_manifest; run from the generated project" >&2
  exit 1
fi

old_name="$(sed -nE 's/^name = "([a-z0-9-]+)-core"$/\1/p' "$core_manifest" | head -n 1)"
if [ -z "$old_name" ]; then
  echo "error: cannot determine the current project name from $core_manifest" >&2
  exit 1
fi

if [ "$old_name" = "$new_name" ]; then
  echo "already named '$new_name'; nothing to do"
  exit 0
fi

# Only well-known tokens and documented paths are rewritten, never a bare old
# name: a short name such as "app" or "notes" must not rewrite unrelated prose.
export OLD="$old_name" NEW="$new_name"
find "$root" \
  \( -path "$root/.git" -o -path "$root/target" \) -prune -o \
  -type f \( -name '*.rs' -o -name '*.toml' -o -name '*.md' -o -name '*.yml' \
             -o -name '*.json' -o -name '*.sh' -o -name 'Cargo.lock' \) -print0 |
  xargs -0 perl -pi -e '
    s/\Q$ENV{OLD}\E-(core|app)\b/$ENV{NEW}-$1/g;
    s/(Application Support\/)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/(XDG_DATA_HOME\/)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/(XDG_RUNTIME_DIR\/)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/(\.local\/share\/)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/(%APPDATA%\\)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/(https:\/\/github\.com\/OWNER\/)\Q$ENV{OLD}\E(?![\w-])/$1$ENV{NEW}/g;
    s/^# \Q$ENV{OLD}\E\b/# $ENV{NEW}/;
    s/^name = "\Q$ENV{OLD}\E"$/name = "$ENV{NEW}"/;
    s/(pub const APP_ID: &str = ")\Q$ENV{OLD}\E(";)/$1$ENV{NEW}$2/;
    s/^(\s*"component": ")\Q$ENV{OLD}\E(")/$1$ENV{NEW}$2/;
    s/(Desktop (?:application|shell) for )\Q$ENV{OLD}\E\b/$1$ENV{NEW}/;
    s/^\Q$ENV{OLD}\E is a two-crate/$ENV{NEW} is a two-crate/;
    s/(`)\Q$ENV{OLD}\E(` placeholders are rendered)/$1$ENV{NEW}$2/;
    s/(Headless domain core for )\Q$ENV{OLD}\E\b/$1$ENV{NEW}/;
  '

echo "renamed '$old_name' -> '$new_name'"
echo "next: run 'mise run check' and update any repository URLs in the docs."
