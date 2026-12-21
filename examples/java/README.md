# Replay a Java function with a local adapter

`Weather.wholeDegrees(-2.5)` returns `-2`, because Java's `Math.round` rounds
halves up, toward positive infinity. Rust's `f64::round` rounds halves away
from zero, so the obvious port, `celsius.round() as i64`, returns `-3`. This
example uses a deterministic adapter to show exactly which call breaks when a
port makes that swap.

## Local adapter contract

The adapter follows the same contract as the
[Ruby example](../ruby/README.md#local-adapter-contract): it reads the whole
task on standard input, writes `src/port.rs` in the generated bridge crate and
exits zero when the port is ready for verification.

The [fixture adapter](whole-degrees-adapter) only handles this function. It
consumes the prompt without evaluating it, checks the generated function
name, then writes a fixed implementation. The adapter needs no account or
network access. The first bridge build may download Cargo dependencies.

## Prerequisites

- JDK 21 with `java` and `javac` on `PATH`. Tested with Temurin 21.0.13.1+2.
- Rust 1.97 or later with Cargo. Tested with Rust 1.98.0.
- A C compiler for the generated crate's allocator dependency (MSVC Build
  Tools on Windows, Xcode Command Line Tools on macOS, `cc` on Linux).
  libclang is not needed.
- Rust Anything 6.1.0.
- A POSIX shell for the adapter. On Windows, run the commands in Git Bash.

Tested on Windows 11 in Git Bash. Not run on macOS or Linux.

## Run the workload

Compile the two classes first. They go under `target/`, so the example folder
stays clean.

```sh
cd examples/java
javac -d ../../target/java-classes Main.java Weather.java
java -cp ../../target/java-classes Main
```

It prints `2300000`: 100,000 rounds of `-2 + 3 + 22`.

## Reproduce the mismatch

Bridge the class and record the explicit cases. They call `wholeDegrees`
with `-2.5`, `2.5` and `21.7` once each, independent of how often the
workload calls it.

```sh
rust-anything bridge . Weather.java --out ../../target/java-whole-degrees
rust-anything record ../../target/java-whole-degrees --count 0 --inputs cases.jsonl
cd ../../target/java-whole-degrees
```

`record` reports 3 cases, none threw. Run the adapter from the generated crate. The environment switch below
deliberately selects Rust's rounding for this attempt only.

```sh
printf 'Port wholeDegrees\n' | RUST_ROUND=1 ../../examples/java/whole-degrees-adapter
rust-anything build .
rust-anything diff .
```

The replay exits with status 1. Two calls match, but `-2.5` becomes `-3`:

```text
comparison: exact
2/3 cases match
1 distinct difference in 1 case:
     1  c0d98822  wholeDegrees: return $ (value)
              e.g. wholeDegrees(-2.5) at return $ (value): expected -2, got -3 [from inputs (cases.jsonl:1)]
- wholeDegrees(-2.5): expected {"ok":-2}, got {"ok":-3}
  at return $ (value): expected -2, got -3
  from inputs (cases.jsonl:1)
```

`2.5` still matches, since both languages round it to `3`. Only a negative
half shows the difference, which is why the cases name it explicitly.

## Check the fix

Send the adapter a second prompt without the switch. It now rounds halves up
the way `Math.round` does. Rebuild and replay the **same recording**.

```sh
printf 'Round halves up like Math.round\n' | ../../examples/java/whole-degrees-adapter
rust-anything build .
rust-anything diff .
```

The replay exits with status 0:

```text
comparison: exact
3/3 cases match
```

`rust-anything gate .` also passes for this port (fmt, clippy, tests, unsafe,
advisories and the 3/3 replay). Its held-out check is skipped for Java, so the
three recorded calls are the only inputs compared. The gate appends its result
to `rust/audit.jsonl` in `examples/java`. Delete that folder or leave it
untracked.

## Manual next step

Nothing has switched to Rust yet. The adapter only changed the generated
crate, and `Weather.java` in this folder still calls `Math.round`. To use the
port, review `src/port.rs`, then replace the original class with the
generated facade in `java/` (`java/Weather.java` and the `java/rustanything/`
classes) and point the JVM at the built library. From the generated crate:

```sh
javac -d ../java-rust-classes ../../examples/java/Main.java java/Weather.java java/rustanything/*.java
java -Djava.library.path=target/release -cp ../java-rust-classes Main
```

It prints `2300000`, the same as the Java workload. The library is
`weather_rs.dll` on Windows, `libweather_rs.dylib` on macOS and
`libweather_rs.so` on Linux. Before you rely on it, add cases for any other
inputs your callers pass, such as other negative halves, `NaN` or values
beyond the `long` range.
