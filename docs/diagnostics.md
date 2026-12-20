# Troubleshoot a missing tool on macOS

## Compare the two launches

A shell can find commands through aliases, version managers or directories
added by a shell startup file. Opening Rustify from Finder does not start
that shell. The same workload can therefore resolve a different executable
or fail before recording.

1. In Terminal, check the one command you need. Replace `node` with the
   workload runtime or the adapter name. Keep the result local because it
   can contain a user name or a private directory.

   ```sh
   command -v node
   ```

2. Open Rustify from Finder and enter the workload. For `python3`, `python`,
   `node`, `go`, `ruby` and `java`, compare the runtime hint with the
   Terminal result. For a local adapter, check the tool list. A file being
   listed does not prove that it can run.
3. Quit Rustify completely. If you installed the app in Applications,
   launch its executable directly from the same Terminal and repeat the
   check, without running the workload.

   ```sh
   /Applications/Rustify.app/Contents/MacOS/rustify-ra
   ```

If only the Terminal launch works, look at the directory containing the
real executable. Rustify searches absolute directories from the launch
environment. On macOS it also checks `~/.cargo/bin`, `~/.local/bin`,
`/opt/homebrew/opt/rustup/bin`, `/opt/homebrew/bin` and `/usr/local/bin`.
A bundled Rust Anything executable takes priority over an installed copy. The **Tools** page shows the version of the executable it will launch and warns when it is older than 6.1.0, newer than the 6.x releases Rustify was tested with, or prints something that is not a version. The check only runs `rust-anything --version`.

For a custom adapter, place the executable in a searched directory, check
its execute permission and interpreter, and restart Rustify. Enter one
executable name in **Local adapter**, without a path or arguments. Rustify shows the file it will launch under the field, and lists any later match on PATH that it will not use. Reading PATH never runs the tool. If the
command is an alias or shell function, provide an executable wrapper
instead. Keep credentials out of its name and arguments.

## Share a diagnostic safely

Start with **Copy summary**. It copies the recognized result stage, matched
case counts, how many commands, flags or routes have no successful case, and
measured speedup when available. It leaves out paths, prompts and logs.
Review the clipboard before posting and add the launch method, runtime
version and a small synthetic example if useful.

Treat the run folder as private. Its contents depend on the mode and how
far the run got.

| Artifact | What to check |
| --- | --- |
| `run.log` | Tool output, command arguments, compiler diagnostics and local paths |
| `cases.jsonl`, `rust/app-cases/` | Recorded inputs and outputs, request bodies and test data |
| `uncovered.json` | Names of commands, flags, routes and environment variables, with their source files |
| `TASK.md`, `RUSTIFY-PLAN.md` | Prompts, project names, source details and instructions |
| `record.json`, `baseline.json`, `report.json`, `replay-*/result.json` | Case names, expected and actual output, paths and failure details |
| `source/`, `work/` | Copies of the project, including tracked configuration and private code |

Before sharing an excerpt:

- Reproduce with invented values and copy just the lines needed to show the problem.
- Remove credentials, tokens, cookies, user names, private hostnames and absolute paths.
- Check command output, recorded inputs and screenshots for the same details.
- Leave out full environment dumps, shell startup files and run-folder archives.
