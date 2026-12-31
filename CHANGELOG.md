# Changelog

## Unreleased

- Added a smoke test of the Linux archive under X11 and Wayland to the Desktop builds workflow, and listed the packages the Linux build needs. Dropping a folder on the window works under X11 only.
- Fixed the package check failing to compare file lists under some locales (seen with `en_US.UTF-8` on Ubuntu 26.04).

## [0.4.1](https://github.com/erkamyaman/rustify/releases/tag/v0.4.1)

- Updated the bundled Rust Anything CLI to 6.4.0, which fixes [seven security issues](https://github.com/erkamyaman/rust-anything/releases/tag/v6.4.0). The Linux and Windows builds use it too.

## [0.4.0](https://github.com/erkamyaman/rustify/releases/tag/v0.4.0)

- Choose System, Light or Dark in **Settings → Display → Appearance**. Rustify saves the choice locally and keeps your existing font settings.
- Updated the bundled Rust Anything CLI to 6.3.0.

- Added a check of the free space on the run folder's disk before copying a project. If the conservative estimate does not fit, the run stops with both sizes and nothing is copied. An unknown estimate does not block a run.
- Added a macOS build to the Desktop builds workflow. With the signing secrets set it signs the app with Developer ID, notarizes and staples it, then checks the app extracted from the zip with Gatekeeper; without them it builds the ad hoc signed app and says so. `package-mac.sh` signs for distribution when `RUSTIFY_SIGN_IDENTITY` is set and still needs no credentials otherwise. Pull request checks never get the secrets.
- Fixed Show whitespace missing when the only hidden difference was the final newline (#181 by @x7).
- Fixed Compare source and port when Rust Anything reports the crate folder as a relative path (#180 by @x7).
- Copy summary now keeps the speed line when the port was slower than the original (#179 by @x7).
- Fixed the window layout not being saved when the settings folder did not exist yet (#182 by @x7).
- Assess no longer reads comment lines in go.mod as dependencies (#178 by @x7).
- Whole CLI and HTTP runs now say which commands, flags, environment variables or routes have no successful recorded case, also after Task only. Before this, a port that lacked a whole command could show 11/11 with no hint. The result itself does not change. When Rust Anything cannot list them, the line says unknown. **Copy case lines** copies a starting point for each one.
- Added **Save report…** to the run report and to an opened run in Runs. It writes one Markdown file with the result, commit, versions, comparison rules and what is not known. Command lines, inputs, outputs, file paths and route names are left out.
- Saved runs now keep the commit, the Rust Anything and Rustify versions, the time, the JSON comparison setting and the checks of the gate.
- Score with Pro no longer adds up the time of functions that call each other. Assess now sends each function's own time and the time it spends inside the other listed functions, and a plan shows a range such as 20-60% of the run when the overlap is not known. Before this, nested functions could look worth porting when they were not.
- Results now say what was compared. "Verified and enabled in the copy" is now "Matched and switched on in the copy", and "Verification passed" is now "Recorded calls matched".
- Added a New inputs line to matched runs. It says how many inputs outside the recording were tried, or that none were, which is the usual result for Go, Java and Ruby ports. Copy summary includes it.
- Added the list of claims with their evidence level when the installed Rust Anything version returns them. A check that did not run is shown as unknown.
- A run is no longer shown as a match when the gate reports a failed claim.
- Saved runs now keep their stage and counts. Runs saved by an older Rustify still open.
- Added a Java example that records three calls of a static method with JDK 21 and replays them against a port that used Rust's rounding: Math.round(-2.5) is -2 in Java and -3 in Rust, so one case fails until the adapter rounds halves up.
- Added a Go CLI example with JSONL cases for normal calls and invalid arguments, and a lenient build that exits with 0 on errors so the replay shows it caught as a status (2→0) mismatch (#171 by @cykaan).
- Added a test that records, replays and reopens a project under a path with Turkish letters, spaces and an emoji, and documented that case file names keep only ASCII while arguments stay unchanged (#167 by @cykaan).
- Added a test pinning how replay handles binary data: output that is not valid UTF-8 is kept and compared byte for byte so a lossy conversion fails, and stdin that cannot be expressed in JSONL is refused with a clear error. The limits are documented (#168 by @cykaan).
- Added a clear stop when the selected JSONL cases file is a Git LFS pointer instead of the data, with the real size and how to run git lfs pull. Ordinary text is never reported as LFS data.
- Added the expected and actual exit status to the first replay mismatch of a CLI case, with stdout and stderr differences listed separately beneath it. A status-only mismatch now shows both statuses.
- Added a Show duplicate cases button under a CLI run result that lists each omitted case and the case it repeats. The names stay out of Copy summary (#132 by @cykaan).
- Kept a line per repair attempt in the run report, with each attempt's build or replay verdict and the folder of its report, so a failed first attempt stays visible after a later one succeeds (#148 by @cykaan).
- Added Previous failure and Next failure to the whole-app result so every failed replay case can be compared in order, each with its own expected and actual values and with the input hidden again on every switch (#156 by @cykaan).
- Added a check that flags a cases file written for the other mode (HTTP request rows in a CLI run, or CLI argument rows in an HTTP run) with the line, case name and the fix, before recording starts.
- Added a warning before a whole CLI run without a cases file: one invocation can miss most of the CLI. It links to the case examples and clears once a file is entered (#133 by @cykaan).
- Added a still running bar when the system asks for reduced motion (or RUSTIFY_REDUCE_MOTION=1). The stage and elapsed time stay visible and keep updating.
- Added an opt-in setting, Remember my coding tool, that keeps the selected built-in tool between launches. Only the tool's name is saved, never approval or a local adapter command, and a tool that is no longer on PATH falls back to Task only with a note.
- Added a recheck of the project's commit just before copying. If a branch switch or a new commit moved it after you ticked the trust box, nothing is copied, the new commit is shown and you approve again.
- Added a Browse… button next to the cases file for whole CLI and HTTP apps. It opens in the project folder, fills the relative path, keeps the old value when cancelled and refuses a file outside the project (#134 by @cykaan).
- Added Save starter CLI cases and Save starter HTTP cases buttons that write a small JSONL template to a new file inside the project and fill the cases field. An existing file is never replaced (#135 by @cykaan).
- Added a label under each tool in the picker: Manual (you share the task) for Task only and DeepSeek, Automated (runs commands) for the others. Manual choices never launch a provider.
- When a run ends, Rustify now shows one system notification with only its outcome, so screen readers announce it without paths, logs or inputs; stopped runs are not announced. It uses osascript on macOS and notify-send on Linux, since the GUI toolkit has no accessibility tree yet (#173 by @cykaan).
- The result now shows Stage times, how long each stage of the run took, marks the stage a failed run ended in as did not finish, and says the times are wall-clock, not a speedup (#158 by @cykaan).
- Added Retry with the same settings for failed runs in Runs. It restores the project, scope, command, cases and built-in tool without the approval, names any newer commit in the project, and starts a fresh run folder on confirmation (#155 by @cykaan).
- Whole-app runs can set Run in folder, a relative folder inside the project where the command starts and the cases are recorded, for packages in a monorepo. Paths outside the copy, including through links, are refused (#159 by @cykaan).
- Added Where new runs are stored in Settings. A chosen folder is checked for write access when picked and before each run, is kept in storage.json, and existing runs are left where they are (#160 by @cykaan).
- Runs can now show each run's disk use and delete a finished run folder after confirmation. Deletion is limited to Rustify's own port- folders in the runs folder, is refused while a run is active, and never follows links (#161 by @cykaan).
- Added Replay this build again to whole-app runs in Runs. After confirmation it replays the newest built app against its recorded cases in a new recheck folder, without starting a coding tool and without changing the first report (#162 by @cykaan).
- Closing the window during an active run now asks to keep running or stop and close. Stop and close ends the run's process tree and closes only after the run has finished cleaning up; an idle window closes without a prompt (#163 by @cykaan).
- Added Test adapter for local adapters. It sends a synthetic task in an empty temporary folder, stops the adapter's process group after 60 seconds, and shows the exit status, whether standard input was taken in full, the files written and the first output line, without using project files or recorded inputs (#164 by @cykaan).
- Added Compare source and port under a run result. It shows the original file and the generated Rust read-only with their file names, loads them off the UI thread, reads only files inside the run folder, caps each at 200 KB and shortens very long lines (#172 by @cykaan).
- Added a 24 px (150%) text size. Open run folder, Copy report and Copy summary now stay pinned under the report and wrap instead of being cut off, and the approval row no longer clips its message; a test checks them at 150% in the smallest window (#166 by @cykaan).
- The port form can be used from the keyboard. Tab and Shift+Tab move through folder, mode, command, cases, coding tools, approval and run with a visible ring, Space or Enter selects, and approval stays a separate explicit step (#165 by @cykaan).
- Added a SHA256SUMS file to the desktop build artifacts, generated from the final archives and verified in the workflow.
- Added an automated HTTP replay test that checks a matching status, a changed status and that servers stop after both runs.
- The Linux and Windows builds bundle Rust Anything 6.3.0. They still downloaded 6.1.0, which has no `worth-it` command.
- Added a test that fails when README and the docs name different bundled Rust Anything versions, or when the workflows download different ones or one older than the published app has. It names the file to update (#116 by @luciertanner).
- Fixed runs on Windows stopping at the Git clone step with "hostname contains invalid characters".
- Added a check of the JSONL cases file before recording starts. A line that is not valid JSON or not an object is reported with the file name and 1-based line number, without repeating the line.
- Added the recorded HTTP routes to the run result of an HTTP server port, grouped by method and path with request counts. Query values, headers and bodies are left out, and a recording that used a single route says so.
- Raised the contrast of text field hints to at least 4.5:1 and made disabled fields and buttons readable (3:1 or more) while still looking different from active ones. A test measures the palette.
- Added a CI job that replays the documented TypeScript example: three recorded cases match, then a changed default makes the replay fail with 2 of 3, and restoring it passes again.
- Added tests that a linked Git worktree supplies its own checked-out commit to the run copy, and a clear message when the worktree's main repository is gone.
- Added a test that fails on broken relative links or heading anchors in the Markdown docs and names the file and line.
- A failed Rust build in a whole app migration now shows the first compiler error and its location in the run report, cut to a safe length. The full output stays in run.log and Copy summary leaves the diagnostic out.
- Added separate messages for an HTTP server that exits before it listens and one that keeps running without listening on the port it was given, with a reminder to read the PORT environment variable.
- Added a Preview TASK.md button under a prepared task. It shows the start of the run's TASK.md (whole app or function) as read-only plain text, says when the file is missing and refuses a link that leaves the run folder.
- Added a check of each desktop build archive: the Desktop builds workflow extracts the archive it just made and fails if a file in the manifest (the app, the bundled Rust Anything CLI, licenses, the demo project) is missing, empty or different from the repository copy, if the archive holds anything unlisted, or if the bundled CLI is not the version the workflow downloads.
- Added a CI job that runs the Python function fixture test with the pinned engine: task preparation, a correct port that verifies, and a wrong port that fails the replay, using a local adapter and no provider credentials.
- Added a warning under the run result that names Git submodules left empty in the project copy. Rustify does not fetch them.
- Added a first-contribution walkthrough for desktop UI changes: clean build, local fixture, rendering the screens, checks and screenshots.
- Added a Show whitespace button to the replay mismatch report. It draws tabs, carriage returns and line breaks as visible marks and says when the final newline differs. The recorded files and the comparison are unchanged.
- The Tools page now warns when the Rust Anything on PATH is older than 6.1.0, newer than the 6.x releases Rustify was tested with, or does not report a version it recognizes. The version is read in the background, so a slow or hung executable no longer delays startup.
- Added a line under the coding tool choice that shows the exact executable a launch will use, and any other match on PATH that is not used. It only looks at files and never runs the tool.
- Added a check that Cargo and rustc can run before a step that compiles, with a message for a rustup shim that has no default toolchain. Preparing a task does not need a toolchain and is unchanged.
- Added a workload timeout field for CLI and HTTP ports (whole seconds from 1 to 3600, 30 when empty). It is passed to Rust Anything as `app record --timeout`, which kills a run that does not answer, and a recording that times out now ends with a plain "timed out" result instead of a generic failure. Function ports have no timeout option in Rust Anything and are unchanged.

## [0.3.0](https://github.com/erkamyaman/rustify/releases/tag/v0.3.0)

- Added the Assess page (⌘5): is Rust worth it for this project? Rustify runs a realistic workload once with `rust-anything profile` and shows each portable function's share of the run and its ceiling.
- Added Hot functions, Whole CLI app and HTTP server scopes to Assess. Whole apps also count tracked source files and lines, time the runtime's own startup and measure peak memory.
- Added Score with Pro: with a Rust Anything Pro key, Assess shows a verdict, a realistic speedup range and the token cost of each plan. Only refs, numbers and public package names are sent; Show what is sent prints the request first. The key is kept in the settings folder, readable only by you.
- A running port now updates the screen four times a second instead of every frame, which cut CPU use from about one core to 45 ms per second in a prototype.
- Choosing or trusting a folder reads Git status in the background, so large repositories no longer freeze the window. Run waits until the status for that folder arrives.
- Added optional JSON comparison by value for CLI and HTTP replay. Object key order and formatting can differ while values and array order still matter.
- Added saved interface font and base size settings with a reset button.
- Fixed Stop not ending the running step on Linux, where `kill -TERM -<pid>` from procps 4.0.4 reports success without signalling the process group.

- Added an option to stop after one coding tool attempt on CLI and HTTP ports.
- Added checks that run formatting, Clippy and the tests on Linux, macOS and Windows for every pull request.
- Added a check of the workload command's runtime (Python, Node.js, Go, Ruby, Java) that shows the resolved executable or a missing-runtime hint before a run; other commands run as before.
- Added the short Git commit and a warning about staged, unstaged and untracked files under the chosen project.
- Explained why a newly initialized repository with no commit cannot run and how to make the first commit.
- Added a preview of the executable and each argument under the workload field, with warnings for unmatched quotes and for pipes, redirects or chained commands that would be passed as plain arguments.
- Added the first replay mismatch to the run report of a whole app migration, with the expected and actual values capped in length and the input kept behind a Show input button.
- Fixed missing, malformed and incomplete report.json files being hidden behind a generic result. Rustify now names the problem and points to run.log.
- Added a Copy summary button that shares only the stage, case counts and measured speed, with no paths, prompts or log text.
- Added text marks (Done, Now, Failed, Skipped, Pending) to the workflow stage strip so each step is readable without color.
- Added the MIT license to desktop packaging and documented how to contribute and report security issues.
- CLI run reports now show how many duplicate inputs the recorder omitted.
- Added an Open run folder button on every platform that opens the actual run folder in the file manager, and shows a message if the folder was deleted.
- Added generated and workload call counts next to the replay result, with a warning when no workload calls were captured.
- Added a plain "Performance was not measured" line to verified runs and CLI/HTTP replays that have no speed result, and a separate "Slower than the original" line for measured slowdowns.
- Changed the live progress display to read only the new part of run.log on each update.
- Added a stand-alone TypeScript example that shows a passing replay and a deliberate mismatch.

## [0.2.0](https://github.com/erkamyaman/rustify/releases/tag/v0.2.0)

- Added whole CLI and HTTP server migration, optional JSONL cases and replay against a standalone Rust binary.
- Added up to two repair attempts for failed builds or mismatched replay results. Switching to the new app remains manual.

## [0.1.0](https://github.com/erkamyaman/rustify/releases/tag/v0.1.0)

- Introduced the Apple Silicon desktop app for profiling a workload, preparing a function port and checking it against recorded behavior.
