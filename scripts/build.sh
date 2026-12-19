#!/usr/bin/env bash
# Builds the installer your friends download from GitHub Releases, for the
# computer it runs on. They end up in build/.
#   Mac:     .dmg (to install) + .app.tar.gz (what auto-update downloads)
#   Windows: -setup.exe (installs and auto-updates)
#   Linux:   .deb, .rpm and .AppImage (the AppImage auto-updates)
# Usage: scripts/build.sh v0.1.0 [extra options for "tauri build"]
#   On a Mac, add --target universal-apple-darwin for one app that runs on
#   both Apple chips and older Intel Macs.
#
# Auto-update files are signed only when the signing key is present
# (TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD, set by
# the Release workflow from the repository secrets). Without the key, a local
# build still works, just without the update files.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-v0.0.0}"
shift || true
NUMBER="${VERSION#v}" # installers want 0.1.0, not v0.1.0

case "$(uname -s)" in
  Darwin) BUNDLES="app,dmg" ;;
  MINGW* | MSYS* | CYGWIN*) BUNDLES="nsis" ;;
  *) BUNDLES="deb,rpm,appimage" ;;
esac

CONFIG="{\"version\":\"$NUMBER\"}"
if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  echo "No signing key: building without auto-update files."
  CONFIG="{\"version\":\"$NUMBER\",\"bundle\":{\"createUpdaterArtifacts\":false}}"
fi

[ -d node_modules ] || npm ci
npx tauri build --bundles "$BUNDLES" --config "$CONFIG" "$@"

# Copy the files people download into build/, with dashes instead of spaces
# in the names (GitHub would change spaces to dots and break update links).
rm -rf build
mkdir -p build
find target -path '*/release/bundle/*' -type f -name 'Manzanitos*' \
  \( -name '*.dmg' -o -name '*.app.tar.gz' -o -name '*.app.tar.gz.sig' \
     -o -name '*-setup.exe' -o -name '*-setup.exe.sig' \
     -o -name '*.deb' -o -name '*.rpm' -o -name '*.AppImage' -o -name '*.AppImage.sig' \) |
  while read -r f; do
    name="$(basename "$f")"
    # Skip leftovers of older versions (the Mac update file has no version in its name)
    [[ "$name" == *"$NUMBER"* || "$name" == *.app.tar.gz* ]] || continue
    # The Mac update file has no version in its name: add it
    name="${name/Manzanitos Racing.app.tar.gz/Manzanitos Racing_${NUMBER}_mac.app.tar.gz}"
    cp "$f" "build/${name// /-}"
  done
ls -l build
