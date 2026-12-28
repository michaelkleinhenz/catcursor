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
import AppKit
// mouse move X Y DX DY STEPS | mouse click left|right|middle | mouse scroll STEPS
// mouse compare EMPTY.png PICTURE.png: looks for the orange cat, and only the cat
let a = CommandLine.arguments
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(15000) }
let here = CGEvent(source: nil)!.location
func pixels(_ path: String) -> (Int, Int, [UInt8]) {
    let image = NSBitmapImageRep(data: FileManager.default.contents(atPath: path)!)!.cgImage!
    var data = [UInt8](repeating: 0, count: image.width * image.height * 4)
    CGContext(data: &data, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4,
              space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        .draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return (image.width, image.height, data)
}
switch a[1] {
case "compare":
    let (width, height, empty) = pixels(a[2]), (_, _, picture) = pixels(a[3])
    let area = Double(width) / Double(NSScreen.main!.frame.width) * Double(height) / Double(NSScreen.main!.frame.height)
    var changed = 0, fur = 0, box = [Int.max, Int.max, 0, 0]
    for i in stride(from: width * 40 * 4, to: picture.count, by: 4) { // below the menu bar
        let d = (0..<3).map { abs(Int(picture[i + $0]) - Int(empty[i + $0])) }.reduce(0, +)
        if d > 6 {
            changed += 1
            let (x, y) = (i / 4 % width, i / 4 / width)
            box = [min(box[0], x), min(box[1], y), max(box[2], x), max(box[3], y)]
        }
        if (0..<3).map({ abs(Int(picture[i + $0]) - [240, 143, 51][$0]) }).reduce(0, +) < 24 { fur += 1 }
    }
    print("        \(fur) of \(changed) changed pixels are fur, \(area) pixels per point, within \(box)")
    exit(Double(fur) > 1000 * area && Double(changed) < 25000 * area ? 0 : 1)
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
    usleep(300000)
    for down in [true, false] { post(CGEvent(keyboardEventSource: nil, virtualKey: 53, keyDown: down)) } // Escape closes menus
case "windows":
    for w in CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as! [[String: Any]] {
        print("window:", w["kCGWindowOwnerName"] ?? "", "layer", w["kCGWindowLayer"] ?? "", w["kCGWindowBounds"] ?? "")
    }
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
screencapture -x "$out/empty.png"
printf 'coat = orange\nsize = 96\ndistance = 40\nrest_delay = 5\n' > "$settings"
"target/Cat Cursor.app/Contents/MacOS/catcursor" --log "$log" 2> "$out/stderr.txt" &
app=$!
sleep 4
check "starts" "kill -0 $app"
"$mouse" move 300 300 6 2 40; sleep 0.5; screencapture -x "$out/walk.png"
check "the walking cat is on screen" "'$mouse' compare '$out/empty.png' '$out/walk.png'"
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
check "the sleeping cat is on screen" "'$mouse' compare '$out/empty.png' '$out/sleep.png'"
check "sleeps" "grep -q Sleep '$log'"
check "logs no errors" "! grep -q error: '$log'"
check "still runs" "kill -0 $app"
ps -o %cpu=,rss= -p $app | sed 's/^/cpu and memory (KB): /'

menu() { # menu SUBMENU ITEM, or menu ITEM
    path="menu item \"${2:-$1}\" of menu 1 of "
    [ $# = 2 ] && path="${path}menu item \"$1\" of menu 1 of "
    osascript -e "tell application \"System Events\" to tell process \"catcursor\"" \
        -e "click menu bar item 1 of menu bar 2" -e "delay 0.5" \
        -e "click ${path}menu bar item 1 of menu bar 2" -e "end tell" > /dev/null
    sleep 1
}
sw_vers -productVersion | sed 's/^/window: macOS /'
"$mouse" windows | tr -d '\n' | sed 's/window:/\nwindow:/g'; echo
osascript -e 'tell application "System Events" to tell process "catcursor" to get {name, role description, description} of every UI element' 2>&1 | sed 's/^/window: elements /'
osascript -e 'tell application "System Events" to tell process "catcursor" to get {name, description} of every menu bar item of every menu bar' 2>&1 | sed 's/^/window: items /'
menu Coat Black
check "the menu changes the coat" "grep -q 'coat = black' '$settings'"
menu "Distance to pointer" None
check "the menu changes the distance" "grep -q 'distance = 0' '$settings'"
menu "Start at login"
agent="$HOME/Library/LaunchAgents/io.github.michaelkleinhenz.catcursor.plist"
check "start at login writes a valid file" "plutil -lint -s '$agent'"
menu "Start at login"
check "and removes it again" "[ ! -e '$agent' ]"
menu "Quit Cat Cursor"
check "quits from the menu" "! kill -0 $app 2>/dev/null"
kill $app 2>/dev/null

echo "--- log"; cat "$log"
echo "--- stderr"; cat "$out/stderr.txt"
exit $failed
