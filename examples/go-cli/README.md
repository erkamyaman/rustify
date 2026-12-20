# Go CLI with error exits

`wordstat` counts the words and letters in its arguments. Used wrongly, it prints an
error to standard error and exits with status 2. The [cases](cases.jsonl) cover two
normal calls, no arguments and an unknown option, so a replay checks the error paths
as well as the output.

Use Go 1.23 or newer and [Rust Anything 6.1.0](https://github.com/erkamyaman/rust-anything/releases/tag/v6.1.0). From this folder in a Git checkout:

```sh
go build -o wordstat .
rust-anything app record . --inputs cases.jsonl --no-traps -- ./wordstat
```

Record the built binary rather than `go run .`: `go run` reports a failing program
with its own `exit status 2` line and exits with status 1, so the recording would hold
the toolchain's behavior instead of the app's.

Replay a correct build and one that reports success on errors:

```sh
go build -o strict .
go build -tags lenient -o lenient .
rust-anything app replay . --build ./strict
rust-anything app replay . --build ./lenient
```

The first reports `4/4 cases passed`. The second exits with status 1 and reports
`2/4 cases passed`: `no-args` and `unknown-option` print the right error but exit with
`0` instead of `2` (`status (2→0)`). A Rust port that swallows errors fails the same way.
Remove the `rust/app-cases` folder and the built binaries afterwards.
