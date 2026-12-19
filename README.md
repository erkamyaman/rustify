<p align="center"><img src="assets/rustify.png" width="100" alt="Rustify"></p>
<h1 align="center">Rustify</h1>
<p align="center">The desktop app for <a href="https://github.com/erkamyaman/rust-anything"><b>Rust Anything</b></a> by <a href="https://github.com/erkamyaman">Erkam Yaman</a></p>

<p align="center"><b>Pick a repo. Bring your own AI. Port a function, CLI or HTTP server to Rust.</b></p>
<p align="center">
<a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-b34a1a?labelColor=111111"></a>
<a href="https://github.com/erkamyaman/rustify/releases/tag/v0.3.0"><img alt="Mac download" src="https://img.shields.io/badge/macOS-Apple_Silicon-b34a1a?labelColor=111111"></a>
<a href="https://github.com/erkamyaman/rust-anything"><img alt="Rust Anything 6.2.0" src="https://img.shields.io/badge/Rust_Anything-6.2.0-b34a1a?labelColor=111111"></a>
</p>

[Download 0.3.0 for Mac](https://github.com/erkamyaman/rustify/releases/tag/v0.3.0) · [Desktop guide](https://rustanything.ai/docs/guides/rustify) · [Rust Anything](https://rustanything.ai)

[Whole apps](#whole-app-migration) · [Is Rust worth it?](#is-rust-worth-it) · [Claude Code](#how-rustify-works-with-claude-code) · [Install](#install) · [Try it](#try-it) · [Results](#results) · [Coding tools](#coding-tools) · [Privacy](#security-and-privacy) · [Contribute](#contributing) · [Sponsors](#rust-anything-sponsors)

## Whole app migration

**[Download Rustify 0.3.0 for Apple Silicon](https://github.com/erkamyaman/rustify/releases/download/v0.3.0/Rustify-0.3.0-macOS-arm64.zip)** · [Release notes and checksums](https://github.com/erkamyaman/rustify/releases/tag/v0.3.0)

Choose **Whole CLI app** or **HTTP server**, enter the command you use to run it and pick a coding tool. Click **Migrate app and replay**. Rustify records the original, builds a standalone Rust binary and checks it against the same cases. If the build or replay fails, your tool gets up to two more attempts.

Turn on **Compare JSON by value** to ignore object key order and spacing in CLI and HTTP replay. Array order and values still matter. Leave it off to check formatting. In **Settings**, choose your interface font and text size. Rustify remembers both on this device.

![Rustify porting a Python CLI and matching 12 recorded cases](assets/walkthrough.gif)

The demo uses a deterministic local adapter. Playback timing is edited. The Python CLI matched 12 of 12 cases. A separate HTTP test matched both requests. A match only covers the cases you run. Review the code in `work/rust-port` before switching over.

[Add CLI inputs or HTTP requests](docs/rustify.md#whole-app-migration) · [See the integration tests](src/whole.rs)

## Is Rust worth it?

Open **Assess** (⌘5), choose a folder, enter the command that runs a realistic workload and a target, for example 1.3x. Pick **Hot functions**, **Whole CLI app** or **HTTP server**, then click **Measure**. The command runs in your real project folder, not in a copy. Rustify shows a free verdict with its reason, then each function's share of the run and its ceiling: the most the whole run could speed up if that function took no time. A real port lands below it. **Port this** fills in a new port for that function, and a blocked row says why. For a whole app Rustify starts the command a second time to read its peak memory.

**Several projects** lists the projects in a folder without running any of them. Pick some, approve the exact command for each, and Rustify measures them one at a time. Each project gets a class:

| Class | Meaning |
| --- | --- |
| Recommended | Measured, and worth trying one port. |
| Experimental | It could reach your target, but the code needs a review, the run was short, or several functions would have to move together. |
| Not a fit | Even the best case misses your target, or the code has to stay in the original. |
| Not measured yet | Nobody has run it, the code changed since, or the run was too short. |

Pick recommended or experimental functions and **Port picked functions** runs them one after another, each in its own copy. The ports are not tested together.

The verdict, the classes and the project list need a Rust Anything version newer than 6.3.0. With an older version Assess still measures and says what is missing.

With a [Rust Anything Pro](https://rustanything.ai/pro) key, **Score with Pro** turns the measurement into a realistic speedup range and the token cost of each plan, based on recorded ports. Only refs (u1, d1...), numbers and public package names are sent. Function and file names stay on your computer, and **Show what is sent** prints the exact request first. Paste the key into **Pro key** on the Assess page and click **Save key**. Rustify keeps it in your settings folder (`~/Library/Application Support/rustify/pro-key` on a Mac), readable only by you, and **Forget key** deletes it. The key is only sent when you click **Score with Pro**. [Pro setup](https://rustanything.ai/pro/setup#rustify)

![Rustify measuring a Python project, scoring it with Pro, then assessing it as a whole CLI app](assets/assess.gif)

The frames are rendered from an earlier version of Rustify's views with sample data.

## How Rustify works with Claude Code

I built Rustify because I wanted an answer to a question I kept asking after a rewrite compiled. Would it still give users the same results?

For Claude Code, I built a [feedback loop](src/whole.rs) around the original app. Rustify records what the app does, then gives Claude Code a separate checkout and a task to write a standalone Rust binary. Rustify builds the binary and replays the same inputs. If a command prints the wrong output or a route returns the wrong status, Rustify sends the differences back to Claude Code for another attempt. It can also send compiler errors.

**Try it free without a model account.** After [installing Rustify](#install), choose a trusted CLI project, select **Whole CLI app** and enter its usual command. Choose **Task only**, approve the run and click **Prepare Rust task**. Open the run folder to read `work/TASK.md` and the migration plan. This runs your original command locally. To have Claude Code write the port, select it and run again using your own account. Provider charges may apply.

## Install

**Apple Silicon Macs today.** Windows and Linux versions are planned.

[Six source languages](docs/rustify.md#source-languages) · Python, JavaScript, TypeScript, Go, Java and Ruby

[Download Rustify 0.3.0 for Apple Silicon](https://github.com/erkamyaman/rustify/releases/download/v0.3.0/Rustify-0.3.0-macOS-arm64.zip), unzip it and move Rustify.app to Applications.

The desktop bundles include Rust Anything 6.2.0 with the `worth-it` command. You need Git, a Rust toolchain with Cargo, Clippy and rustfmt, and your project's runtime. The Mac app is ad hoc signed and has no Apple notarization. If macOS blocks the download, build from source.

## Try it

For a single function, **Function** mode profiles the workload and checks the port against recorded calls. [Watch the function demo](assets/Rustify-demo.mp4) or [inspect the report](assets/report.png). The demo uses a local test adapter and shortens waiting time and report paths.

1. Make a Git repo from the included example, or choose a trusted project of your own.

   ```sh
   cp -R demo rustify-example
   cd rustify-example
   git init
   git add main.py calc.py
   git commit -m "Add score workload"
   ```

2. Open **Rustify** and choose the project folder. For the example enter `python3 main.py`.
3. Choose **Task only** to inspect TASK.md without starting a model. To run a port, choose a signed-in Claude Code, Codex CLI or OpenCode, or a local adapter that reads a prompt on stdin and edits src/port.rs. Keep credentials out of the command field.
4. Review and approve the workload and tool choice. Keep the app open until the report appears. Check the replay count, gate and benchmark before integrating changes.

## Coding tools

| Choice | What happens |
| --- | --- |
| Task only | Write TASK.md for you to review. |
| Claude Code, Codex or OpenCode | Launch your configured CLI to work in the copy. |
| DeepSeek | Prepare TASK.md for manual handoff. Nothing is sent to DeepSeek automatically. |
| Local adapter | Run a trusted executable on PATH that reads the task on stdin. It writes `src/port.rs` for a function or a Cargo project in `rust-port` for an app. |

For Gemini or Antigravity, use Task only and decide what to share.

## Results

<p align="center"><img src="assets/replay.gif" width="405" alt="Rustify building a CLI and reporting 12 matched cases with manual cutover"></p>

Whole app reports show how many cases matched. Switching over is manual. In Function mode, the quality gate and benchmark can keep a port switched off even when the outputs match.


| Workload | Replay | Outcome |
| --- | --- | --- |
| [Python](demo) | 1,000 recorded + 211 generated | All matched. A deliberately broken port failed. |
| [JavaScript](examples/javascript) | 1,000 recorded + 25 generated | Three cases failed until the adapter preserved NaN. All 1,025 then matched. |
| [Go](examples/go) | 154 generated, zero recorded | All matched, but the benchmark was slower. Rust Anything left it off. |

These are local Apple Silicon checks with deterministic adapters and Rust Anything 6.1.0. Python exercised the desktop runner. JavaScript and Go exercised the CLI directly. Results depend on the workload and inputs.

## Security and privacy

The launcher needs source code. The hot path workflow supports Python, JS/TS, Go, Java and Ruby. Each run creates a fresh copy without uncommitted files, installed dependencies or initialized submodules. Use a self-contained workload. Review the generated port before copying changes back.

The workload and agent run with your permissions. Only use trusted projects and tools. They can access files outside the copy, contact services and incur charges. A matching replay covers only the inputs tested. Reports, logs and copies remain under `~/Library/Application Support/Rustify RA/ports` on macOS. Remove old runs when no longer needed. Saved measurements (`results`) and the queue (`queue.json`) are kept next to that folder. They hold project paths and commands, and Rustify does not send them anywhere.

## Build and test

Install Git, Cargo and Rust Anything 6.1.0 or newer. Check that the CLI on your PATH supports whole apps. Assess needs 6.3.0 for ceilings and a newer version for the verdict and the project list.

```sh
git clone https://github.com/erkamyaman/rustify.git
cd rustify
rust-anything analyze --help | grep -- --whole-app
cargo run --locked
```

To run the integration tests with Python 3 and local adapters or package the Mac app, use the same CLI.

```sh
export RUST_ANYTHING_BIN="$(command -v rust-anything)"
cargo test --locked -- --include-ignored --nocapture
./package-mac.sh
```

## Contributing

Start with the [contribution guide](CONTRIBUTING.md) for setup, local tests and pull requests. [Report a bug or request a feature](https://github.com/erkamyaman/rustify/issues/new/choose), [share a port](https://github.com/erkamyaman/rustify/discussions) or [report a security issue privately](SECURITY.md).

[Code of conduct](CODE_OF_CONDUCT.md) · [Changelog](CHANGELOG.md)

## License

Rustify is licensed under the [MIT License](LICENSE). The bundled [Rust Anything CLI](RUST-ANYTHING-LICENSE.txt), fonts and icons retain their own license notices.

Tool icons from [LobeHub](https://github.com/lobehub/lobe-icons) under the [MIT license](assets/tools/LICENSE.txt). Product names and marks belong to their respective owners.


## Rust Anything sponsors

Rustify runs on [Rust Anything](https://github.com/erkamyaman/rust-anything). Thank you to the companies and individual sponsors who support that project.

<p align="center">
  <a href="https://coderabbit.link/er-kam">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sponsors/company-dark.svg">
      <img src="docs/assets/sponsors/company-light.svg" width="800" alt="Company sponsor: CodeRabbit">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://www.hydralabs.ai/pricing" rel="sponsored">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sponsors/hydralabs-dark.svg">
      <img src="docs/assets/sponsors/hydralabs-light.svg" width="800" alt="Company sponsor: HydraLabs">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://contextmode.ai">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sponsors/partner-dark.svg">
      <img src="docs/assets/sponsors/partner-light.svg" width="800" alt="Partner: Context Mode">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://www.atakdomain.com/">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sponsors/domain-dark.svg">
      <img src="docs/assets/sponsors/domain-light.svg" width="800" alt="Domain sponsor: Atak Domain">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://github.com/sponsors/erkamyaman">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="docs/assets/sponsors/sponsors-dark.svg">
      <img src="docs/assets/sponsors/sponsors-light.svg" width="800" alt="Sponsors: Santosh Yadav, Hakan Soytürk, Ali Yilmaz, Ashley Hunter, Fatih Uzuntaş, bugrcvi, starwish.ing, omerrgoren">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://github.com/sponsors/erkamyaman"><img src="https://img.shields.io/badge/Become_a_sponsor-%E2%9D%A4-db61a2?style=for-the-badge&logo=githubsponsors&logoColor=white" alt="Become a sponsor"></a>
  <a href="https://buymeacoffee.com/erkamyaman"><img src="https://img.shields.io/badge/Buy_me_a_coffee-%E2%98%95-FFDD00?style=for-the-badge&logo=buymeacoffee&logoColor=black" alt="Buy me a coffee"></a>
</p>

<p align="center">Sponsoring as a company, or anything else? <a href="mailto:hello@rustanything.ai">hello@rustanything.ai</a></p>
