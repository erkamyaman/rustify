# Replay a Go CLI that fails with an exit status

`calc add|sub|mul|div A B` prints an integer and exits 0. It exits 2 for a wrong
argument count, an unknown command or a value that is not an integer, and 1 for
a division by zero. Each failure writes one line to standard error. A port that
copies only the successful output would look fine until the exit status is
compared.

[`cases.jsonl`](cases.jsonl) lists nine inputs: four that succeed and five that
fail. [`port`](port) is a Rust port that matches all nine. The check below edits
a copy of it so every error exits 0, and the replay reports the five changed
statuses.

## Run the check

Use Go 1.23 or newer, Git, Cargo and the Rust Anything CLI pinned in
`.github/workflows/desktop.yml`. No desktop app, model account or coding agent is needed.

```sh
export RUST_ANYTHING_BIN="$(command -v rust-anything)"
sh scripts/go-cli-example.sh
```

The script works in `target/go-cli`. It builds the Go binary, records the cases
in a committed copy and replays them against two builds of the port.

## By hand

```sh
cd target/go-cli/app
rust-anything app record . --no-traps --inputs cases.jsonl -- ./calc
```

Build [`port`](port) with `cargo build --release`, copy the recorded
`rust/app-cases` folder and the `rustify-app` binary into a fresh folder, and run
the replay from there:

```sh
rust-anything app replay . --build ./rustify-app
```

The replay exits 0 and reports `9/9 cases passed`. In `port/src/main.rs`, change
`exit(code)` to `exit(0)` and build again (Rust warns that `code` is unused).
The replay now exits 1 and reports `4/9 cases passed`:

```text
- divide-by-zero: status (1→0)
- missing-operand: status (2→0)
- no-arguments: status (2→0)
- not-an-integer: status (2→0)
- unknown-command: status (2→0)
```

Recording uses `--no-traps` so the count stays at the nine cases above. Rustify
leaves traps on, which adds generated inputs.
