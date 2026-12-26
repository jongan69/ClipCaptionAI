#!/usr/bin/env bash
set -euo pipefail

usage() {
  printf '%s\n' 'Usage: package-native-macos.sh OUTPUT_DIR MEDIA_TOOLS_DIR [PREBUILT_BINARY]' \
    'MEDIA_TOOLS_DIR must contain bin/ffmpeg, bin/ffprobe, bin/ffplay, LICENSE, and README.txt.' \
    'Set CCA_MAC_WHISPER_DIR to include a standalone bin/whisper-cli and its LICENSE.' \
    'Set CCA_MAC_SIGN_IDENTITY to a Developer ID Application identity for signing.' \
    'Optionally set CCA_MAC_NOTARY_PROFILE to a stored notarytool keychain profile.'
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

identity=${CCA_MAC_SIGN_IDENTITY:--}
notary_profile=${CCA_MAC_NOTARY_PROFILE:-}
if [[ -n "$notary_profile" && "$identity" == - ]]; then
  printf '%s\n' 'Notarization requires a Developer ID Application signing identity.' >&2
  exit 2
fi

repo=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
tools=$(cd -- "$2" && pwd)
whisper=${CCA_MAC_WHISPER_DIR:-}
if [[ -n "$whisper" ]]; then
  whisper=$(cd -- "$whisper" && pwd)
  [[ -s "$whisper/LICENSE" ]] || { printf 'Missing Whisper license: %s\n' "$whisper/LICENSE" >&2; exit 1; }
fi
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

executables=("$binary" "$tools/bin/ffmpeg" "$tools/bin/ffprobe" "$tools/bin/ffplay")
if [[ -n "$whisper" ]]; then
  executables+=("$whisper/bin/whisper-cli")
fi
for input in "${executables[@]}"; do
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
attached=false
mountpoint="$stage/mounted"
cleanup() {
  if [[ "$attached" == true ]] && ! hdiutil detach "$mountpoint" >&2; then
    printf 'Could not detach the test image. Stage retained at %s\n' "$stage" >&2
    return
  fi
  if [[ "$published" == false ]]; then
    rm -rf -- "$stage"
  fi
}
trap cleanup EXIT

image_root="$stage/image"
app="$image_root/ClipCaptionAI.app"
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
mkdir -p "$bin/bin" "$resources/third-party/ffmpeg"
install -m 755 "$binary" "$bin/clipcaptionai-native"
for tool in ffmpeg ffprobe ffplay; do
  install -m 755 "$tools/bin/$tool" "$bin/bin/$tool"
done
if [[ -n "$whisper" ]]; then
  mkdir -p "$resources/third-party/whisper.cpp"
  install -m 755 "$whisper/bin/whisper-cli" "$bin/whisper-cli"
  install -m 644 "$whisper/LICENSE" "$resources/third-party/whisper.cpp/LICENSE"
fi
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

sign_options=(--timestamp=none)
if [[ "$identity" != - ]]; then
  sign_options=(--timestamp --options runtime)
fi
for item in "$bin/bin/ffmpeg" "$bin/bin/ffprobe" "$bin/bin/ffplay"; do
  codesign --force --sign "$identity" "${sign_options[@]}" "$item"
done
if [[ -n "$whisper" ]]; then
  codesign --force --sign "$identity" "${sign_options[@]}" "$bin/whisper-cli"
fi
codesign --force --sign "$identity" "${sign_options[@]}" "$app"
codesign --verify --deep --strict "$app"

archive="ClipCaptionAI-native-macos-$arch.zip"
dmg="ClipCaptionAI-native-macos-$arch.dmg"
ln -s /Applications "$image_root/Applications"
hdiutil create -quiet -volname ClipCaptionAI -srcfolder "$image_root" -format UDZO "$stage/$dmg"
if [[ "$identity" != - ]]; then
  codesign --force --sign "$identity" --timestamp --identifier ai.clipcaption.native.dmg "$stage/$dmg"
  codesign --verify "$stage/$dmg"
fi
if [[ -n "$notary_profile" ]]; then
  xcrun notarytool submit "$stage/$dmg" --keychain-profile "$notary_profile" --wait
  xcrun stapler staple "$stage/$dmg"
  xcrun stapler validate "$stage/$dmg"
fi

# Copy the app from the read-only image as a user would, then eject it.
mkdir "$mountpoint"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mountpoint" "$stage/$dmg"
attached=true
install_root="$stage/Test Applications"
installed_app="$install_root/ClipCaptionAI.app"
mkdir "$install_root"
ditto "$mountpoint/ClipCaptionAI.app" "$installed_app"
hdiutil detach "$mountpoint"
attached=false

# Qualify the relocated app with no system media tools or mounted image.
codesign --verify --deep --strict "$installed_app"
installed_bin="$installed_app/Contents/MacOS"
env PATH= "$installed_bin/clipcaptionai-native" --doctor
env PATH= "$installed_bin/bin/ffplay" -version >/dev/null
if [[ -n "$whisper" ]]; then
  env PATH= "$installed_bin/whisper-cli" --help >/dev/null 2>&1
fi
env PATH= "$installed_bin/clipcaptionai-native" --demo "$stage/qualification"
test -s "$stage/qualification/selects/selects.json"

# Keep a ZIP for local qualification and a disk image for the installer flow.
ditto -c -k --keepParent "$app" "$stage/$archive"
(cd "$stage" && shasum -a 256 "$dmg" "$archive" > SHA256SUMS.txt)
rmdir "$mountpoint"
rm -rf -- "$image_root" "$install_root" "$stage/qualification"
mv -- "$stage" "$candidate"
published=true
printf 'macOS candidate: %s\n' "$candidate/$dmg"
