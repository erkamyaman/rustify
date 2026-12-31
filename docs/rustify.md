---
title: Rustify
description: "Port a function, CLI or HTTP server to Rust and replay recorded cases on Apple Silicon."
---

# Rustify

Rustify brings Rust Anything to the Mac desktop. Choose a Git project and a command. You can prepare a task for review or let your coding tool write Rust in a copy of the project.

## Whole app migration

[Rustify 0.4.1](https://github.com/erkamyaman/rustify/releases/tag/v0.4.1) includes whole CLI and HTTP server migration alongside Function mode.

![Rustify migrating a Python CLI and matching 12 recorded cases](../assets/walkthrough.gif)

The demo uses a deterministic local adapter. Playback timing is edited.

1. Choose **Whole CLI app** or **HTTP server** and a trusted Git project. Rustify clones the latest commit. For a linked Git worktree that is the commit checked out in that worktree, not the main repository's. Before copying, Rustify compares a conservative size estimate (twice the committed files per copy, each rounded up to whole 4 KB blocks, two copies for a whole app, plus 16 MB) with the free space on the disk that holds the run folder, and stops with both sizes if the copy would not fit. If the project's commit changes after you confirm trust (a branch switch or a new commit), Rustify copies nothing, shows the new commit and asks you to confirm again. Git submodules are not fetched: if any are empty in the copy, the run result names their paths so you can initialize them yourself. Make sure the command works in a fresh clone without an install step. Project and run folders may contain spaces, Turkish letters or emoji. Case names are kept in file names as ASCII only (`şehir` is saved as `ehir`), while their arguments are stored unchanged.
2. Enter the entry point, such as `python3 main.py` or `python3 server.py`. The HTTP server must listen on the port specified by the `PORT` environment variable. If it hard-codes a port, the run stops with "Server did not listen on the PORT it was given"; if the process exits first, the message is "Server exited before it started listening" and run.log holds its error. In a monorepo, set **Run in folder** to the package's folder relative to the project root, such as `packages/api`. The command and the recorded cases then live there; folders outside the project, including through links, are refused.
3. Optionally enter a committed path like `cases.jsonl` relative to the project root, or click **Browse…** to pick it inside the project. A file outside the project folder is refused because the run copy would not contain it. Add examples of normal operations and failures. A case's `stdin` is JSON text and is sent as UTF-8, so it can hold NUL and any Unicode character but not raw non-UTF-8 bytes; an invalid escape such as a lone `\udc80` is refused when recording. Output that is not valid UTF-8 is saved and compared byte for byte, so a port that converts it lossily fails the replay. Without examples, coverage may be as narrow as one invocation. If the file is a Git LFS pointer instead of the data, the run stops and tells you to run `git lfs pull`; Rustify does not download LFS files.
4. Choose a coding tool, approve the command and click **Migrate app and replay**. **Task only** stops after recording and writing the plan and task.
5. Click **Open run folder**. Inspect `work/rust-port`, the numbered replay folders and the report before integrating anything.

For an HTTP server the run result lists the recorded routes, grouped by method and path with a request count (for example `GET /hello: 21 requests`), and says when every request used one route. Query strings, headers and bodies are not shown.

Set **Timeout** next to the cases field to limit how long one run of the original may take. Enter whole seconds from 1 to 3600; empty means 30. Rust Anything kills a run that does not answer, and Rustify then reports that the recording timed out, so a command that waits for input cannot stall an unattended run. The same limit is used when replaying. Hot-function runs have no timeout option.

The port form works without a pointer: **Tab** and **Shift+Tab** move through the folder button, mode, command, cases, coding tools, the approval box and the run button, with a ring around the current one. **Space** or **Enter** selects it, and **Esc** clears the ring. Approval stays a separate step: moving onto the run button starts nothing, and it only runs once the approval box is checked.

Select **Compare JSON by value** for a CLI or HTTP server when output formatting can change. For example, `{"a":1,"b":2}` and `{"b":2, "a":1}` match. Changed values and reordered arrays still fail. Rustify uses Rust Anything’s `--normalize key-order` during recording and reuses the recorded rules for each replay. Other text uses the usual checks. Leave the box off when formatting matters. Switching projects or modes clears the selection.

Select **Stop after one attempt** to review the first build failure or replay mismatch yourself. Rustify calls the coding tool once and skips automatic repairs. A successful build still runs through replay. This setting applies to CLI and HTTP ports for the current session.

### Write CLI cases

Rustify reads the cases file before recording. If a line is not valid JSON or is not an object, the run stops with the file name and the 1-based line number (blank lines are ignored, and the line itself is not repeated).

For a CLI, put one object per line in the cases file. Without a cases file, Rustify records a single run of the command as entered and shows a warning under the command before you approve it. To start from an example, click **Save starter CLI cases…** (or **Save starter HTTP cases…** for a server). Rustify writes a new file inside the project and fills the cases field; it never replaces an existing file. Edit the cases and commit the file before the run.

```jsonl
{"name":"two-words","args":["hello","world"]}
{"name":"empty","args":[],"stdin":""}
```

If two CLI inputs have the same arguments, stdin, environment and files, changing the name alone does not add a case. Rustify shows how many duplicate inputs the recorder omitted. Click **Show duplicate cases** under the result to list each omitted case and the case it repeats. The names stay out of **Copy summary**, and out of **Copy report** until the list is shown.

Rustify stops before recording when a row clearly belongs to the other mode, for example a `method` and `path` row in a CLI run or an `args` row in an HTTP run, and names the line and case. Rows that are valid for both modes, such as one with only a name, are accepted.

### Record HTTP success and failure cases

Use a pair of requests that exercise the same validation rule. In a checkout
of this repository, select **HTTP server**, enter
`python3 examples/http/server.py` and set the input path to
[`examples/http/cases.jsonl`](../examples/http/cases.jsonl). Choose **Task only**
to check the recording without starting a port. The [example server](../examples/http/server.py)
uses only Python 3's standard library and listens on loopback at `PORT`.

```jsonl
{"name":"double","method":"POST","path":"/double","headers":{"Content-Type":"application/json"},"body":"{\"value\":4}"}
{"name":"reject-text","method":"POST","path":"/double","headers":{"Content-Type":"application/json"},"body":"{\"value\":\"four\"}"}
```

The first request returns HTTP 200 with `{"result": 8}`. The second sends text
instead of an integer and returns HTTP 422 with
`{"error": "expected an integer"}`. The 422 is a successful replay when it
matches the recorded response.

Write one JSON object per line. Give each case a short `name`, use a `path`
such as `/double` and set `method` explicitly for requests other than GET.
`headers` maps header names to strings. Use at most one body field:

- `body` contains text, so quote and escape a JSON payload as shown above.
- `body_base64` carries binary data encoded as base64.
- `body_file` reads bytes from a file. Use a committed fixture relative to
  the inputs file or the project root.

Keep tokens, personal data and production endpoints out of the examples.
Check the recorded statuses and bodies in `source/rust/app-cases/http/`
before reviewing the replay.

Rustify checks the recording against the original before handing the application to your tool in a separate checkout. The tool reads a prompt on stdin and creates a Cargo binary named `rustify-app` under `rust-port`. Rustify builds it in release mode and replays the recorded cases in a fresh folder containing the binary and cases. It can send build errors or replay differences back for up to two repairs. Check `record.json`, `baseline.json`, `run.log` and each replay's `result.json` for details.

### See what the cases do not cover

A port can match every recorded case and still lack a command that no case runs. After recording, Rustify asks Rust Anything (`rust-anything obligations . --evidence --json`) what the source offers and adds a line to the result, also for **Task only**:

```
No successful recorded case for 1 command (bye), 2 flags (--quiet of bye, --shout of hello), 1 environment variable (GREETING).
Cannot tell: 2 positional arguments.
```

A CLI run lists commands, flags and environment variables. An HTTP run lists routes. A case that ended with an error does not count as successful. **Show what is not covered** opens the list, with up to 20 names of each kind, and `uncovered.json` in the run folder keeps it. **Copy case lines** copies one JSONL line for each. They are starting points: replace values such as `<value>` and add required arguments before you use them.

The line never changes the result. The list is read from the source of the whole project, so it can include another program in the same repository, and it may be incomplete. That is why Rustify never says that everything is covered:

| Line | Meaning |
| --- | --- |
| `Not covered: unknown. Rust Anything could not list ...` | The installed version is too old, the command failed or its answer could not be read. Check run.log. |
| `Not covered: unknown. Rust Anything listed no ...` | No command, flag or route was recognized in the source. |
| `Not covered: unknown. Rust Anything found no gap ...` | Everything it could link has a successful case, but the list may be incomplete. |
| `Cannot tell: 2 positional arguments ...` | Rust Anything does not link these to cases, so they may or may not be covered. |

A match covers the recorded cases for one entry point. Review the code for missing features, runtime dependencies and side effects. Test your database, external services, static assets and other entry points separately. GUI automation and automatic replacement of the original application are outside this workflow.

Use disposable data. Clones are not security sandboxes. The original command runs repeatedly, and generated code, dependencies and build scripts run with your permissions. Your coding tool may send source, command arguments and replay differences to its provider. Keep credentials and production data out of the run.

## Assess a project

![Rustify measuring a Python project, scoring it with Pro, then assessing it as a whole CLI app](../assets/assess.gif)

The frames are rendered from Rustify's own views with sample data.

1. Open **Assess** (⌘5) and choose a trusted project folder.
2. Enter the command that runs a realistic workload, such as `python3 bench.py`, and a target speedup, such as 1.3.
3. Pick **Hot functions**, **Whole CLI app** or **HTTP server**, then click **Measure**. Rustify runs the workload once with `rust-anything profile`. It lists each portable function's share of the run and its ceiling: the most the whole run could speed up if that function took no time. For a whole app it also counts the tracked source files and lines, times the runtime's own startup and measures peak memory.
4. With a [Pro](https://rustanything.ai/pro#worth-it) key, click **Score with Pro** for the verdict, a realistic speedup range and the token cost of each plan. **Show what is sent** prints the request first: refs, numbers and public package names only.
5. Click **Copy report** to keep the result with real function names.

Without Pro, run `rust-anything worth-it . -- <workload>` in a terminal for the [free answer](https://rustanything.ai/docs/concepts/worth-it).

### Rustify and Pro

- **Free:** measuring, the ceilings, porting, recording and replay all run locally without a key.
- **With a key:** paste it into **Pro key** on the Assess page and click **Save key**. Rustify keeps it in your settings folder (`~/Library/Application Support/rustify/pro-key` on a Mac), readable only by you. **Forget key** deletes it.
- **What leaves your computer:** only when you click **Score with Pro**, Rustify sends the key and a request with refs (u1, d1...), numbers and public package names to `mcp.rustanything.ai`. **Show what is sent** prints it first.
- **Coding tools:** if you added the Pro server to Claude Code or Codex for your user ([Pro setup](https://rustanything.ai/pro/setup)), the tool Rustify starts for a port can use it too.

## Source languages

In Function mode, Rustify uses the command you enter to identify the source language. Install the matching runtime before running your project.

| Source languages | After the recorded calls match and the gate passes |
| --- | --- |
| Python, JavaScript, TypeScript | Rust Anything can enable the port in the copy if it passes the checks and runs at least as fast as the original. |
| Go, Java, Ruby | The run stops there. The report says when no new inputs were tried. Follow it to try the shadow module. |

## Desktop platforms

Rustify is available for **macOS on Apple Silicon**. Windows and Linux versions are planned. The Rust Anything CLI is available separately.

### Linux build

There is no Linux release yet. The Desktop builds workflow makes a Linux archive, and these packages were found to be needed to run it on Ubuntu 26.04 (other distributions use other names):

| Session | Packages to show the window |
| --- | --- |
| X11 | `libx11-6`, `libx11-xcb1`, `libxcursor1`, `libxi6`, `libxkbcommon-x11-0` |
| Wayland | `libwayland-client0`, `libxkbcommon0` |

**Choose folder** needs a D-Bus session with `xdg-desktop-portal` and a portal backend (tried with `xdg-desktop-portal-gtk`), or `zenity`. Without either, the button does nothing and no message appears. Running a port also needs what the Mac app needs: Git, a Rust toolchain with Cargo, Clippy and rustfmt, and your project's runtime.

Dropping a folder on the window works under X11. It does not work under Wayland, because winit 0.30, which the window toolkit uses, has no Wayland file drop. Use **Choose folder** there.

## Install on Mac

[Download Rustify 0.4.1 for Apple Silicon](https://github.com/erkamyaman/rustify/releases/download/v0.4.1/Rustify-0.4.1-macOS-arm64.zip). Compare the zip with [SHA256SUMS](https://github.com/erkamyaman/rustify/releases/download/v0.4.1/SHA256SUMS), unzip it and move Rustify.app into Applications.

**Rustify 0.4.1 is ad hoc signed.** It has no Apple Developer ID signature or notarization. macOS may block it. If you need a notarized build, wait for a future release.

The app includes Rust Anything 6.4.0 with the `worth-it` command. Install Git, Rust with Cargo, Clippy and rustfmt, and the runtime for your project. Start with Python 3 for the example below. Before a run that compiles, Rustify runs `cargo --version` and `rustc --version`. If a rustup shim has no default toolchain, it says so and suggests `rustup default stable`. Preparing a task only writes files and needs no toolchain.

## Try a function

From the Rustify source folder, create a tiny standalone Git project.

```sh
cp -R demo rustify-example
cd rustify-example
git init
git add main.py calc.py
git commit -m "Add score workload"
```

1. Drop the rustify-example folder into Rustify. Check that the workload reads `python3 main.py`. Leave the function blank for automatic selection.
2. Select **Task only**, review the command and confirm that you trust the project. Click **Prepare Rust task**. Read the generated TASK.md with **Preview TASK.md** under the report (read-only, first 16 KB, refused if it is a link outside the run folder) or in the run folder.
3. To try a port, select a configured Claude Code, Codex or OpenCode CLI. You can also choose **Local adapter** and enter one executable name on PATH. It must accept the task on standard input and write src/port.rs. Keep secrets out of the workload and adapter name. To check an adapter before a migration, press **Test adapter**: Rustify sends it a synthetic task in an empty temporary folder, stops it after 60 seconds, and shows its exit status, whether it took the whole task from standard input, the files it wrote and its first output line. No project files or recorded inputs are used.
4. Confirm the tool and click **Port and check**. Keep Rustify open during the run. Each run starts from the latest commit in a new copy.

### Replay a TypeScript function from the CLI

Use [Rust Anything](https://github.com/erkamyaman/rust-anything/releases/latest) 6.1.0 or newer, Node.js 24 with npm, and Rust 1.97 or newer with Cargo and the platform C build tools. No desktop app, model account or coding agent is needed. The first run may download build dependencies.

From a fresh Rustify clone, build the bridge for the [TypeScript example](../examples/typescript/score.ts) and record only its three [explicit inputs](../examples/typescript/cases.jsonl):

```sh
cd examples/typescript
rust-anything bridge . score.ts --kind napi --out ../../target/typescript-score
rust-anything record ../../target/typescript-score --count 0 --inputs cases.jsonl
```

The optional `bump` defaults to `2` when omitted, but `0` is a valid override. The three calls return `7`, `8` and `5`, respectively. Copy the [example port](../examples/typescript/port.rs) over `../../target/typescript-score/src/port.rs` (`cp` on macOS/Linux, `Copy-Item` in PowerShell), then build and replay:

```sh
rust-anything build ../../target/typescript-score
rust-anything diff ../../target/typescript-score
```

The replay exits with status `0` and reports `3/3 cases match`. To see a failure, change `unwrap_or(2.0)` to `unwrap_or(3.0)` in the **generated crate's** `src/port.rs`, then rerun both commands. The replay exits with status `1` and reports `2/3 cases match`: `score(5)` expected `7` but got `8`. Restore `unwrap_or(2.0)` and rebuild to make the replay pass again. The example only checks these three calls; it does not switch the original TypeScript to Rust.

### Catch a Go CLI that hides its errors

The [Go CLI example](../examples/go-cli/README.md) records normal calls and invalid use of a small command, then replays a build that prints the same errors but exits with `0`. Replay reports the two error cases as `status (2→0)` mismatches.

### Replay a Ruby function with a local adapter

The [Ruby example](../examples/ruby/README.md) shows how a local executable
receives a prompt, updates a bridge and handles a second attempt. Replay
`nil`, an empty string and a name against a deliberately incorrect port,
then check the correction with the same three cases.

### Replay a Java function with a local adapter

The [Java example](../examples/java/README.md) runs a small JDK workload,
records three explicit calls of a `public static` method and replays them
against a port that rounds with Rust's `f64::round`. Java's `Math.round(-2.5)`
is `-2`, Rust's is `-3`, so the replay fails on that call. A second adapter
run fixes the rounding and the same recording matches.

## Choose a handoff

Select DeepSeek to prepare a task for manual sharing. No DeepSeek request is made. The picker labels each tool: **Manual** options (Task only, DeepSeek) only write a task for you to share, while **Automated** options (Claude Code, Codex, OpenCode, a local adapter) launch a program that can run commands. Use Task only for Gemini or Antigravity. Read the task and remove any private material before sharing it.

In **Settings → Display**, choose System, Light or Dark. System follows your desktop appearance. Rustify remembers your selection locally.

Open **Settings → Display** to choose Mona Sans, System sans or IBM Plex Mono and a base size of 14, 16, 18, 20 or 24 px. Changes apply immediately. Rustify saves the font and size in `rustify/display.json` under your user configuration directory. Commands and logs keep their fixed-width font and scale with your chosen size. **Reset font** restores Mona Sans at 16 px. Tick **Remember my coding tool** to keep the chosen Task only, Claude Code, Codex, OpenCode or DeepSeek selection in `rustify/tool.json`. Only the name is saved: approval is asked every time and a local adapter is never stored. If a saved tool is no longer on PATH, Rustify selects Task only and says so.

You can also show or hide the workflow stages and live log for this session. The tool list checks for files on PATH. It does not verify sign-in or run commands.

Text and hints meet the WCAG AA contrast ratio of 4.5:1 in both themes. Disabled buttons and fields stay readable at 3:1 or more and look dimmer than active ones.

While a run is active, a bar moves across the window. If your system is set to reduce motion (Windows animation effects off, macOS Reduce motion on, GNOME animations off), the bar stays still and the stage and elapsed time keep updating. Set `RUSTIFY_REDUCE_MOTION=1` to force this on, or `0` to force it off.

## Read a function result

**Matched and switched on in the copy** means the port gave the same result on every recorded call, passed the gate and was switched on in the copy. **Recorded calls matched** means the same, except that the port was not switched on. Both are test results, not proofs. Other inputs may differ. Review the changes before bringing them into your project.

The **New inputs** line says whether the port was also compared with the original on inputs that were not in the recording:

| Line | Meaning |
| --- | --- |
| `150 tried, no difference reported.` | The gate of this run compared 150 more inputs with the original. |
| `not tried for Go.` | Only the recorded calls were compared. This is the usual result for Go, Java and Ruby. |
| `unknown, Rust Anything did not report them.` | The installed Rust Anything version gave no count, or the gate did not write one. |

When the installed Rust Anything version returns claims, each check is listed with its level: `[measured]`, `[inferred]`, `[tested]`, `[bounded]`, `[proven]` or `[unknown]`. A check that did not run, or that Rustify cannot read, is `[unknown]`. **Rests on** lists what the comparison allowed, such as a float tolerance. If a claim failed or the gate did not answer `matches` while the report says the port matched, Rustify shows no result and points to run.log.

Runs saved by an older Rustify still open in **Runs**, with today's wording and a line saying that new inputs are unknown.

[Check a changing baseline and review one port on a branch](reviewing-replay.md).

**Replay mismatch** means at least one result differed. When a whole app migration ends with an incomplete replay, the run report names the first failing case with its expected and actual values (cut at 300 characters). An exit status difference shows the expected and actual status on its own, followed by up to three other differences (stdout, stderr and so on) for the same case; the input is hidden until you press Show input. Check the failing input before changing the implementation. When more than one case failed, **Previous failure** and **Next failure** move through each of them in report order (up to 200), each with its own expected and actual values; the input is hidden again whenever you switch. If every call matched but the port was slower, Rust Anything leaves the port off. Try a larger unit of work to reduce the cost of crossing the language boundary. When the differing text holds tabs or CRLF line endings, or only the final newline differs, press **Show whitespace** to see them drawn as marks (→ tab, ␍ carriage return, ␊ line break). Recorded cases and replay are not changed.

For larger text, choose a base size up to 24 px (150%) in **Settings**. The result actions stay pinned under the report and wrap onto new lines, and with large text the approval and the run button stack, so nothing is cut off at the smallest window size.

To review the code without leaving Rustify, press **Compare source and port** under the result. It shows the original file (the picked function's file, or the entry file of a whole app) and the generated Rust (`src/port.rs` or `rust-port/src/main.rs`) read-only with their names. Only files inside the run folder are shown, each up to 200 KB with very long lines shortened; a missing file is named instead.

Closing the window during a run asks first: **Keep running**, or **Stop and close**, which stops the run, waits for its processes to end and then closes. The run folder and its log are kept. An idle window closes without asking.

To recheck a whole-app build while investigating a difference, open the run in **Runs** and choose **Replay this build again…**. After you confirm, Rustify runs the newest built `rustify-app` of that run against the cases recorded for it, in a new `recheck-N` folder. No coding tool is started and the run's first report stays as it was.

**Build failed** in a whole app migration shows the first compiler error and where it is in the generated crate (each line cut at 240 characters). Open run.log for the full compiler output. Copy summary leaves the diagnostic out.

When a run ends, Rustify shows one system notification with its outcome, such as *Rustify run finished: Recorded cases matched*, which screen readers read out. It names only the outcome, never paths, logs or inputs, and a run you stopped is not announced. This uses `osascript` on macOS and `notify-send` on Linux; Windows has no notification yet.

Under the result, **Stage times** shows how long each stage took in this run, such as recording, writing Rust and comparing cases. A stage the run ended in without passing is marked *did not finish*. These are wall-clock times on your machine, not a speed comparison.

Use **Copy report** to save the result, or **Copy summary** to share only the stage, case counts, the new inputs line, how many commands, flags or routes have no successful case, and measured speed, with no paths or log text. On macOS, copies and logs live in `~/Library/Application Support/Rustify RA/ports`. Review logs for sensitive information before sharing. Remove old copies when finished: in **Runs**, **Show disk use** lists each run's size, and opening a run offers **Remove this copy…**, which asks before deleting. Only Rustify's own run folders can be deleted there, never while a run is active, and links inside a run are removed without touching what they point to. To keep large copies off your main disk, choose another folder under **Settings → Where new runs are stored**. Rustify checks that it can write there when you choose it and before each run; runs already made stay in the old folder.

### Save the report as a file

**Save report…** writes one Markdown file for a reviewer. You find it next to **Copy report** and on an opened run in **Runs**. It holds the result, the project name, the commit, the Rust Anything and Rustify versions, the number of matching cases, the checks of the gate, whether JSON was compared by value, and what is not known. A fact that was not saved, for example by an older Rustify, reads `unknown`. A run that did not match every case is never written as a match.

The command line, inputs, outputs, file paths and route names are left out. The names of commands, flags and environment variables stay in, so read the file before sharing it.

To try a failed run again, open it in **Runs** and press **Retry with the same settings**. Rustify fills in the project, scope, command, cases and built-in coding tool, tells you if the project has new commits since that run, and leaves the approval off. Confirming starts a new run in its own folder; the old one stays as it was.

## Troubleshooting

[Compare Finder and Terminal tool lookup and review run artifacts before sharing](diagnostics.md).

## What can run

Only open trusted source projects. The workload and your chosen tool run with your permissions. They can read files outside the copy. Your agent may send code to a provider and incur charges. Task only still executes the workload.

The copy excludes uncommitted changes, untracked dependencies and initialized submodules. If a command fails, first check that it works in a fresh clone. Use a direct command with arguments. Shell pipes and redirection are unavailable.
