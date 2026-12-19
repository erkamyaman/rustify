#!/usr/bin/env bash
# Replays the documented TypeScript example with the pinned CLI: the example port must
# match all three cases, and a changed default must be caught as a mismatch.
# Usage: scripts/typescript-smoke.sh [rust-anything binary]
set -euo pipefail
ra="${1:-${RUST_ANYTHING_BIN:-rust-anything}}"
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/target/typescript-score"
rm -rf "$out"
cd "$root/examples/typescript"
"$ra" bridge . score.ts --kind napi --out "$out"
"$ra" record "$out" --count 0 --inputs cases.jsonl
cp port.rs "$out/src/port.rs"
"$ra" build "$out"
"$ra" diff "$out" | tee "$out/pass.txt"
grep -q "3/3 cases match" "$out/pass.txt"
sed -i.bak 's/unwrap_or(2.0)/unwrap_or(3.0)/' "$out/src/port.rs"
grep -q "unwrap_or(3.0)" "$out/src/port.rs"
"$ra" build "$out"
if "$ra" diff "$out" > "$out/fail.txt" 2>&1; then
  cat "$out/fail.txt"
  echo "The changed default was not caught." >&2
  exit 1
fi
cat "$out/fail.txt"
grep -q "2/3 cases match" "$out/fail.txt"
echo "TypeScript example: 3/3 with the example port, mismatch caught after changing the default."
