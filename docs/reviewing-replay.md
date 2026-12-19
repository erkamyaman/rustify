# Review a replay before integrating a port

## Check that the original can repeat itself

Record a tiny CLI whose output includes a timestamp. Run this in a scratch
directory with Python 3.7 or later:

```sh
cat > clock.py <<'PY'
import json
import time

print(json.dumps({"id": "sample", "created": time.time_ns()}))
PY
python3 clock.py > first.json
python3 clock.py > second.json
diff -u first.json second.json
```

The two `created` values differ even though the program never changed.
In **Whole CLI app** mode Rustify replays the original before handing it
off. A difference at that stage belongs to the baseline. Inspect
`baseline.json` before changing the port.

For a repeatable fixture, pass the time into the operation under test.
Use the same value in the recording and in every replay.

```sh
cat > fixture.py <<'PY'
import json

def create(now):
    return {"id": "sample", "created": now}

print(json.dumps(create(1700000000000000000)))
PY
python3 fixture.py > first.json
python3 fixture.py > second.json
diff -u first.json second.json
```

This time the diff should be empty. Use fixed IDs for the same reason.
**Compare JSON by value** tolerates object key order and spacing differences.
It still compares values and array order. Sort a collection only if its
order has no meaning to callers.

A passing replay tells you that the recorded inputs matched under the
selected comparison rules. It says nothing about an untested branch,
a different clock or the effects of writing to a database. Add a case
for the original failure and run the project's own tests.

## Bring one reviewed file back

Open the run folder and confirm the source commit matches the code you
want to update. For a whole app, inspect `work/rust-port/` and its build
files. For a function, find the generated crate under `source/rust/`.
Check the source, dependencies and bindings before building anything.

Suppose your project already tracks `src/score.rs` with the same interface
as a function port whose recorded calls matched. Start at the project root with a clean working
tree. Replace the sample path with the actual run directory and crate.

```sh
run=/path/to/run
candidate="$run/source/rust/score-rs/src/port.rs"
git status --short
git diff --no-index -- src/score.rs "$candidate"
```

Stop if the status lists local work. A diff exit status of 1 means the files
differ. If you want the change, copy just the reviewed module on a branch:

```sh
git switch -c review-score
cp "$candidate" src/score.rs
git diff -- src/score.rs
cargo test
```

Check any required integration or performance tests separately. If the
module needs new dependencies or generated bindings, review those changes
on the branch too. Keep the run's cases, logs and build output outside the
commit.

To discard this sample's **unstaged** change before committing, restore only
the file you copied, then return to the previous branch:

```sh
git restore --worktree -- src/score.rs
git switch -
```
