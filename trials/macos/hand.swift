// A hand for the trial: looks for windows, and moves the mouse and presses keys as a person would.
//
//   hand windows PID          a line for each window: number, layer, x, y, width, height
//   hand move X Y             hand click X Y          hand drag X Y X2 Y2
//   hand key CODE…            hand type TEXT
//   hand bright PICTURE X Y…  how bright a picture is at these places, 0 to 255 each
//   hand screen               makes the screen as large as it can be, and says how large that is
//
// Places are those of the whole screen, in points.

import AppKit

let words = Array(CommandLine.arguments.dropFirst())
let source = CGEventSource(stateID: .hidSystemState)

func number(_ at: Int) -> Double { Double(words[at])! }

func mouse(_ kind: CGEventType, _ x: Double, _ y: Double) {
    let event = CGEvent(mouseEventSource: source, mouseType: kind, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)!
    event.setIntegerValueField(.mouseEventClickState, value: kind == .mouseMoved ? 0 : 1)
    event.post(tap: .cghidEventTap)
    usleep(30_000)
}

func key(_ code: CGKeyCode, _ text: String? = nil) {
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)!
        event.flags = []
        if let text {
            let units = Array(text.utf16)
            event.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
        }
        event.post(tap: .cghidEventTap)
        usleep(20_000)
    }
}

switch words.first {
case "windows":
    let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
    for window in all where window[kCGWindowOwnerPID as String] as? Int == Int(words[1]) {
        let bounds = CGRect(dictionaryRepresentation: window[kCGWindowBounds as String] as! CFDictionary)!
        print(window[kCGWindowNumber as String]!, window[kCGWindowLayer as String]!, Int(bounds.minX), Int(bounds.minY), Int(bounds.width), Int(bounds.height))
    }
case "bright":
    let picture = NSBitmapImageRep(data: try! Data(contentsOf: URL(fileURLWithPath: words[1])))!
    for at in stride(from: 2, to: words.count, by: 2) {
        let colour = picture.colorAt(x: Int(words[at])!, y: Int(words[at + 1])!)!.usingColorSpace(.sRGB)!
        print(Int(max(colour.redComponent, colour.greenComponent, colour.blueComponent) * 255))
    }
case "screen":
    let screen = CGMainDisplayID()
    let all = CGDisplayCopyAllDisplayModes(screen, nil) as! [CGDisplayMode]
    let usable = all.filter { $0.isUsableForDesktopGUI() }
    if let largest = usable.max(by: { $0.width * $0.height < $1.width * $1.height }) {
        var change: CGDisplayConfigRef?
        CGBeginDisplayConfiguration(&change)
        CGConfigureDisplayWithDisplayMode(change, screen, largest, nil)
        // (Otherwise it would be small again when this program ends.)
        CGCompleteDisplayConfiguration(change, .forSession)
        sleep(2)
    }
    print(CGDisplayPixelsWide(screen), CGDisplayPixelsHigh(screen), "of", usable.map { "\($0.width)x\($0.height)" }.joined(separator: " "))
case "move":
    mouse(.mouseMoved, number(1), number(2))
case "click":
    mouse(.mouseMoved, number(1), number(2))
    usleep(200_000)
    mouse(.leftMouseDown, number(1), number(2))
    mouse(.leftMouseUp, number(1), number(2))
case "drag":
    mouse(.mouseMoved, number(1), number(2))
    usleep(200_000)
    mouse(.leftMouseDown, number(1), number(2))
    for step in 1...20 {
        let part = Double(step) / 20
        mouse(.leftMouseDragged, number(1) + (number(3) - number(1)) * part, number(2) + (number(4) - number(2)) * part)
    }
    usleep(200_000)
    mouse(.leftMouseUp, number(3), number(4))
case "key":
    for code in words.dropFirst() { key(CGKeyCode(code)!) }
case "type":
    // (The keys of an American keyboard; a program that asks for the key and not its letter gets it right too.)
    let keys: [Character: CGKeyCode] = [
        "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
        "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "9": 25, "7": 26, "8": 28, "0": 29, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38,
        "k": 40, "n": 45, "m": 46, ".": 47, " ": 49, ":": 41,
    ]
    for letter in words[1] { key(keys[letter] ?? 0, String(letter)) }
default:
    fatalError("see the head of this file")
}
