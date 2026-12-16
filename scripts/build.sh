#!/usr/bin/env bash
# Builds the download your friends get from GitHub Releases.
# For now the zip only holds README and LICENSE, so the release flow can be
# tested end to end. When there is code, add the app's files here.
# Usage: scripts/build.sh v0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-dev}"
NAME="manzanitos-racing-$VERSION"

rm -rf build
mkdir -p "build/$NAME"
cp README.md LICENSE "build/$NAME/"
echo "$VERSION" > "build/$NAME/VERSION"
(cd build && zip -qr "$NAME.zip" "$NAME")
echo "Built build/$NAME.zip"
