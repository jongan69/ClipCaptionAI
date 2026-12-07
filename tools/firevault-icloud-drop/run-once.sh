#!/bin/sh
# Use as one opt-in launchd registration. Do not enqueue overlapping processes.
set -eu
if [ "$#" -ne 5 ]; then
    echo 'usage: run-once.sh /absolute/bun /shared/icloud/folder /archive/FireVault/Imports volume-uuid firevault-origin' >&2
    exit 2
fi
bun_bin=$1
inbox=$2
imports=$3
expected_uuid=$4
origin=$5
case "$bun_bin:$inbox:$imports" in /*:/*:/*) ;; *) exit 2;; esac
[ -x "$bun_bin" ] && [ -d "$inbox" ] && [ -d "$imports" ] || exit 3
[ ! -L "$inbox" ] && [ ! -L "$imports" ] || exit 3
case "$imports" in /Volumes/*/FireVault/Imports) ;; *) exit 3;; esac
archive=${imports%/FireVault/Imports}
[ -d "$archive" ] && [ ! -L "$archive" ] || exit 3
[ "$(/usr/bin/stat -f '%d' "$archive")" = "$(/usr/bin/stat -f '%d' "$imports")" ] || exit 3
imports_volume=$(/usr/sbin/diskutil info -plist "$archive" | /usr/bin/plutil -extract VolumeUUID raw -o - -)
[ "$imports_volume" = "$expected_uuid" ] || { echo 'Expected archive volume is not mounted.' >&2; exit 3; }
repo=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd -P)
exec "$bun_bin" "$repo/scripts/firevault-sony-intake.mjs" \
    --source icloud-drive --inbox "$inbox" --imports "$imports" --status "$origin" --next --apply
