#!/usr/bin/env bash
# Safety check. Check and Release both run this.
# Checks the basics, then the Python backend: syntax, tests, and the replay of
# every sample recording in tests/recordings/.
set -euo pipefail
cd "$(dirname "$0")/.."

for f in README.md LICENSE; do
  [ -s "$f" ] || { echo "Missing or empty: $f"; exit 1; }
done

# Finds typing mistakes in our own shell scripts
for s in scripts/*.sh; do
  bash -n "$s"
done

# Python backend: syntax check, then tests
python3 -m py_compile backend/*.py tests/*.py
python3 tests/test_backend.py

# Replays sample recordings (real PS5 data) to make sure they still decode
for r in tests/recordings/*.bin; do
  [ -e "$r" ] || continue
  python3 backend/replay.py "$r" --summary
done

echo "Check passed."
