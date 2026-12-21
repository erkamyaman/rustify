# Your first desktop UI change

This walkthrough takes you from a clean checkout to a pull request that changes one screen. You need no model account and no coding tool.

## 1. Build from a clean checkout

Install Git and stable Rust with Cargo, rustfmt and Clippy. On Linux also install `libwayland-dev` and `libxkbcommon-dev`.

```sh
git clone https://github.com/<you>/rustify.git
cd rustify
cargo build --locked
```

The first build downloads and compiles the UI libraries, so it takes a few minutes. Later builds only rebuild Rustify.

## 2. Make a local fixture

Copy the example project outside the repository and give it one commit. Rustify needs a Git project with a commit.

```sh
cp -R demo ../rustify-example
cd ../rustify-example
git init
git add main.py calc.py
git commit -m "Add score workload"
cd ../rustify
```

## 3. Run the app without a provider

```sh
cargo run --locked
```

Choose `../rustify-example`, enter `python3 main.py` as the workload, approve it and choose **Task only**. Rustify writes `TASK.md` and stops. No model is called. Check the page you want to change, then press `Ctrl+1`, `Ctrl+2`, `Ctrl+3`, `Ctrl+5` or `Ctrl+,` (`Cmd` on a Mac) to visit the other pages.

Whole app mode and the integration tests also need the [Rust Anything CLI](https://github.com/erkamyaman/rust-anything/releases/tag/v6.1.0) on PATH. A UI-only change does not.

## 4. Change one screen

The screens live in [src/main.rs](../src/main.rs):

- `Form::view` lays out the sidebar, the page and the status bar.
- `port_page`, `assess_page`, `runs_page`, `tools_page` and `preferences` draw one page each.
- `Form::update` handles every `Action`. Add a new button as an `Action` variant, draw it in the page function and handle it in `update`.

Keep the change to one page where you can, and reuse the existing colors, fonts and spacing helpers instead of adding new ones.

## 5. Render the screens without opening the app

Set `RUSTIFY_LIGHT=1` to capture light mode in a separate empty folder. Leave it unset to capture dark mode.

The ignored test `render_screens` draws the main states (such as empty, filled, done, busy, runs, tools, settings and assess) at 1180 by 806 pixels. Point it at an empty folder to get one PNG per state, named like `done-tiny-skia.png`:

```sh
mkdir ../rustify-shots
RUSTIFY_SNAPSHOTS="$PWD/../rustify-shots" cargo test --locked render_screens -- --ignored
```

Open the PNGs for the page you touched. If your change needs a state that is not drawn yet, add it to the test with example values only.

## 6. Run the checks

These are the same three checks CI runs on Linux, macOS and Windows:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## 7. Open the pull request

- Link the issue and say what changed on screen and why.
- Attach before and after screenshots of the page you changed, taken from the real app or from `render_screens`. Use the example project. Crop out or avoid private paths, names and data.
- Add a line under **Unreleased** in the [changelog](../CHANGELOG.md). Update the [desktop guide](rustify.md) if the visible behavior changed.
- List what you could not check, such as another operating system or a screen reader, in the "Not verified" section. The published build targets Apple Silicon, so say whether you ran on a Mac.

The [contribution guide](../CONTRIBUTING.md) covers the rest.
