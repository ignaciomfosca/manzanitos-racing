#!/usr/bin/env bash
# Writes latest.json, the small file the app reads to learn about updates.
# It lists the new version and, for each system, the download link and the
# signature that proves the file comes from us.
# Usage: scripts/latest-json.sh v0.2.0 dist/ notes.md > latest.json
# Needs: jq. GITHUB_REPOSITORY (owner/name) is set by GitHub Actions.
set -euo pipefail
VERSION="$1"
DIR="$2"
NOTES="$3"
REPO="${GITHUB_REPOSITORY:-ignaciomfosca/manzanitos-racing}"
BASE="https://github.com/$REPO/releases/download/$VERSION"

# entry <file pattern>: {"url": ..., "signature": ...} for the one file that matches
entry() {
  local file
  file=$(cd "$DIR" && ls $1 2>/dev/null | head -n1)
  if [ -z "$file" ] || [ ! -f "$DIR/$file.sig" ]; then
    echo "Missing signed update file: $1" >&2
    exit 1
  fi
  jq -n --arg url "$BASE/$file" --rawfile sig "$DIR/$file.sig" '{url: $url, signature: ($sig | gsub("\\s+$"; ""))}'
}

MAC=$(entry '*_mac.app.tar.gz')
WIN=$(entry '*-setup.exe')
LINUX=$(entry '*.AppImage')

jq -n \
  --arg version "${VERSION#v}" \
  --rawfile notes "$NOTES" \
  --arg date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --argjson mac "$MAC" --argjson win "$WIN" --argjson linux "$LINUX" \
  '{version: $version, notes: $notes, pub_date: $date, platforms: {
     "darwin-aarch64": $mac, "darwin-x86_64": $mac,
     "windows-x86_64": $win, "linux-x86_64": $linux }}'
