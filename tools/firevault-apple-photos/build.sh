#!/bin/sh
# Build the local prototype only. Ad-hoc signing is not a distribution signature.
set -eu
if [ "$#" -ne 1 ]; then
    printf 'Usage: %s /absolute/path/to/new/FireVault Photos Pilot.app\n' "$0" >&2
    exit 2
fi
case "$1" in
    /*.app) ;;
    *) printf 'Choose an absolute, new .app destination.\n' >&2; exit 2 ;;
esac
output=$1
[ ! -e "$output" ] && [ ! -L "$output" ] || { printf 'Refusing to overwrite an existing app.\n' >&2; exit 1; }
parent=$(dirname "$output")
[ -d "$parent" ] || { printf 'Create the destination parent first.\n' >&2; exit 1; }
source_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
staging=$(mktemp -d "${TMPDIR:-/tmp}/firevault-apple-photos.XXXXXX")
trap 'rm -rf -- "$staging"' EXIT HUP INT TERM
app="$staging/FireVault Photos Pilot.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>com.firevault.photos-pilot</string>
<key>CFBundleExecutable</key><string>FireVaultPhotosPilot</string>
<key>CFBundleName</key><string>FireVault Photos Pilot</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>LSMinimumSystemVersion</key><string>14.0</string>
</dict></plist>
PLIST
arch=$(uname -m)
swiftc -parse-as-library -target "$arch-apple-macosx14.0" -O "$source_dir/Picker.swift" -o "$app/Contents/MacOS/FireVaultPhotosPilot"
plutil -lint "$app/Contents/Info.plist"
codesign --sign - "$app"
codesign --verify --strict "$app"
mv -n "$app" "$output"
[ ! -e "$app" ] || { printf 'Destination appeared during build; not replaced.\n' >&2; exit 1; }
printf 'Built and verified: %s\n' "$output"
