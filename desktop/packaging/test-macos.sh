#!/bin/bash
# Runs the app on a real desktop, moves the mouse and checks what the cat does.
set -u
cd "$(dirname "$0")/.."
out=target/test
mkdir -p "$out"
log=$PWD/$out/log.txt
settings="$HOME/Library/Application Support/CatCursor/settings.txt"
failed=0
check() { if eval "$2"; then echo "ok      $1"; else echo "FAILED  $1"; failed=1; fi; }

cat > "$out/mouse.swift" <<'SWIFT'
import CoreGraphics
import Foundation
// mouse move X Y DX DY STEPS | mouse click left|right|middle | mouse scroll STEPS
let a = CommandLine.arguments
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(15000) }
let here = CGEvent(source: nil)!.location
switch a[1] {
case "move":
    var p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
    for _ in 0..<Int(a[6])! {
        p.x += Double(a[4])!; p.y += Double(a[5])!
        CGWarpMouseCursorPosition(p)
        post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left))
    }
case "click":
    let (down, up, button): (CGEventType, CGEventType, CGMouseButton) =
        a[2] == "left" ? (.leftMouseDown, .leftMouseUp, .left)
        : a[2] == "right" ? (.rightMouseDown, .rightMouseUp, .right) : (.otherMouseDown, .otherMouseUp, .center)
    post(CGEvent(mouseEventSource: nil, mouseType: down, mouseCursorPosition: here, mouseButton: button))
    usleep(60000)
    post(CGEvent(mouseEventSource: nil, mouseType: up, mouseCursorPosition: here, mouseButton: button))
default:
    for _ in 0..<Int(a[2])! {
        post(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 1, wheel1: -3, wheel2: 0, wheel3: 0))
        usleep(60000)
    }
}
SWIFT
swiftc -o "$out/mouse" "$out/mouse.swift" || exit 1
mouse="$out/mouse"

mkdir -p "$(dirname "$settings")"
printf 'size = 96\ndistance = 40\nrest_delay = 5\n' > "$settings"
"target/Cat Cursor.app/Contents/MacOS/catcursor" --log "$log" 2> "$out/stderr.txt" &
app=$!
sleep 4
check "starts" "kill -0 $app"
"$mouse" move 300 300 6 2 40; sleep 0.5; screencapture -x -C "$out/walk.png"
check "walks" "grep -q Walk '$log'"
for button in left:LeftPaw right:RightPaw middle:BothPaws; do
    "$mouse" click ${button%:*}; sleep 1
    check "${button#*:}" "grep -q ${button#*:} '$log'"
done
"$mouse" scroll 6; screencapture -x "$out/roll.png"; sleep 1
check "rolls" "grep -q Roll '$log'"
osascript -e 'set volume output volume 30' -e 'delay 1' -e 'set volume output volume 80'; sleep 0.6; screencapture -x "$out/meow.png"
grep -q Meow "$log" && echo "ok      meows" || echo "note    no meow, this machine may have no sound output"
sleep 13; screencapture -x "$out/sleep.png"
check "sleeps" "grep -q Sleep '$log'"
check "logs no errors" "! grep -q error: '$log'"
check "still runs" "kill -0 $app"
ps -o %cpu=,rss= -p $app | sed 's/^/cpu and memory (KB): /'
kill $app

echo "--- log"; cat "$log"
echo "--- stderr"; cat "$out/stderr.txt"
exit $failed
