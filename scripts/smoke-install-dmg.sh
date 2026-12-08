#!/usr/bin/env bash
set -euo pipefail

installer="$(find src-tauri/target/release/bundle/dmg -maxdepth 1 -type f -name '*.dmg' -print -quit)"
test -n "$installer"
mount_point="$(mktemp -d "${TMPDIR:-/tmp}/stream-grabber-dmg.XXXXXX")"
cleanup() {
  hdiutil detach "$mount_point" -quiet >/dev/null 2>&1 || true
  rmdir "$mount_point" 2>/dev/null || true
}
trap cleanup EXIT

hdiutil attach "$installer" -mountpoint "$mount_point" -nobrowse -readonly -quiet
test -x "$mount_point/Stream Grabber.app/Contents/MacOS/yt-tweak"
echo 'DMG smoke succeeded: app bundle and executable are present.'
