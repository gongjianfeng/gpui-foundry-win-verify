#!/usr/bin/env bash
# Build the macOS `.app` bundle and zip for a release.
#
# Usage:
#   tools/bundle/macos-release.sh [--version VERSION] [--binary PATH] [--output DIR]
#
# Defaults: VERSION from Cargo.toml `[workspace.package]`, the binary built
# with `cargo build --release --locked`, output in `dist/macos/`. Pass
# `--binary` to skip the build (useful for local checks), and `--output` to
# write somewhere else.
#
# Outputs:
#   <out>/<binary>.app/Contents/{Info.plist,MacOS/<binary>,Resources/}
#   <out>/<binary>-<version>-<arch>-apple-darwin.app.zip
#   <out>/<binary>-<version>-<arch>-apple-darwin.app.zip.sha256
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: tools/bundle/macos-release.sh [--version VERSION] [--binary PATH] [--output DIR]

Builds <out>/<binary>.app and <out>/<binary>-<version>-<arch>-apple-darwin.app.zip
plus its .sha256. Defaults: version from Cargo.toml, binary from
`cargo build --release --locked`, output `dist/macos/`. `--binary` skips the
build; `--output` changes the output directory.
EOF
}

version=""
binary=""
out_dir=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      [ "$#" -ge 2 ] || { echo "error: --version needs a value" >&2; exit 2; }
      version="$2"
      shift 2
      ;;
    --binary)
      [ "$#" -ge 2 ] || { echo "error: --binary needs a value" >&2; exit 2; }
      binary="$2"
      shift 2
      ;;
    --output)
      [ "$#" -ge 2 ] || { echo "error: --output needs a value" >&2; exit 2; }
      out_dir="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

app_manifest="crates/app/Cargo.toml"
core_lib="crates/core/src/lib.rs"
if [ ! -f "$app_manifest" ]; then
  echo "error: cannot find $app_manifest; run from the generated project" >&2
  exit 1
fi

pkg_name="$(sed -nE 's/^name = "([^"]+)"$/\1/p' "$app_manifest" | head -n 1)"
bin_name="$(awk '
  /^\[\[bin\]\]/ { in_bin = 1; next }
  /^\[/ { in_bin = 0 }
  in_bin && /^name = "/ { gsub(/^name = "|"$/, ""); print; exit }
' "$app_manifest")"
app_id="$(sed -nE 's/^pub const APP_ID: &str = "([^"]+)";$/\1/p' "$core_lib" | head -n 1)"
if [ -z "$pkg_name" ] || [ -z "$bin_name" ]; then
  echo "error: cannot read the app package and binary names from $app_manifest" >&2
  exit 1
fi
if [ -z "$app_id" ]; then
  echo "error: cannot read APP_ID from $core_lib" >&2
  exit 1
fi

if [ -z "$version" ]; then
  version="$(awk '
    /^\[workspace\.package\]/ { in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^version = "/ { gsub(/^version = "|"$/, ""); print; exit }
  ' Cargo.toml)"
fi
if [ -z "$version" ]; then
  echo "error: cannot determine the version; pass --version" >&2
  exit 1
fi

if [ -z "$binary" ]; then
  cargo build --release --locked -p "$pkg_name"
  binary="${CARGO_TARGET_DIR:-target}/release/$bin_name"
fi
if [ ! -f "$binary" ]; then
  echo "error: binary not found: $binary" >&2
  exit 1
fi
if [ ! -x "$binary" ]; then
  echo "error: binary is not executable: $binary" >&2
  exit 1
fi

case "$(uname -m)" in
  arm64|aarch64) arch="aarch64" ;;
  x86_64) arch="x86_64" ;;
  *) arch="$(uname -m)" ;;
esac

out_dir="${out_dir:-dist/macos}"
case "$out_dir" in
  ""|"/"|"."|"..")
    echo "error: refusing unsafe output directory: '$out_dir'" >&2
    exit 2
    ;;
esac

app_name="${bin_name}.app"
app_dir="$out_dir/$app_name"
zip_name="${bin_name}-${version}-${arch}-apple-darwin.app.zip"

rm -rf "$out_dir"
mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
cp "$binary" "$app_dir/Contents/MacOS/$bin_name"
chmod +x "$app_dir/Contents/MacOS/$bin_name"

cat > "$app_dir/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>${bin_name}</string>
  <key>CFBundleExecutable</key>
  <string>${bin_name}</string>
  <key>CFBundleIdentifier</key>
  <string>${app_id}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${bin_name}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${version}</string>
  <key>CFBundleVersion</key>
  <string>${version}</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

if command -v plutil >/dev/null 2>&1; then
  plutil -lint "$app_dir/Contents/Info.plist"
fi

(
  cd "$out_dir"
  rm -f "$zip_name" "$zip_name.sha256"
  zip -qry "$zip_name" "$app_name"
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$zip_name" > "$zip_name.sha256"
  else
    sha256sum "$zip_name" > "$zip_name.sha256"
  fi
)

echo "built $out_dir/$app_name"
echo "zipped $out_dir/$zip_name"
echo "sha256 $out_dir/$zip_name.sha256"
