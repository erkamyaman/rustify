---
title: Rustify
description: "Port a function, CLI or HTTP server to Rust and replay recorded cases on Apple Silicon."
---

# Rustify

Rustify brings Rust Anything to the Mac desktop. Choose a Git project and a command. You can prepare a task for review or let your coding tool write Rust in a copy of the project.

## Whole app migration

[Rustify 0.3.0](https://github.com/erkamyaman/rustify/releases/tag/v0.3.0) includes whole CLI and HTTP server migration alongside Function mode.

![Rustify migrating a Python CLI and matching 12 recorded cases](../assets/walkthrough.gif)

The demo uses a deterministic local adapter. Playback timing is edited.

1. Choose **Whole CLI app** or **HTTP server** and a trusted Git project. Rustify clones the latest commit. For a linked Git worktree that is the commit checked out in that worktree, not the main repository's. Git submodules are not fetched: if any are empty in the copy, the run result names their paths so you can initialize them yourself. Make sure the command works in a fresh clone without an install step.
2. Enter the entry point, such as `python3 main.py` or `python3 server.py`. The HTTP server must listen on the port specified by the `PORT` environment variable.
3. Optionally enter a committed path like `cases.jsonl` relative to the project root. Add examples of normal operations and failures. Without examples, coverage may be as narrow as one invocation.
4. Choose a coding tool, approve the command and click **Migrate app and replay**. **Task only** stops after recording and writing the plan and task.
5. Click **Open run folder**. Inspect `work/rust-port`, the numbered replay folders and the report before integrating anything.

Select **Compare JSON by value** for a CLI or HTTP server when output formatting can change. For example, `{"a":1,"b":2}` and `{"b":2, "a":1}` match. Changed values and reordered arrays still fail. Rustify uses Rust Anything’s `--normalize key-order` during recording and reuses the recorded rules for each replay. Other text uses the usual checks. Leave the box off when formatting matters. Switching projects or modes clears the selection.

Select **Stop after one attempt** to review the first build failure or replay mismatch yourself. Rustify calls the coding tool once and skips automatic repairs. A successful build still runs through replay. This setting applies to CLI and HTTP ports for the current session.

For a CLI, put one object per line in the cases file.

```jsonl
{"name":"two-words","args":["hello","world"]}
{"name":"empty","args":[],"stdin":""}
```

If two CLI inputs have the same arguments, stdin, environment and files, changing the name alone does not add a case. Rustify shows how many duplicate inputs the recorder omitted. Open `record.json` to see which cases they repeat.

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

A match covers the recorded cases for one entry point. Review the code for missing features, runtime dependencies and side effects. Test your database, external services, static assets and other entry points separately. GUI automation and automatic replacement of the original application are outside this workflow.

Use disposable data. Clones are not security sandboxes. The original command runs repeatedly, and generated code, dependencies and build scripts run with your permissions. Your coding tool may send source, command arguments and replay differences to its provider. Keep credentials and production data out of the run.

## Assess a project

![Rustify measuring a Python project, scoring it with Pro, then assessing it as a whole CLI app](../assets/assess.gif)

The frames are rendered from an earlier version of Rustify's views with sample data.

On a first visit Rustify opens here with a short guide: find the tools, choose a folder, look, measure, prepare a task. A step is marked done when it is true, not when you click it. **Skip** closes the guide and **Show the guide** opens it again.

1. Open **Assess** (⌘5) and choose a trusted project folder.
2. Enter the command that runs a realistic workload, such as `python3 bench.py`, and a target speedup, such as 1.3.
3. Pick **Hot functions**, **Whole CLI app** or **HTTP server**, then click **Measure**. The command runs in your real project folder with your permissions. If it writes files, it writes them there. It starts once, or twice for a whole app: the second start reads peak memory. **Stop measuring** ends it and the programs it started.
4. Read the verdict and its reason first. Below it is each function's share of the run and its ceiling: the most the whole run could speed up if that function took no time. A real port lands below it. A blocked row says why.
5. Click **Port this** to open New port with the folder, command and function filled in. Nothing starts until you tick trust there.
6. With a [Pro](https://rustanything.ai/pro#worth-it) key, click **Score with Pro** for a realistic speedup range and the token cost of each plan. **Show what is sent** prints the request first: refs, numbers and public package names only.
7. Click **Copy report** to keep the result with real function names.

The [free verdict](https://rustanything.ai/docs/concepts/worth-it) and the project list need a Rust Anything version newer than 6.3.0. With an older version Rustify still measures and says what is missing. Changing the folder or the command clears the numbers, because they belong to that one run.

When you choose a folder, Rustify says at once if it is not a Git project, has no commit or if a tool is missing, and shows the step that fixes it.

### Several projects

1. Choose **Several projects** and a folder that holds your projects. Rustify reads file names and source code. It runs nothing from them, writes nothing into them and sends nothing.
2. Each row shows the language, a class with its reason, and the share and ceiling of the best function, or "not measured yet".
3. Tick projects and click **Measure picked projects**. One page shows every folder and its command. Commands found in project files are suggestions: you can edit them, and none is ticked for you. Editing a command removes its tick.
4. The projects are measured one at a time in their real folders. **Stop** ends the current one and skips the rest.

| Class | Meaning |
| --- | --- |
| Recommended | Measured on the current code for at least 300 ms, and one function could reach your target. Worth trying one port. |
| Experimental | It could reach the target, but the code needs a review, the run took 100 to 300 ms, or only several functions together get there. |
| Not a fit | Even all of the project's own code cannot reach the target, the run mostly waits for other programs, or the code has to stay in the original. |
| Not measured yet | No run, a run under 100 ms, or the code changed since. |

The ceiling does not know how often you run a program. Results are kept in `~/Library/Application Support/Rustify RA/results` on macOS. A damaged file is kept, named on the page and not used.

### Port several functions

Open **Details** on a project, tick recommended or experimental functions and click **Port picked functions**. One page lists the folder, function, command and coding tool of every port before you approve them.

The ports then run one after another on the **Runs** page. Each has its own copy of the latest commit and its own checks. A port that fails does not stop the others. **Stop** ends one, **Stop all** ends the queue. The ports are not tested together, so try them together yourself before you bring more than one into your project.

**Discard copy** moves one copy to the system trash after a question, and **Discard all copies** moves all of them. If the trash is not available, the copy stays. Rustify only discards its own run folders. "Your project was not changed" appears when Git shows the same commit and files before and after the run. It does not cover files that Git ignores.

If Rustify closes during the queue, that port is shown as interrupted, without a result. Nothing starts again by itself.

### Rustify and Pro

- **Free:** measuring, the verdict and its classes, the project list, the queue, porting, recording and replay all run locally without a key.
- **With a key:** paste it into **Pro key** on the Assess page and click **Save key**. Rustify keeps it in your settings folder (`~/Library/Application Support/rustify/pro-key` on a Mac), readable only by you. **Forget key** deletes it.
- **What leaves your computer:** only when you click **Score with Pro**, Rustify sends the key and a request with refs (u1, d1...), numbers, which refs ran inside each other or never did, and public package names to `mcp.rustanything.ai`. **Show what is sent** prints it first.
- **Coding tools:** if you added the Pro server to Claude Code or Codex for your user ([Pro setup](https://rustanything.ai/pro/setup)), the tool Rustify starts for a port can use it too.

## Source languages

In Function mode, Rustify uses the command you enter to identify the source language. Install the matching runtime before running your project.

| Source languages | After the recorded calls match and the gate passes |
| --- | --- |
| Python, JavaScript, TypeScript | Rust Anything can enable the port in the copy if it passes the checks and runs at least as fast as the original. |
| Go, Java, Ruby | The run stops there. The report says when no new inputs were tried. Follow it to try the shadow module. |

## Desktop platforms

Rustify is available for **macOS on Apple Silicon**. Windows and Linux versions are planned. The Rust Anything CLI is available separately.

## Install on Mac

[Download Rustify 0.3.0 for Apple Silicon](https://github.com/erkamyaman/rustify/releases/download/v0.3.0/Rustify-0.3.0-macOS-arm64.zip). Compare the zip with [SHA256SUMS](https://github.com/erkamyaman/rustify/releases/download/v0.3.0/SHA256SUMS), unzip it and move Rustify.app into Applications. This build is ad hoc signed and has no Apple notarization. If macOS blocks it, build from the repository with Cargo.

The app includes Rust Anything 6.2.0 with the `worth-it` command. Install Git, Rust with Cargo, Clippy and rustfmt, and the runtime for your project. Start with Python 3 for the example below.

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
2. Select **Task only**, review the command and confirm that you trust the project. Click **Prepare Rust task**. Read the generated TASK.md in the run folder.
3. To try a port, select a configured Claude Code, Codex or OpenCode CLI. You can also choose **Local adapter** and enter one executable name on PATH. It must accept the task on standard input and write src/port.rs. Keep secrets out of the workload and adapter name.
4. Confirm the tool and click **Port and check**. Keep Rustify open during the run. Each run starts from the latest commit in a new copy.

### Replay a TypeScript function from the CLI

Use [Rust Anything 6.1.0](https://github.com/erkamyaman/rust-anything/releases/tag/v6.1.0), Node.js 24 with npm, and Rust 1.97 or newer with Cargo and the platform C build tools. No desktop app, model account or coding agent is needed. The first run may download build dependencies.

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

### Replay a Ruby function with a local adapter

The [Ruby example](../examples/ruby/README.md) shows how a local executable
receives a prompt, updates a bridge and handles a second attempt. Replay
`nil`, an empty string and a name against a deliberately incorrect port,
then check the correction with the same three cases.

## Choose a handoff

Select DeepSeek to prepare a task for manual sharing. No DeepSeek request is made. Use Task only for Gemini or Antigravity. Read the task and remove any private material before sharing it.

Open **Settings** to choose Mona Sans, System sans or IBM Plex Mono and a base size of 14, 16, 18 or 20 px. Changes apply immediately. Rustify saves the font and size in `rustify/display.json` under your user configuration directory. Commands and logs keep their fixed-width font and scale with your chosen size. **Reset font** restores Mona Sans at 16 px.

You can also show or hide the workflow stages and live log for this session. The tool list checks for files on PATH. It does not verify sign-in or run commands.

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

**Replay mismatch** means at least one result differed. When a whole app migration ends with an incomplete replay, the run report names the first failing case with its expected and actual values (cut at 300 characters); the input is hidden until you press Show input. Check the failing input before changing the implementation. If every call matched but the port was slower, Rust Anything leaves the port off. Try a larger unit of work to reduce the cost of crossing the language boundary.

Use **Copy report** to save the result, or **Copy summary** to share only the stage, case counts, the new inputs line and measured speed, with no paths or log text. On macOS, copies and logs live in `~/Library/Application Support/Rustify RA/ports`. Review logs for sensitive information before sharing. Remove old copies when finished.

## Troubleshooting

[Compare Finder and Terminal tool lookup and review run artifacts before sharing](diagnostics.md).

## What can run

Only open trusted source projects. The workload and your chosen tool run with your permissions. They can read files outside the copy. Your agent may send code to a provider and incur charges. Task only still executes the workload.

The copy excludes uncommitted changes, untracked dependencies and initialized submodules. If a command fails, first check that it works in a fresh clone. Use a direct command with arguments. Shell pipes and redirection are unavailable.
