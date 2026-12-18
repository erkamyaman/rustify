## Rustify 0.3.0 for Apple Silicon

Is Rust worth it for your project? Open the new **Assess** page (⌘5), choose a folder, enter the command that runs a realistic workload and a target speedup, then click **Measure**.

- Rustify runs the workload once with `rust-anything profile` and shows each portable function's share of the run and its ceiling, the most the whole run could speed up if that function took no time.
- Choose **Hot functions**, **Whole CLI app** or **HTTP server**. Whole apps also count the tracked source files and lines, time the runtime's own startup and measure peak memory.
- With a [Rust Anything Pro](https://rustanything.ai/pro#worth-it) key, **Score with Pro** gives a verdict, a realistic speedup range and the token cost of each plan, based on recorded ports. Only refs (u1, d1...), numbers and public package names are sent. **Show what is sent** prints the request first. Without Pro, `rust-anything worth-it . -- <workload>` gives the free answer in a terminal.

Also new since 0.2.0:

- A running port updates the screen four times a second instead of every frame, and choosing a folder no longer freezes the window while Git status loads.
- **Compare JSON by value** for CLI and HTTP replay, **Stop after one attempt**, interface font and size settings, **Copy summary**, the first replay mismatch in the report, and a runtime check for the workload command. See the [changelog](https://github.com/erkamyaman/rustify/blob/v0.3.0/CHANGELOG.md).

### Install on macOS

Download **Rustify-0.3.0-macOS-arm64.zip** and **SHA256SUMS** below. In the download folder run `grep 'macOS-arm64.zip$' SHA256SUMS | shasum -a 256 -c -`. Unzip and move Rustify.app into Applications.

This build bundles Rust Anything 6.2.0 with the `worth-it` command. It is ad hoc signed and has no Apple notarization. Install Git, Rust with Cargo, rustfmt and Clippy, and your project runtime. Use trusted projects and disposable data. Workloads, generated code and agents run with your permissions. Your coding tool may send data to its provider and incur charges.

[Desktop guide](https://rustanything.ai/docs/guides/rustify) · [Assess a project](https://rustanything.ai/docs/guides/rustify#assess-a-project) · [Source and examples](https://github.com/erkamyaman/rustify/tree/v0.3.0)
