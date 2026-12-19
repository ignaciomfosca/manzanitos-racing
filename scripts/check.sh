#!/usr/bin/env bash
# Safety check. Check and Release both run this, and you can run it yourself.
# Checks the basics, then the Rust code: formatting, common mistakes (clippy),
# tests, and the replay of every sample recording in tests/recordings/.
set -euo pipefail
cd "$(dirname "$0")/.."

for f in README.md LICENSE; do
  [ -s "$f" ] || { echo "Missing or empty: $f"; exit 1; }
done

# Finds typing mistakes in our own shell scripts
for s in scripts/*.sh; do
  bash -n "$s"
done

# Rust: same formatting everywhere, no warnings, all tests pass.
# The tests include a comparison with the numbers the old Python version gave.
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# Replays sample recordings (real PS5 data) to make sure they still decode
for r in tests/recordings/*.bin; do
  [ -e "$r" ] || continue
  cargo run --quiet --locked -p manzanitos -- replay "$r" --summary
done

echo "Check passed."
