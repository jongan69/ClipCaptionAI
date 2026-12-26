#!/usr/bin/env bash
set -euo pipefail

usage() {
  printf '%s\n' 'Usage: package-native-macos.sh OUTPUT_DIR MEDIA_TOOLS_DIR [PREBUILT_BINARY]' \
    'MEDIA_TOOLS_DIR must contain bin/ffmpeg, bin/ffprobe, bin/ffplay, LICENSE, and README.txt.' \
    'Set CCA_MAC_SIGN_IDENTITY to a Developer ID Application identity for a signed candidate.'
}
if [[ ${1:-} == --help ]]; then
  usage
  exit 0
fi
if [[ $# -lt 2 || $# -gt 3 ]]; then
  usage >&2
  exit 2
fi
if [[ $(uname -s) != Darwin ]]; then
  printf '%s\n' 'Build this package on macOS.' >&2
  exit 1
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
tools=$(cd -- "$2" && pwd)
arch=$(uname -m)
case "$arch" in
  arm64) target=aarch64-apple-darwin ;;
  x86_64) target=x86_64-apple-darwin ;;
  *) printf 'Unsupported macOS build architecture: %s\n' "$arch" >&2; exit 1 ;;
esac

if [[ $# == 3 ]]; then
  binary=$3
else
  build_dir="${XDG_CACHE_HOME:-$HOME/Library/Caches}/ClipCaptionAI/build"
  cargo build --locked --release --target "$target" \
    --manifest-path "$repo/rust/native-desktop/Cargo.toml" --target-dir "$build_dir"
  binary="$build_dir/$target/release/clipcaptionai-native"
fi

for input in "$binary" "$tools/bin/ffmpeg" "$tools/bin/ffprobe" "$tools/bin/ffplay"; do
  [[ -f "$input" ]] || { printf 'Missing executable: %s\n' "$input" >&2; exit 1; }
  lipo -verify_arch "$arch" "$input"
  # With no bundled dylibs, every load dependency must come from macOS.
  if ! otool -L "$input" | awk '
      /compatibility version/ && $1 !~ /^\/usr\/lib\// && $1 !~ /^\/System\/Library\// {
        print "External library dependency: " $1 > "/dev/stderr"
        invalid = 1
      }
      END { exit invalid }
    '; then
    printf 'Choose a standalone build for %s.\n' "$input" >&2
    exit 1
  fi
done
for notice in "$tools/LICENSE" "$tools/README.txt"; do
  [[ -s "$notice" ]] || { printf 'Missing notice: %s\n' "$notice" >&2; exit 1; }
done

mkdir -p -- "$1"
output=$(cd -- "$1" && pwd)
stage=$(mktemp -d "$output/.building.XXXXXXXX")
stem=${stage##*/}
candidate="$output/macos-$arch-${stem#.building.}"
published=false
trap 'if [[ "$published" == false ]]; then rm -rf -- "$stage"; fi' EXIT

app="$stage/ClipCaptionAI.app"
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
mkdir -p "$bin/bin" "$resources/third-party/ffmpeg"
install -m 755 "$binary" "$bin/clipcaptionai-native"
for tool in ffmpeg ffprobe ffplay; do
  install -m 755 "$tools/bin/$tool" "$bin/bin/$tool"
done
install -m 644 "$tools/LICENSE" "$tools/README.txt" "$resources/third-party/ffmpeg"
install -m 644 "$repo/LICENSE" "$repo/rust/native-desktop/Cargo.lock" \
  "$repo/docs/NATIVE-DESKTOP-QUICKSTART.md" "$repo/docs/NATIVE-LONG-RECORDING-WORKBENCH.md" "$resources"

cat >"$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>ai.clipcaption.native</string>
  <key>CFBundleName</key><string>ClipCaptionAI</string>
  <key>CFBundleExecutable</key><string>clipcaptionai-native</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

identity=${CCA_MAC_SIGN_IDENTITY:--}
sign_options=(--timestamp=none)
if [[ "$identity" != - ]]; then
  sign_options=(--timestamp --options runtime)
fi
for item in "$bin/bin/ffmpeg" "$bin/bin/ffprobe" "$bin/bin/ffplay" "$app"; do
  codesign --force --sign "$identity" "${sign_options[@]}" "$item"
done
codesign --verify --deep --strict "$app"

# Check the bundled media engines with PATH intentionally empty.
env PATH= "$bin/clipcaptionai-native" --doctor
env PATH= "$bin/bin/ffplay" -version >/dev/null
archive="ClipCaptionAI-native-macos-$arch.zip"
ditto -c -k --keepParent "$app" "$stage/$archive"
(cd "$stage" && shasum -a 256 "$archive" > SHA256SUMS.txt)
mv -- "$stage" "$candidate"
published=true
printf 'macOS candidate: %s\n' "$candidate/$archive"
