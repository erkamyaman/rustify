#!/bin/sh
# Runs the TypeScript replay from docs/rustify.md end to end:
#   1. build the bridge for examples/typescript/score.ts and record its three cases
#   2. install the example port: the replay must report 3/3 cases match
#   3. change the default (unwrap_or(2.0) -> unwrap_or(3.0)): the replay must fail with 2/3
#   4. restore the default: the replay must match again
# Needs the Rust Anything CLI (RUST_ANYTHING_BIN, else rust-anything on PATH), Node.js,
# npm and Cargo. No model account or coding agent is used.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
ra="${RUST_ANYTHING_BIN:-rust-anything}"
out="${1:-$root/target/typescript-smoke}"
rm -rf "$out" "$out.log"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# diff_expect STATUS TEXT...: replay the recording, then check the exit status and that the
# output contains every TEXT.
diff_expect() {
  want_status="$1"
  shift
  status=0
  "$ra" diff "$out" >"$out.log" 2>&1 || status=$?
  cat "$out.log"
  [ "$status" -eq "$want_status" ] || fail "replay exited $status, expected $want_status"
  for want_text in "$@"; do
    grep -q -- "$want_text" "$out.log" || fail "replay output has no \"$want_text\""
  done
}

# Replace unwrap_or(FROM) with unwrap_or(TO) in the generated port, and fail if nothing changed.
set_default() {
  sed "s/unwrap_or($1)/unwrap_or($2)/" "$out/src/port.rs" >"$out/src/port.rs.new"
  grep -q "unwrap_or($2)" "$out/src/port.rs.new" || fail "src/port.rs has no unwrap_or($1) to change"
  mv "$out/src/port.rs.new" "$out/src/port.rs"
}

cd "$root/examples/typescript"
"$ra" --version
"$ra" bridge . score.ts --kind napi --out "$out"
"$ra" record "$out" --count 0 --inputs cases.jsonl
cp port.rs "$out/src/port.rs"
"$ra" build "$out"
diff_expect 0 "3/3 cases match"

set_default 2.0 3.0
"$ra" build "$out"
diff_expect 1 "2/3 cases match" "score(5): expected {\"ok\":7}, got {\"ok\":8}"

set_default 3.0 2.0
"$ra" build "$out"
diff_expect 0 "3/3 cases match"
echo "TypeScript example: 3/3 match, 2/3 after the default changes, 3/3 after it is restored"
