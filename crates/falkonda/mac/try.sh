#!/bin/bash
# Uses the installed program on a Mac as people do, for the workflow `mac`, and keeps pictures of the screen in `pictures/`.
set -eu
mkdir -p pictures
export HOME_KEPT="$HOME/Library/Application Support"
shot() { screencapture -x "pictures/$1.png"; }
alive() { pgrep -x Falkonda > /dev/null || { echo "$1: it ended"; ls "$HOME/Library/Logs/DiagnosticReports" 2> /dev/null; cat "$HOME/Library/Logs/DiagnosticReports"/Falkonda*.ips 2> /dev/null | head -150; exit 1; }; }
# a key with Cmd, as `keys` of the menu
press() { osascript -e "tell application \"System Events\" to keystroke \"$1\" using {${2:-command down}}" || echo "no key $1"; }

sw_vers; system_profiler SPDisplaysDataType | head -30

echo "== the command"
ecad new blinker/blinker
ecad script blinker/blinker.kicad_sch ecad/examples/blinker.kern
time ecad make blinker/blinker.kicad_sch
ecad draw blinker/blinker.kicad_pcb pictures/board-by-command.png

echo "== without a window"
CAD_HOME="$PWD/other" Falkonda --do "open blinker/blinker.kicad_pcb; click Make a case; wait 500; shot pictures/case-by-command.png"

echo "== the first start"
open -a Falkonda
sleep 25; alive "first start"; shot 1-first-start
osascript -e 'tell application "System Events" to tell process "Falkonda" to get name of every menu bar item of menu bar 1' || true
osascript -e 'tell application "System Events" to tell process "Falkonda" to get name of every menu item of menu 1 of menu bar item "File" of menu bar 1' || true
# both, Next, and then Start of the page after it. The places are those of a screen of 1024 x 768
# A hand: moves, presses, lets go. What System Events calls a click only reaches the buttons of Apple
click() { osascript -l JavaScript -e "ObjC.import('CoreGraphics'); for (const kind of [5, 1, 2]) { \$.CGEventPost(0, \$.CGEventCreateMouseEvent(null, kind, {x: $1, y: $2}, 0)); delay(0.2); }" > /dev/null || echo "no click at $1 $2"; }
click 800 402; sleep 1; click 662 672; sleep 2; shot 2-after-next
osascript -e 'tell application "System Events" to key code 36'; sleep 3; shot 3-start

echo "== a board by double click, while it runs"
open -a Falkonda "$PWD/blinker/blinker.kicad_pcb"
sleep 8; alive "board"; shot 4-board
cp cad/crates/app-doc/assets/upper-link.cad .
open "$PWD/upper-link.cad" || open -a Falkonda "$PWD/upper-link.cad"
sleep 8; alive "part"; shot 4-part
press "k"; sleep 2; shot 5-find
osascript -e 'tell application "System Events" to key code 53'; sleep 1
press "o"; sleep 4; shot 6-open
osascript -e 'tell application "System Events" to key code 53'; sleep 1
press "f" "command down, control down"; sleep 4; shot 7-full-screen
press "f" "command down, control down"; sleep 3

echo "== quit"
press "q"; sleep 5
if pgrep -x Falkonda > /dev/null; then shot 8-still-here; echo "Cmd Q did not end it"; pkill -x Falkonda; fi

echo "== started by a file"
open "$PWD/blinker/blinker.kicad_pcb" || open -a Falkonda "$PWD/blinker/blinker.kicad_pcb"
sleep 12; alive "by a file"; shot 9-by-a-file
find "$HOME_KEPT" -maxdepth 3 \( -path '*cad-app*' -o -path '*/ecad*' -o -path '*falkonda*' \) | head -40
pkill -x Falkonda || true
