#!/usr/bin/env bash
# Safety check. Check and Release both run this.
# For now it only checks the basics. When the dashboard's code stack is chosen,
# add its syntax check and tests here (and later the replay test).
set -euo pipefail
cd "$(dirname "$0")/.."

for f in README.md LICENSE; do
  [ -s "$f" ] || { echo "Missing or empty: $f"; exit 1; }
done

# Finds typing mistakes in our own shell scripts
for s in scripts/*.sh; do
  bash -n "$s"
done

echo "Check passed."
