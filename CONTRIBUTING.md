# Contributing to Rustify

Bug fixes, documentation, accessibility improvements and reports from real ports are welcome. You can open a pull request directly for a small fix.

## Before you start

- [Search existing issues](https://github.com/erkamyaman/rustify/issues) or [report a bug](https://github.com/erkamyaman/rustify/issues/new/choose). Include your app version, OS, mode and a small example with invented data.
- For a new workflow, platform or coding tool, describe your use case in an issue first so we can discuss the design.
- Report security problems [privately](SECURITY.md). Keep secrets, private source, recorded inputs and raw logs out of public posts.

## Set up

Install Git and stable Rust with Cargo, rustfmt and Clippy. For a complete run, install Python 3 and put the Rust Anything CLI (6.1.0 or newer) on PATH. The published Mac build targets Apple Silicon.

```sh
git clone https://github.com/erkamyaman/rustify.git
cd rustify
cargo run --locked
```

To explore the app without a model, [create the example project](README.md#try-it), choose **Function** and select **Task only**. Use a trusted project. Task preparation still runs its command.

For a first change to a screen, follow the [UI walkthrough](docs/contributing-ui.md).

## A fast loop

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Every pull request runs the same three checks on Linux, macOS and Windows, with read-only permissions and no secrets.

The tests also check the relative links in tracked Markdown files: the target file must exist and a `#heading` must match a heading there. Links inside code blocks are ignored. A failure names the file and line.

A separate **TypeScript example** workflow runs when the example, its guide or the pinned engine changes. It installs the CLI version and SHA-256 that `desktop.yml` bundles and the Node.js major version named in [the guide](docs/rustify.md#replay-a-typescript-function-from-the-cli), then runs `sh scripts/typescript-example.sh`: three matching cases, a failing replay (2 of 3) after the default changes, and a passing replay after it is restored. Run the same script locally with `RUST_ANYTHING_BIN` set.

A separate **Python fixture** workflow runs the ignored `real_project` test on Linux. It installs the CLI version and SHA-256 that `desktop.yml` bundles, then prepares a task for a small Python project, ports it with a local adapter that writes a correct `src/port.rs`, and checks that a second adapter returning the wrong value fails the replay. No model account or provider credentials are involved. Run it locally with `cargo test --locked real_project -- --ignored --nocapture` and `RUST_ANYTHING_BIN` set.

A separate `http-replay` job installs the pinned Rust Anything CLI on Linux and runs the ignored HTTP replay test: it starts a loopback server on the assigned port, checks that a matching status passes and a changed status fails, and checks that no server is left running after either outcome.

The tests also check the bundled Rust Anything version. README and the docs name the version in the published app and must agree with each other. The workflows name the version the next build downloads: they must agree too, and must not be older than the published one. When you change a version, update every file the failing test names.

For changes to commands, agent handoff or verification, run the integration tests too. They create temporary Git projects and use local adapters. No model account is needed.

```sh
export RUST_ANYTHING_BIN="$(command -v rust-anything)"
"$RUST_ANYTHING_BIN" --version
cargo test --locked -- --include-ignored
```

On a Mac, run `./package-mac.sh` with the same variable set. To keep an existing build, pass a new output path such as `./package-mac.sh "$PWD/target/check/Rustify.app"`.

What a desktop package must contain is listed in [scripts/package-manifest.txt](scripts/package-manifest.txt). The **Desktop builds** workflow runs `sh scripts/check-package.sh` on each archive right after building it: it extracts the archive and fails if a listed file is missing or empty, a copied license or demo file differs from the repository, the archive holds a file the manifest does not list, or the bundled `rust-anything --version` is not the version the workflow downloads. For the macOS zip it checks the app extracted from it. Run the same check on an archive, an extracted folder or a Mac bundle (`sh scripts/check-package.sh target/Rustify.app`). If you add a file to the package, add it to the manifest in the same change.

The same workflow has a `smoke-linux` job that starts the Linux archive in a real window, under X11 (Xvfb and openbox) and under Wayland (headless sway), with `scripts/smoke-linux.sh`. By keyboard it chooses a folder in the file dialog and runs Task only, and it checks that the bundled `rust-anything` runs although another one is first on PATH. On X11 it also drops a second folder on the window. To run it on Ubuntu, install the packages the job lists and run `bash scripts/smoke-linux.sh ARCHIVE x11` or `wayland`. It needs Git, Python 3 and a Rust toolchain.

The **Desktop builds** workflow writes a `SHA256SUMS` artifact for the Linux, Windows and macOS archives with `scripts/checksums.sh write DIR`. To check a download, put the archives and `SHA256SUMS` in one folder and run `sh scripts/checksums.sh verify DIR`. It fails if an archive changed, is missing or is not listed.

## Sign and notarize the Mac app

`./package-mac.sh` signs ad hoc and needs no credentials, which is enough on the Mac that built it. A zip downloaded on another Mac needs a Developer ID signature and Apple notarization. Set `RUSTIFY_SIGN_IDENTITY` to a "Developer ID Application" identity in your keychain and the script signs the bundled `rust-anything` first, then the app, with the hardened runtime and a secure timestamp. Then run `sh scripts/notarize-mac.sh target/Rustify.app rustify-ra-aarch64-apple-darwin.zip` with an App Store Connect API key in `NOTARY_KEY_PATH` (the .p8 file), `NOTARY_KEY_ID` and `NOTARY_ISSUER_ID`. It uploads the app and waits, fails with Apple's log unless the result is Accepted, staples the ticket, zips the stapled app and checks the copy extracted from that zip with `codesign`, `stapler validate` and `spctl`. Without the key it refuses to start.

The **Desktop builds** workflow does the same in its macOS job when the signing secrets are set, and builds the ad hoc signed app otherwise; the job summary says which. Only that job reads the secrets, and it runs only when started by hand. Pull request checks never see them, and a test fails if a workflow that runs on pull requests reads a secret. Add them to an environment named `release` (Settings → Environments) with required reviewers and only `main` allowed, so each signed build waits for approval. Set all five or none: a partial set fails the job.

| Secret | Value |
| --- | --- |
| `MACOS_CERTIFICATE_P12` | Your Developer ID Application certificate with its private key, exported from Keychain Access as .p12 and base64 encoded (`base64 -i developer-id.p12`) |
| `MACOS_CERTIFICATE_PASSWORD` | The password you chose for that export |
| `NOTARY_KEY_P8` | The contents of the App Store Connect API key file (`AuthKey_<key id>.p8`) |
| `NOTARY_KEY_ID` | That key's ID |
| `NOTARY_ISSUER_ID` | The issuer ID shown above the key list |

The Account Holder creates the certificate in the Apple Developer account under Certificates (type Developer ID Application). Create the key in App Store Connect under Users and Access → Integrations → Team Keys with Developer access; it can be downloaded only once.

## Make the change

- [src/main.rs](src/main.rs) handles the desktop controls, trust prompt, progress display and function workflow.
- [src/whole.rs](src/whole.rs) records CLI and HTTP cases, launches the adapter, builds the Rust binary and replays cases. Keep the original checkout separate. Test both a match and a failure, including incomplete or skipped cases.
- [src/uncovered.rs](src/uncovered.rs) reads what has no successful recorded case, and [src/export.rs](src/export.rs) writes the saved report. An answer that cannot be read must stay "unknown", and the report must never contain paths, inputs, outputs or command lines.
- For changes to the underlying recorder or language support, see the [Rust Anything contribution guide](https://github.com/erkamyaman/rust-anything/blob/main/CONTRIBUTING.md). Mention the CLI version you tested.
- If you adapt another project's work, credit the source and preserve its license notices.

## Open the pull request

Use a branch on your fork and target `main`. Link the issue and explain what changed. List what you verified and what you couldn't test. Include a regression test for a bug fix and a screenshot for a visible change. Remove private paths and data. Update the [desktop guide](docs/rustify.md) and [changelog](CHANGELOG.md) for user-facing changes.

## Share a real port

In [Discussions](https://github.com/erkamyaman/rustify/discussions), share the project if public, the command, mode, tool and case counts. Describe failures and untested behavior too. Tell us whether you used a live agent or a local adapter.

## License and conduct

Unless you explicitly state otherwise, contributions you submit for inclusion in Rustify are licensed under the [MIT License](LICENSE) without additional terms. Everyone taking part is expected to follow the [code of conduct](CODE_OF_CONDUCT.md).
