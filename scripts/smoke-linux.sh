#!/usr/bin/env bash
# Smoke test of the packaged Linux app in a real window:
#   scripts/smoke-linux.sh ARCHIVE x11|wayland [SCREENSHOT_DIR]
# It unpacks the archive into a fresh folder, starts rustify-ra on its own X server (Xvfb and
# openbox) or Wayland compositor (headless sway), and drives it with the keyboard: choose a folder
# in the file dialog, approve, and run Task only. On X11 it also drops a second folder on the
# window and runs that one. A decoy rust-anything is first on PATH; the bundled one must run.
# Everything happens under a temporary HOME.
# The smoke-linux job in .github/workflows/desktop.yml installs the packages it needs.
set -euo pipefail

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

[ $# -ge 2 ] || fail "usage: $0 ARCHIVE x11|wayland [SCREENSHOT_DIR]"
archive="$(realpath "$1")"
session="$2"
shots="$(realpath -m "${3:-smoke-$session}")"
here="$(cd "$(dirname "$0")" && pwd)"
case "$session" in x11 | wayland) ;; *) fail "session must be x11 or wayland" ;; esac

# The portal and its file dialog are started over D-Bus, so give this run a bus of its own.
if [ -z "${SMOKE_WORK:-}" ]; then
  SMOKE_WORK="$(mktemp -d)"
  export SMOKE_WORK
  export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
  export HOME="$SMOKE_WORK/home" XDG_RUNTIME_DIR="$SMOKE_WORK/runtime"
  unset XDG_DATA_HOME XDG_CONFIG_HOME DISPLAY WAYLAND_DISPLAY
  mkdir -p "$HOME/.config/xdg-desktop-portal" "$shots"
  mkdir -m 700 "$XDG_RUNTIME_DIR"
  printf '[preferred]\ndefault=gtk\n' >"$HOME/.config/xdg-desktop-portal/portals.conf"
  export XDG_CURRENT_DESKTOP=smoke XDG_SESSION_TYPE="$session" NO_AT_BRIDGE=1
  trap 'rm -rf "$SMOKE_WORK" 2>/dev/null || true' EXIT
  status=0
  dbus-run-session -- bash "$0" "$archive" "$session" "$shots" || status=$?
  exit "$status"
fi
work="$SMOKE_WORK"

pids=()
cleanup() {
  status=$?
  [ "$status" -eq 0 ] || shot failure || true
  cp "$work"/*.log "$shots"/ 2>/dev/null || true
  for pid in "${pids[@]}"; do kill "$pid" 2>/dev/null || true; done
}
trap cleanup EXIT

# Waits until the command succeeds: wait_for SECONDS DESCRIPTION COMMAND...
wait_for() {
  local end=$((SECONDS + $1)) what="$2"
  shift 2
  until "$@" >/dev/null 2>&1; do
    [ "$SECONDS" -lt "$end" ] || fail "timed out waiting for $what"
    sleep 0.2
  done
}

# ---- the two sessions ------------------------------------------------------------------------

if [ "$session" = x11 ]; then
  export DISPLAY=:99
  Xvfb "$DISPLAY" -screen 0 1600x1000x24 -nolisten tcp >"$work/xvfb.log" 2>&1 &
  pids+=($!)
  wait_for 20 "the X server" xdpyinfo
  openbox >"$work/openbox.log" 2>&1 &
  pids+=($!)
  wait_for 20 "the window manager" sh -c "xprop -root _NET_SUPPORTING_WM_CHECK | grep -q 'window id'"

  shot() { import -window root "$shots/$1.png"; }
  window() { xdotool search --onlyvisible --name "^$1\$" | head -1 | grep .; }
  focused() { [ "$(xdotool getactivewindow getwindowname)" = "$1" ]; }
  move_window() { xdotool windowmove "$(window "$1")" "$2" "$3"; }
  key() {
    case "$1" in
      shift+Tab) xdotool key shift+Tab ;;
      *) xdotool key "$1" ;;
    esac
  }
  type_text() { xdotool type --delay 30 "$1"; }
  select_all() { xdotool key ctrl+a; }
else
  printf '%s\n' \
    'xwayland disable' \
    'output HEADLESS-1 resolution 1600x1000' \
    'default_border none' \
    'for_window [title=".*"] floating enable' >"$work/sway.conf"
  WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    sway -c "$work/sway.conf" >"$work/sway.log" 2>&1 &
  pids+=($!)
  wait_for 20 "the compositor" sh -c "ls '$XDG_RUNTIME_DIR'/sway-ipc.*.sock '$XDG_RUNTIME_DIR'/wayland-1"
  SWAYSOCK="$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock)"
  export SWAYSOCK WAYLAND_DISPLAY=wayland-1
  # A headless seat has no keyboard. This idle virtual one stays for the whole run, so the app
  # binds the keyboard once and no key is lost.
  wtype -s 3600000 >"$work/wtype.log" 2>&1 &
  pids+=($!)

  shot() { grim "$shots/$1.png"; }
  nodes() { swaymsg -t get_tree | jq -e --arg name "$1" "[.. | objects | select(.name? == \$name and .pid? != null)] | $2"; }
  window() { nodes "$1" 'length > 0'; }
  focused() { nodes "$1" 'any(.focused)'; }
  move_window() { swaymsg "[title=\"^$1\$\"] move position $2 $3" >/dev/null; }
  # Each wtype call brings its own keymap, and GTK 3 (the file dialog) does not find the last key of
  # a keymap when it matches its shortcuts, so Return or ctrl+a alone do nothing there. A Shift press
  # after the key keeps the key that matters from being last.
  key() {
    case "$1" in
      shift+Tab) wtype -M shift -k Tab -k Shift_L -m shift ;;
      *) wtype -k "$1" -k Shift_L ;;
    esac
  }
  type_text() { wtype -d 30 -- "$1"; }
  select_all() { wtype -M ctrl -k a -k Shift_L -m ctrl; }
fi

gone() { ! window "$1" >/dev/null; }

# The bus was started before the display existed. Without this the portal cannot open its dialog.
dbus-update-activation-environment DISPLAY WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_TYPE

# Waits until the screen stops changing and differs from the picture named $1.
settled() {
  local end=$((SECONDS + 30))
  while :; do
    shot settle-a
    sleep 0.5
    shot settle-b
    if cmp -s <(pixels settle-a) <(pixels settle-b) && ! cmp -s <(pixels settle-b) <(pixels "$1"); then
      rm "$shots/settle-a.png" "$shots/settle-b.png"
      return
    fi
    [ "$SECONDS" -lt "$end" ] || fail "the window did not update"
  done
}
# PNG files carry a timestamp, so compare the pixels.
pixels() { convert "$shots/$1.png" -depth 8 rgba:-; }

# ---- the package, the decoy and two projects ---------------------------------------------------

mkdir "$work/app" "$work/decoy"
tar xzf "$archive" -C "$work/app"
app="$work/app/rustify-ra"
bundled="$work/app/rust-anything"
[ -x "$app" ] && [ -x "$bundled" ] || fail "the archive has no rustify-ra and rust-anything"

# It logs each call, reports a version of its own and hands the rest to the bundled one, so that a
# run which used it still finishes and is caught at the end.
cat >"$work/decoy/rust-anything" <<EOF
#!/bin/sh
echo "\$*" >>"$work/decoy.log"
[ "\$1" != --version ] || { echo "rust-anything 6.4.99"; exit 0; }
exec "$bundled" "\$@"
EOF
chmod +x "$work/decoy/rust-anything"
export PATH="$work/decoy:$PATH"
[ "$(command -v rust-anything)" = "$work/decoy/rust-anything" ] || fail "the decoy is not first on PATH"

for name in "picked project" "dropped project"; do
  cp -R "$here/../demo" "$work/$name"
  # With .git as the only folder, the file dialog would complete the typed path into it.
  mkdir "$work/$name/src"
  git -C "$work/$name" init -q
  git -C "$work/$name" add main.py calc.py
  git -C "$work/$name" -c user.name=smoke -c user.email=smoke@example.invalid commit -qm "Add score workload"
done
picked="$work/picked project"
dropped="$work/dropped project"
runs="$HOME/.local/share/Rustify RA/ports"

# ---- 1. it starts and shows a window ----------------------------------------------------------

(
  cd "$work/app"
  exec strace -f --seccomp-bpf -qq -e trace=execve -o "$work/execve.log" ./rustify-ra
) >"$work/app.log" 2>&1 &
pids+=($!)
wait_for 60 "the Rustify window" window Rustify
move_window Rustify 0 0
wait_for 10 "Rustify to have the focus" focused Rustify
shot blank-start
convert -size 1600x1000 xc:black "$shots/black.png"
settled black
rm "$shots/black.png" "$shots/blank-start.png"
if [ "$session" = wayland ]; then
  nodes Rustify 'all(.shell == "xdg_shell")' >/dev/null || fail "Rustify is not a Wayland client"
fi
shot 1-started
echo "OK: the packaged app started and shows a window ($session)"

new_run() { find "$runs" -name rustify-run.json -newer "$work/marker" | head -1; }
# Whether there are more than $1 runs and the new one is written to its end.
run_recorded() {
  [ "$(find "$runs" -name rustify-run.json | wc -l)" -gt "$1" ] && jq -e .result "$(new_run)"
}

# Enters the command, approves the chosen folder and runs Task only, all by keyboard. Escape drops
# the keyboard focus; then Tab goes Folder, Function, Whole CLI app, HTTP server, command field.
# From the field, six times Shift+Tab goes back round to the approval box; Space ticks it and Tab
# moves on to Run.
run_task_only() {
  local project="$1" label="$2" before end
  before="$({ find "$runs" -name rustify-run.json 2>/dev/null || true; } | wc -l)"
  shot "$label-folder"
  key Escape
  for _ in 1 2 3 4 5; do key Tab; done
  select_all
  type_text "python3 main.py"
  for _ in 1 2 3 4 5 6; do key shift+Tab; done
  key space
  key Tab
  shot "$label-approved"
  # Run does nothing until the project has been read, so press again if no run appears.
  end=$((SECONDS + 60))
  until [ -n "$(find "$runs" -maxdepth 1 -name 'port-*' -newer "$work/marker" 2>/dev/null)" ]; do
    [ "$SECONDS" -lt "$end" ] || fail "Task only did not start for $project"
    key Return
    sleep 2
  done
  wait_for 300 "Task only to finish for $project" run_recorded "$before"
  local run_json
  run_json="$(new_run)"
  jq -r '.project, .tool, .rust_anything, .result' "$run_json"
  jq -e --arg project "$project" '.project == $project and .tool == "Task only"
    and (.result | startswith("Task prepared"))' "$run_json" >/dev/null ||
    fail "the run is not a prepared task for $project"
  RAN_VERSION="$(jq -r .rust_anything "$run_json")"
  shot "$label-done"
}

# ---- 2. the folder picker, by keyboard ---------------------------------------------------------

dialog="Choose a trusted Git project"
shot before-picker
key Tab
key Return
wait_for 60 "the folder dialog" window "$dialog"
wait_for 10 "the folder dialog to have the focus" focused "$dialog"
shot before-typing
# "/" opens the location bar of the GTK dialog. Wait for it before typing the rest of the path, or
# its first letters can get lost.
type_text /
settled before-typing
shot location-bar
type_text "${picked#/}/"
settled location-bar
rm "$shots/location-bar.png"
shot 2-dialog
key Return
if ! (end=$((SECONDS + 5)); until gone "$dialog"; do [ "$SECONDS" -lt "$end" ] || exit 1; sleep 0.2; done); then
  # The first Return can only enter the folder; the second one chooses it.
  key Return
  wait_for 20 "the folder dialog to close" gone "$dialog"
fi
wait_for 10 "Rustify to have the focus again" focused Rustify
settled before-picker
rm "$shots/before-picker.png" "$shots/before-typing.png"
touch "$work/marker"
run_task_only "$picked" 2-picked
echo "OK: the folder dialog returned the picked folder and Task only finished by keyboard"

# ---- 3. drag and drop --------------------------------------------------------------------------

if [ "$session" = x11 ]; then
  python3 "$here/smoke-drag-source.py" "$dropped" >"$work/drag.log" 2>&1 &
  pids+=($!)
  wait_for 30 "the drag source" window "Smoke drag source"
  move_window "Smoke drag source" 1300 100
  shot before-drop
  xdotool mousemove --sync 1400 200 mousedown 1
  # Move in steps: the source starts a drag only after the pointer has travelled, and the app
  # asks for the dragged paths while the pointer is over it.
  for x in 1360 1300 1200 900 700; do
    xdotool mousemove --sync "$x" 300
    sleep 0.2
  done
  wait_for 10 "the app to ask for the dragged folder" grep -q data-sent "$work/drag.log"
  xdotool mousemove --sync 600 300
  xdotool mouseup 1
  wait_for 10 "the drag to end" grep -q drag-end "$work/drag.log"
  # The keyboard focus is still on the drag source.
  xdotool windowactivate --sync "$(window Rustify)"
  wait_for 10 "Rustify to have the focus after the drop" focused Rustify
  settled before-drop
  rm "$shots/before-drop.png"
  touch "$work/marker"
  sleep 1
  run_task_only "$dropped" 3-dropped
  echo "OK: a folder dropped on the window was chosen and Task only finished"
else
  echo "SKIP: drag and drop is not tested on Wayland. winit 0.30, which Rustify's window toolkit uses, has no Wayland file drop."
fi

# ---- 1 again: which rust-anything ran ----------------------------------------------------------

grep -F -m 3 "execve(\"$bundled\"" "$work/execve.log" || true
grep -qF "execve(\"$bundled\"" "$work/execve.log" || fail "the bundled rust-anything never ran"
grep -qF "execve(\"$work/decoy/rust-anything\"" "$work/execve.log" && fail "the decoy rust-anything ran"
[ ! -e "$work/decoy.log" ] || fail "the decoy rust-anything ran: $(cat "$work/decoy.log")"
[ "$RAN_VERSION" != 6.4.99 ] || fail "the run recorded the decoy's version"
echo "OK: the bundled rust-anything $RAN_VERSION ran, the decoy first on PATH did not"
