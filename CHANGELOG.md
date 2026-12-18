# Changelog

## Unreleased

- Added a Show whitespace button to the replay mismatch report. It draws tabs, carriage returns and line breaks as visible marks and says when the final newline differs. The recorded files and the comparison are unchanged.
- Added the expected and actual exit status to the first replay mismatch of a CLI case, with stdout and stderr differences listed separately beneath it. A status-only mismatch now shows both statuses.
- Added optional JSON comparison by value for CLI and HTTP replay. Object key order and formatting can differ while values and array order still matter.
- Added saved interface font and base size settings with a reset button.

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
