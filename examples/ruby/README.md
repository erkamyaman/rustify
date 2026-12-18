# Replay a Ruby function with a local adapter

`Text.display_name(nil)` returns `"(missing)"`. An empty string is a supplied
value, so `Text.display_name("")` returns `""`. This example uses a deterministic
adapter to show exactly which call breaks when a port treats both as missing.

## Local adapter contract

In Rustify, select **Local adapter** and enter one executable name on
`PATH`. The tool sends the task on standard input. Read it to the end and
write the implementation to disk. Printing source on standard output does
not update the port. Exit zero when the files are ready for verification,
or nonzero if the adapter cannot complete the task.

- **Function** uses the generated bridge crate as the working directory.
  Implement `src/port.rs` with the generated signature. Rust Anything 6.1.0
  normally allows three rounds, including repairs. A later prompt may
  contain a failed check, so the adapter must handle an existing port.
- **Whole CLI app** and **HTTP server** use the run's `work/` checkout.
  Create `rust-port/Cargo.toml` and a binary target named `rustify-app`.
  Rustify can send up to two repair prompts for build or replay failures.
  **Stop after one attempt** disables those retries.

The [fixture adapter](display-name-adapter) only handles this function. It
consumes the prompt without evaluating it, checks the generated function
name, then writes a fixed implementation. The adapter needs no account or
network access. The first bridge build may download Cargo dependencies.

## Reproduce the mismatch

Use Ruby with its development headers, Rust 1.97 or later, Rust Anything
6.1.0, a C compiler and libclang. From a fresh checkout, run the workload
and record the explicit cases. They exercise `nil`, `""` and
`"Ada"` once each, independent of how often the workload calls the function.

```sh
cd examples/ruby
ruby main.rb
rust-anything bridge . text.rb --out ../../target/ruby-display-name
rust-anything record ../../target/ruby-display-name --count 0 --inputs cases.jsonl
cd ../../target/ruby-display-name
```

Run the adapter from the generated crate. The environment switch below
deliberately selects the wrong implementation for this attempt only.

```sh
printf 'Port display_name\n' | CONFLATE_EMPTY=1 ../../examples/ruby/display-name-adapter
rust-anything build .
rust-anything diff .
```

The replay exits with status 1. Two calls match, but the empty string becomes
`"(missing)"`. Send the adapter a second prompt without the switch, rebuild
and replay the **same recording**.

```sh
printf 'Preserve the empty string\n' | ../../examples/ruby/display-name-adapter
rust-anything build .
rust-anything diff .
```

The replay now exits with status 0 and all three cases match. The adapter only changes the generated
crate. The Ruby source stays intact.
