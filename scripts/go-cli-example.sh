#!/bin/sh
# Replays the Go CLI example in examples/go-cli end to end:
#   1. record its nine cases (four succeed, five fail with exit status 1 or 2) from the Go binary
#   2. build the Rust port in examples/go-cli/port: the replay must report 9/9 cases passed
#   3. build a port that exits 0 on every error: the replay must fail, 4/9, naming the five status changes
# Needs the Rust Anything CLI (RUST_ANYTHING_BIN, else rust-anything on PATH), Go, Git and
# Cargo. No model account or coding agent is used.
set -eu

root="$(cd "$(dirname "$0")/.." && pwd)"
ra="${RUST_ANYTHING_BIN:-rust-anything}"
out="${1:-$root/target/go-cli}"
rm -rf "$out"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
exe="$(go env GOEXE)"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# replay DIR STATUS TEXT...: replay DIR's recording against DIR/rustify-app, then check the exit
# status and that the output contains every TEXT.
replay() {
  dir="$1"
  want_status="$2"
  shift 2
  status=0
  (cd "$dir" && "$ra" app replay . --build "./rustify-app$exe") >"$dir.log" 2>&1 || status=$?
  cat "$dir.log"
  [ "$status" -eq "$want_status" ] || fail "replay exited $status, expected $want_status"
  for want_text in "$@"; do
    grep -q -- "$want_text" "$dir.log" || fail "replay output has no \"$want_text\""
  done
}

# check_in DIR: a folder with only the recorded cases and a freshly built Rust port.
check_in() {
  mkdir -p "$1/rust"
  cp -R "$out/app/rust/app-cases" "$1/rust/"
  cp "$out/port-target/release/rustify-app$exe" "$1/"
}

# Record the original: a compiled Go binary and the cases file, in a committed project like
# the one Rustify clones.
mkdir "$out/app"
cp "$root/examples/go-cli/go.mod" "$root/examples/go-cli/main.go" "$root/examples/go-cli/cases.jsonl" "$out/app/"
(
  cd "$out/app"
  go build -o "calc$exe" .
  git init -q
  git add go.mod main.go cases.jsonl
  git -c user.name=Example -c user.email=example@example.invalid commit -qm "Go calc"
  "$ra" --version
  "$ra" app record . --no-traps --inputs cases.jsonl -- ./calc
)
[ "$(wc -l <"$out/app/cases.jsonl")" -eq 9 ] || fail "cases.jsonl no longer has nine cases"

# The correct port.
mkdir "$out/port"
cp -R "$root/examples/go-cli/port/." "$out/port/"
(cd "$out/port" && CARGO_TARGET_DIR="$out/port-target" cargo build --release)
check_in "$out/correct"
replay "$out/correct" 0 "9/9 cases passed"

# The same port with its error exits changed to success.
sed 's/exit(code)/exit(0)/' "$root/examples/go-cli/port/src/main.rs" >"$out/port/src/main.rs"
grep -q 'exit(0)' "$out/port/src/main.rs" || fail "port/src/main.rs has no exit(code) to change"
(cd "$out/port" && CARGO_TARGET_DIR="$out/port-target" cargo build --release)
check_in "$out/silent"
replay "$out/silent" 1 "4/9 cases passed" \
  "divide-by-zero: status (1" "missing-operand: status (2" "no-arguments: status (2" \
  "not-an-integer: status (2" "unknown-command: status (2"
echo "Go CLI example: 9/9 for the port, 4/9 when its errors exit 0"
