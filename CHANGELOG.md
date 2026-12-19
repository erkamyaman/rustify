# Changelog

## Unreleased

- Choosing a folder on Assess now stays on Assess. The Pro key, recent runs and window layout are kept, and trust is still cleared for a new project.
- A measurement belongs to one folder and one command. Numbers no longer stay on screen next to another command or arrive under another project.
- Measure can be stopped. Stop, for measurements and ports, now also ends programs that Rust Anything started in their own process group. Before this, the workload could keep running after Stop.
- Assess says that the command runs in your real project folder, and that it starts once, or twice for a whole app.
- Functions that Rust Anything keeps in the original are no longer shown as portable. A blocked row says why.
- Assess shows the free verdict, its reason and its class above the table, from one run of your command. This, and the project list, need a Rust Anything version newer than 6.3.0. Older versions still measure, and the page says what is missing.
- Added Port this on each portable row. It fills in the folder, command and function on New port and leaves trust unticked.
- A folder without Git or without a commit, or a missing tool, is reported when you choose the folder, with the step that fixes it.
- Added Several projects on Assess: choose a folder, see your projects without running them, approve a command for each, and measure them one at a time. Results are kept on your computer.
- Added a guide for the first visit. You can skip it and open it again from Assess.
- Added a queue on Runs: port several recommended or experimental functions one after another, each in its own copy. One failure does not stop the others. You can stop one or all, and move copies to the trash. After a restart nothing starts by itself.
- Score with Pro also sends which listed functions never ran inside each other (`apart`), when the profile knows it. Show what is sent prints it.
- Measuring now finds tools in the same folders as a port, also when Rustify was opened from Finder.
- The target must be above 1.
- Score with Pro no longer adds up the time of functions that call each other. Assess now sends each function's own time and the time it spends inside the other listed functions, and a plan shows a range such as 20-60% of the run when the overlap is not known. Before this, nested functions could look worth porting when they were not.
- Results now say what was compared. "Verified and enabled in the copy" is now "Matched and switched on in the copy", and "Verification passed" is now "Recorded calls matched".
- Added a New inputs line to matched runs. It says how many inputs outside the recording were tried, or that none were, which is the usual result for Go, Java and Ruby ports. Copy summary includes it.
- Added the list of claims with their evidence level when the installed Rust Anything version returns them. A check that did not run is shown as unknown.
- A run is no longer shown as a match when the gate reports a failed claim.
- Saved runs now keep their stage and counts. Runs saved by an older Rustify still open.
- Fixed runs on Windows stopping at the Git clone step with "hostname contains invalid characters".
- Added tests that a linked Git worktree supplies its own checked-out commit to the run copy, and a clear message when the worktree's main repository is gone.
- Added a warning under the run result that names Git submodules left empty in the project copy. Rustify does not fetch them.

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
