#!/usr/bin/env bash
# Builds the download your friends get from GitHub Releases.
# The zip holds the backend (Python, no installs), the dashboard page, docs, README and LICENSE.
# Usage: scripts/build.sh v0.1.0
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-dev}"
NAME="manzanitos-racing-$VERSION"

rm -rf build
mkdir -p "build/$NAME"
cp README.md LICENSE "build/$NAME/"
cp -R backend dashboard docs "build/$NAME/"
rm -rf "build/$NAME/backend/__pycache__"
echo "$VERSION" > "build/$NAME/VERSION"
(cd build && zip -qr "$NAME.zip" "$NAME")
echo "Built build/$NAME.zip"
