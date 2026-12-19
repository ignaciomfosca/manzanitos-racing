#!/usr/bin/env bash
# Builds the installer your friends download from GitHub Releases, for the
# computer it runs on: .dmg on a Mac, .msi and setup .exe on Windows,
# .deb, .rpm and .AppImage on Linux. They end up in build/.
# Usage: scripts/build.sh v0.1.0 [extra options for "tauri build"]
#   On a Mac, add --target universal-apple-darwin for one app that runs on
#   both Apple chips and older Intel Macs.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-v0.0.0}"
shift || true
NUMBER="${VERSION#v}" # installers want 0.1.0, not v0.1.0

[ -d node_modules ] || npm ci
npx tauri build --config "{\"version\":\"$NUMBER\"}" "$@"

rm -rf build
mkdir -p build
find target -path '*/release/bundle/*' -type f -name 'Manzanitos*' \
  \( -name '*.dmg' -o -name '*.msi' -o -name '*-setup.exe' -o -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' \) \
  -exec cp {} build/ \;
ls -l build
