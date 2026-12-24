// Does on macOS what x11.c does on Linux, in the same form: it starts a program, gives it real input, and watches from
// outside when its window has a new picture. The header of x11.c says what BENCH and the steps are.
//
// Pictures come from ScreenCaptureKit. It records the whole display from before the program starts, but leaves out all
// programs that ran already, so the window can be seen from its first picture on, and nothing is ever in front of it.
// Times are those at which the window server showed a picture. Input comes from CGEvent, so for the program it is the
// same as that of a mouse and a keyboard. Both need a permission: see README.md.
//
// AppKit and SwiftUI are measured by apps/appkit/shared/probe.m instead, which needs none.
import AppKit
import ApplicationServices
import CoreImage
import CoreMedia
import ImageIO
import ScreenCaptureKit
import UniformTypeIdentifiers

/// What every program shows in its window, without the title bar.
let width = 800, height = 600
/// Two pictures are the same if fewer points than this differ: a blinking caret doesn't count.
let caret = 100
/// The input that is the same for every program.
let scrollFrames = 600, points = 100, typed = "red chair", keysPerSecond = 10.0

struct Failure: Error {
    let text: String

    init(_ text: String) {
        self.text = text
    }
}

/// Writes a line. The values are JSON already.
func say(_ event: String, _ values: KeyValuePairs<String, String> = [:]) {
    print("bench {\"event\": \"\(event)\"\(values.map { ", \"\($0.key)\": \($0.value)" }.joined())}")
    fflush(stdout)
}

func list(_ values: [String]) -> String {
    "[\(values.joined(separator: ", "))]"
}

// ---- Time

let timebase: mach_timebase_info_data_t = {
    var info = mach_timebase_info_data_t()
    mach_timebase_info(&info)
    return info
}()

func seconds(_ ticks: UInt64) -> Double {
    Double(ticks) * Double(timebase.numer) / Double(timebase.denom) / 1e9
}

func now() -> Double {
    seconds(mach_absolute_time())
}

/// Milliseconds with three places.
func milliseconds(_ seconds: Double) -> String {
    String(format: "%.3f", seconds * 1000)
}

// ---- The program and its processes

/// The process that the system asks when this one needs a permission. For the helpers of WebKit, which launchd starts, it
/// is the program that shows the page. The function is not in any header, but Activity Monitor and others use it.
@_silgen_name("responsibility_get_pid_responsible_for_pid")
func responsible(for process: pid_t) -> pid_t

/// Makes a new process responsible for itself, as one that is started in Finder.
@_silgen_name("responsibility_spawnattrs_setdisclaim")
func disclaim(_ attributes: UnsafeMutablePointer<posix_spawnattr_t?>, _ on: Int32) -> Int32

/// The process, so that a signal can stop it.
var running: pid_t = 0

final class Program {
    let id: pid_t
    let begin: Double

    init(_ command: [String]) throws {
        var attributes: posix_spawnattr_t?
        posix_spawnattr_init(&attributes)
        _ = disclaim(&attributes, 1)
        // What it says goes to the errors of this program.
        var files: posix_spawn_file_actions_t?
        posix_spawn_file_actions_init(&files)
        posix_spawn_file_actions_adddup2(&files, 2, 1)
        var arguments = command.map { strdup($0) }
        arguments.append(nil)
        var process: pid_t = 0
        begin = now()
        let status = posix_spawn(&process, command[0], &files, &attributes, arguments, environ)
        guard status == 0 else { throw Failure("\(command[0]) can't be started: \(String(cString: strerror(status)))") }
        id = process
        running = process
    }

    var isAlive: Bool {
        waitpid(id, nil, WNOHANG) == 0
    }

    /// All processes that belong to the program: what it started, and what the system started for it.
    func processes() -> [pid_t] {
        let space = Int(proc_listallpids(nil, 0)) + 100
        var all = [pid_t](repeating: 0, count: space)
        let count = Int(proc_listallpids(&all, Int32(space * MemoryLayout<pid_t>.size)))
        all.removeLast(space - max(0, count))
        var parents: [pid_t: pid_t] = [:]
        for process in all {
            var info = proc_bsdinfo()
            let size = Int32(MemoryLayout<proc_bsdinfo>.size)
            if proc_pidinfo(process, PROC_PIDTBSDINFO, 0, &info, size) == size { parents[process] = pid_t(info.pbi_ppid) }
        }
        return all.filter { process in
            if responsible(for: process) == id { return true }
            var ancestor = process
            while ancestor > 1 && ancestor != id { ancestor = parents[ancestor] ?? 0 }
            return ancestor == id
        }
    }

    /// Seconds of processor time that all its processes have used until now.
    func processorTime() -> Double {
        processes().reduce(0) { sum, process in
            var info = rusage_info_v4()
            let status = withUnsafeMutablePointer(to: &info) {
                $0.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(process, RUSAGE_INFO_V4, $0) }
            }
            return status == 0 ? sum + seconds(info.ri_user_time + info.ri_system_time) : sum
        }
    }

    /// Where the window is on the display, without its title bar.
    func place() -> CGRect? {
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        for window in windows {
            guard window[kCGWindowOwnerPID as String] as? pid_t == id, window[kCGWindowLayer as String] as? Int == 0,
                  let bounds = window[kCGWindowBounds as String] as? NSDictionary, let frame = CGRect(dictionaryRepresentation: bounds as CFDictionary),
                  Int(frame.width) >= width, Int(frame.height) >= height else { continue }
            return CGRect(x: frame.minX, y: frame.maxY - CGFloat(height), width: CGFloat(width), height: CGFloat(height))
        }
        return nil
    }

    /// Brings it to the front and gives it the keyboard, even when the system would rather leave both to another program.
    func activate() {
        AXUIElementSetAttributeValue(AXUIElementCreateApplication(id), kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    }

    /// Asks it to quit, and stops it after two seconds.
    func close() {
        let processes = self.processes()
        NSRunningApplication(processIdentifier: id)?.terminate()
        var alive = true
        for _ in 0..<40 where alive {
            usleep(50_000)
            alive = isAlive && kill(id, 0) == 0
        }
        for process in processes where kill(process, 0) == 0 { kill(process, SIGKILL) }
        running = 0
    }
}

// ---- Pictures

/// The content of the window, with one number for the color of each point.
typealias Pixels = [UInt32]

struct Frame {
    let time: Double
    let pixels: Pixels
}

struct Box {
    var x = 0, y = 0, w = width, h = height
}

/// The pictures that the display has shown.
final class Screen: NSObject, SCStreamOutput, SCStreamDelegate, @unchecked Sendable {
    /// Pixels in a point.
    let scale: Int
    /// Finds the window while it hasn't been found.
    var find: () -> CGRect? = { nil }
    private let condition = NSCondition()
    private var frames: [Frame] = []
    private var newest: CVPixelBuffer?
    private var place: CGRect?
    private var problem: String?
    private var stream: SCStream?

    private init(scale: Int) {
        self.scale = scale
    }

    static func start() async throws -> Screen {
        let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: false)
        guard let display = content.displays.first(where: { $0.displayID == CGMainDisplayID() }) else { throw Failure("there is no display") }
        let filter = SCContentFilter(display: display, excludingApplications: content.applications, exceptingWindows: [])
        let screen = Screen(scale: Int(filter.pointPixelScale))
        let settings = SCStreamConfiguration()
        settings.width = display.width * screen.scale
        settings.height = display.height * screen.scale
        settings.pixelFormat = kCVPixelFormatType_32BGRA
        settings.showsCursor = false
        settings.queueDepth = 8
        // More often than any display shows a picture, so every one comes.
        settings.minimumFrameInterval = CMTime(value: 1, timescale: 240)
        let stream = SCStream(filter: filter, configuration: settings, delegate: screen)
        try stream.addStreamOutput(screen, type: .screen, sampleHandlerQueue: DispatchQueue(label: "pictures", qos: .userInteractive))
        try await stream.startCapture()
        screen.stream = stream
        return screen
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        condition.withLock {
            problem = "the display can't be recorded any more: \(error.localizedDescription)"
            condition.signal()
        }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen,
              let info = (CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first,
              let status = info[.status] as? Int, SCFrameStatus(rawValue: status) == .complete,
              let ticks = info[.displayTime] as? UInt64, let picture = CMSampleBufferGetImageBuffer(buffer) else { return }
        let known = condition.withLock { place }
        guard let place = known ?? find() else { return }
        let pixels = crop(picture, place)
        condition.withLock {
            self.place = place
            newest = picture
            if let pixels {
                frames.append(Frame(time: seconds(ticks), pixels: pixels))
            } else {
                problem = "the window isn't completely on the main display"
            }
            condition.signal()
        }
    }

    /// The pixel in the corner of every point of the window.
    private func crop(_ picture: CVPixelBuffer, _ place: CGRect) -> Pixels? {
        let left = Int(place.minX) * scale, top = Int(place.minY) * scale
        guard left >= 0, top >= 0, left + width * scale <= CVPixelBufferGetWidth(picture), top + height * scale <= CVPixelBufferGetHeight(picture) else { return nil }
        CVPixelBufferLockBaseAddress(picture, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(picture, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(picture)?.assumingMemoryBound(to: UInt32.self) else { return nil }
        let row = CVPixelBufferGetBytesPerRow(picture) / 4, step = scale
        return Pixels(unsafeUninitializedCapacity: width * height) { pixels, count in
            for y in 0..<height {
                let line = base + (top + y * step) * row + left
                for x in 0..<width { pixels[y * width + x] = line[x * step] & 0xffffff }
            }
            count = width * height
        }
    }

    /// The next picture, or nil if there is none until then.
    func next(until time: Double) throws -> Frame? {
        condition.lock()
        defer { condition.unlock() }
        while frames.isEmpty {
            if let problem { throw Failure(problem) }
            let left = time - now()
            if left <= 0 { return nil }
            condition.wait(until: Date(timeIntervalSinceNow: left))
        }
        return frames.removeFirst()
    }

    /// Looks for the window again, in case it was moved.
    func findAgain() {
        if let found = find() { condition.withLock { place = found } }
    }

    /// Where a point of the window is on the display.
    func onDisplay(_ x: Int, _ y: Int) throws -> CGPoint {
        guard let place = condition.withLock({ place }) else { throw Failure("the program has no window") }
        return CGPoint(x: place.minX + CGFloat(x), y: place.minY + CGFloat(y))
    }

    /// Writes the last picture into a file, with one pixel per point, like those that x11.c makes.
    func save(to path: String) throws {
        guard let (picture, place) = condition.withLock({ newest.flatMap { newest in place.map { (newest, $0) } } }) else { throw Failure("there is no picture of the window") }
        let whole = CIImage(cvPixelBuffer: picture), factor = CGFloat(scale)
        // The y axis of Core Image goes up.
        let part = CGRect(x: place.minX * factor, y: whole.extent.height - (place.minY + CGFloat(height)) * factor, width: CGFloat(width) * factor, height: CGFloat(height) * factor)
        guard let image = CIContext().createCGImage(whole, from: part),
              let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { throw Failure("the picture can't be read") }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        guard let small = context.makeImage(), let file = CGImageDestinationCreateWithURL(URL(fileURLWithPath: path) as CFURL, UTType.png.identifier as CFString, 1, nil) else { throw Failure("\(path) can't be written") }
        CGImageDestinationAddImage(file, small, nil)
        guard CGImageDestinationFinalize(file) else { throw Failure("\(path) can't be written") }
    }
}

/// How many points of the box differ, but not more than `most`.
func difference(_ a: Pixels, _ b: Pixels, in box: Box, most: Int) -> Int {
    var count = 0
    a.withUnsafeBufferPointer { a in
        b.withUnsafeBufferPointer { b in
            for y in box.y..<box.y + box.h where count < most {
                for at in y * width + box.x..<y * width + box.x + box.w where a[at] != b[at] { count += 1 }
            }
        }
    }
    return min(count, most)
}

/// Whether there is only one color, apart from the corners, which are round.
func isBlank(_ pixels: Pixels) -> Bool {
    let middle = pixels[height / 2 * width + 1]
    return (30..<height - 30).allSatisfy { y in (0..<width).allSatisfy { pixels[y * width + $0] == middle } }
}

/// How far the picture has moved up: the distance at which both are most alike.
func shift(from before: Pixels, to after: Pixels, in box: Box) -> Int {
    // The scroll bar at the right moves in another way.
    let right = box.x + box.w - 40
    var best = 0, least = Double.infinity
    for by in 64 - box.h...box.h - 64 {
        var sum = 0, count = 0
        for y in box.y + max(0, -by)..<box.y + box.h - max(0, by) {
            for x in stride(from: box.x, to: right, by: 3) {
                sum += abs(Int(after[y * width + x] >> 8 & 255) - Int(before[(y + by) * width + x] >> 8 & 255))
                count += 1
            }
        }
        if count > 0, Double(sum) / Double(count) < least { (best, least) = (by, Double(sum) / Double(count)) }
    }
    return best
}

// ---- Input

/// The keys of an American keyboard. The letters are sent along, so another layout does no harm.
let keys: [String: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9, "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
    "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46, "space": 49, "Return": 36, "BackSpace": 51, "Escape": 53,
    // There is no key for the end of a line on every keyboard, but ⌘ and an arrow do the same.
    "End": 124,
]

struct Input {
    let source = CGEventSource(stateID: .hidSystemState)

    func press(_ name: String) throws {
        guard let code = keys[name] ?? keys[name.lowercased()] else { throw Failure("there is no key \(name)") }
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down)
            event?.flags = name == "End" ? .maskCommand : name.count == 1 && name != name.lowercased() ? .maskShift : []
            if name.count == 1 || name == "space" {
                let letter = Array((name == "space" ? " " : name).utf16)
                event?.keyboardSetUnicodeString(stringLength: letter.count, unicodeString: letter)
            }
            event?.post(tap: .cghidEventTap)
        }
    }

    func move(to point: CGPoint) {
        CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: point, mouseButton: .left)?.post(tap: .cghidEventTap)
    }

    func click(at point: CGPoint) {
        for type in [CGEventType.leftMouseDown, .leftMouseUp] {
            let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: point, mouseButton: .left)
            event?.setIntegerValueField(.mouseEventClickState, value: 1)
            event?.post(tap: .cghidEventTap)
        }
    }

    /// Moves on by some points, as a touchpad does.
    func scroll(_ points: Int) {
        CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 1, wheel1: Int32(-points), wheel2: 0, wheel3: 0)?.post(tap: .cghidEventTap)
    }

    /// One notch of a wheel, down or up.
    func notch(down: Bool) {
        CGEvent(scrollWheelEvent2Source: source, units: .line, wheelCount: 1, wheel1: down ? -1 : 1, wheel2: 0, wheel3: 0)?.post(tap: .cghidEventTap)
    }
}

// ---- What is done

struct Changes {
    var first: Double?
    var last: Double?
    var count = 0
}

/// A step for tests. The header of x11.c says what there is.
struct Step: Decodable {
    let `do`: String
    var x: Int?, y: Int?, width: Int?, height: Int?, notches: Int?, wait: Double?
    var text: String?, name: String?, path: String?
}

final class Session {
    let program: Program
    let screen: Screen
    let input = Input()
    /// The part of the window that counts.
    var look = Box()
    /// The last picture that was different there, and the last of all.
    var last: Pixels
    var newest: Pixels

    init(_ command: [String], on screen: Screen) throws {
        self.screen = screen
        let program = try Program(command)
        self.program = program
        screen.find = { program.place() }
        let box = Box()
        var pictures: [Frame] = [], processor: [Double] = [], since = program.begin, isActive = false
        while pictures.isEmpty || now() - since < 1 || (isBlank(pictures.last!.pixels) && now() - program.begin < 60) {
            guard program.isAlive else { throw Failure("the program ended before its window was there") }
            if pictures.isEmpty && now() - program.begin > 60 { throw Failure("the program has no window after 60 seconds") }
            guard let frame = try screen.next(until: now() + 0.1) else { continue }
            if !isActive {
                program.activate()
                isActive = true
            }
            let changed = pictures.last.map { difference(frame.pixels, $0.pixels, in: box, most: caret) } ?? caret
            if changed == 0 || pictures.count == 400 { continue }
            // A caret that blinks must not keep this waiting.
            if changed == caret { since = frame.time }
            pictures.append(frame)
            processor.append(program.processorTime())
        }
        let settled = pictures.last!.pixels
        last = settled
        newest = settled
        let first = pictures.firstIndex { !isBlank($0.pixels) } ?? pictures.count - 1
        var complete = pictures.count - 1
        while complete > 0 && difference(pictures[complete - 1].pixels, settled, in: box, most: caret) < caret { complete -= 1 }
        screen.findAgain()
        say("start", [
            "pid": "\(program.id)", "first": milliseconds(pictures[first].time - program.begin), "ms": milliseconds(pictures[complete].time - program.begin),
            "cpu": milliseconds(processor[complete]), "frames": "\(complete + 1)", "width": "\(width)", "height": "\(height)", "scale": "\(screen.scale)",
        ])
    }

    /// Whether the picture has something new in the part that counts.
    private func isNew(_ frame: Frame) -> Bool {
        newest = frame.pixels
        guard difference(frame.pixels, last, in: look, most: 1) > 0 else { return false }
        last = frame.pixels
        return true
    }

    /// The times of all new pictures until then.
    private func listen(until time: Double) throws -> [Double] {
        var times: [Double] = []
        while let frame = try screen.next(until: time) {
            if isNew(frame) { times.append(frame.time) }
        }
        return times
    }

    /// Waits until there was no new picture for a while.
    private func settle(_ begin: Double, quiet: Double = 0.3) throws -> Changes {
        var changes = Changes(), since = begin
        while let frame = try screen.next(until: since + quiet) {
            guard frame.time > begin, isNew(frame) else { continue }
            if changes.count == 0 { changes.first = frame.time }
            changes.count += 1
            changes.last = frame.time
            since = max(since, frame.time)
            if now() - begin > 20 { throw Failure("the window has not come to rest for 20 seconds") }
        }
        return changes
    }

    /// One event of the wheel per refresh of the display, 100 points each.
    func scroll() throws {
        look = Box(x: 0, y: 96, w: 700, h: 504)
        input.move(to: try screen.onDisplay(300, 348))
        _ = try settle(now())
        last = newest
        let refresh = CGDisplayCopyDisplayMode(CGMainDisplayID())?.refreshRate ?? 0, interval = 1 / (refresh > 0 ? refresh : 60)
        var times: [Double] = [], sent: [Double] = [], processor: [Double] = [], used = program.processorTime()
        let begin = now()
        for i in 0..<scrollFrames {
            sent.append(now())
            input.scroll(points)
            times += try listen(until: begin + Double(i + 1) * interval)
            let time = program.processorTime()
            processor.append(time - used)
            used = time
        }
        let end = now()
        while now() - (times.last ?? end) < 0.3 && now() - end < 20 { times += try listen(until: now() + 0.3) }
        // The time from each event to the next picture. It is late if a picture could have come before.
        var next = 0
        let shown = sent.map { time -> Double? in
            while next < times.count && times[next] < time { next += 1 }
            return next < times.count ? times[next] - time : nil
        }
        let late = shown.filter { ($0 ?? .infinity) > 1.5 * interval }.count
        let waited = shown.map { time -> String in time.map(milliseconds) ?? "null" }, pictures = times.map { milliseconds($0 - begin) }
        say("scroll", [
            "ms": milliseconds(end - begin), "interval": milliseconds(interval), "notch": "\(points)",
            "late": "\(late)", "of": "\(sent.count)",
            "process": list(processor.map(milliseconds)), "shown": list(waited), "pictures": list(pictures),
        ])
    }

    /// Types a word and deletes it again, three times, ten keys a second.
    func type() throws {
        let field = try screen.onDisplay(300, 33)
        input.move(to: field)
        _ = try settle(now())
        input.click(at: field)
        _ = try settle(now())
        look = Box(x: 0, y: 96, w: 700, h: 504)
        last = newest
        _ = try listen(until: now() + 0.7)
        let once = typed.map { $0 == " " ? "space" : String($0) } + typed.map { _ in "BackSpace" }
        var shown: [Double?] = [], processor: [Double] = [], used = program.processorTime()
        let begin = now()
        for (i, key) in (once + once + once).enumerated() {
            let sent = now()
            try input.press(key)
            shown.append(try listen(until: begin + Double(i + 1) / keysPerSecond).last.map { $0 - sent })
            let time = program.processorTime()
            processor.append(time - used)
            used = time
        }
        let waited = shown.map { time -> String in time.map(milliseconds) ?? "null" }
        say("type", ["process": list(processor.map(milliseconds)), "shown": list(waited)])
    }

    /// Does what comes in, one step each line, until nothing comes any more.
    func steps() throws {
        while let line = readLine() {
            let step = try JSONDecoder().decode(Step.self, from: Data(line.utf8))
            // What was drawn since the last step doesn't belong to this one.
            _ = try listen(until: 0)
            let before = last, used = program.processorTime(), begin = now()
            var changes = Changes(), moved = 0
            switch step.do {
            case "look":
                look = Box(x: step.x ?? 0, y: step.y ?? 0, w: step.width ?? width, h: step.height ?? height)
                last = newest
            case "picture":
                try screen.save(to: step.path ?? "")
            case "wait":
                _ = try listen(until: begin + (step.wait ?? 0) / 1000)
            case "move", "click":
                let point = try screen.onDisplay(step.x ?? 0, step.y ?? 0)
                input.move(to: point)
                if step.do == "click" {
                    usleep(50_000)
                    input.click(at: point)
                }
                changes = try settle(begin)
            case "key":
                try input.press(step.name ?? "")
                changes = try settle(begin)
            case "type":
                for letter in step.text ?? "" {
                    try input.press(letter == " " ? "space" : String(letter))
                    usleep(20_000)
                }
                changes = try settle(begin)
            case "wheel":
                let notches = step.notches ?? 0
                for _ in 0..<abs(notches) { input.notch(down: notches > 0) }
                changes = try settle(begin)
                moved = shift(from: before, to: last, in: look)
            default:
                throw Failure("\(step.do) isn't a step")
            }
            let times = [changes.first, changes.last].map { time -> String in time.map { milliseconds($0 - begin) } ?? "null" }
            say("step", ["cpu": milliseconds(program.processorTime() - used), "changes": "\(changes.count)", "moved": "\(moved)", "first": times[0], "last": times[1]])
        }
    }
}

@main
struct Main {
    static func main() async {
        for number in [SIGHUP, SIGINT, SIGTERM] {
            signal(number) { _ in
                if running > 0 { kill(running, SIGKILL) }
                _exit(1)
            }
        }
        do {
            let command = Array(CommandLine.arguments.dropFirst())
            guard !command.isEmpty, let mode = ProcessInfo.processInfo.environment["BENCH"] else { throw Failure("BENCH=start|idle|scroll|type|steps mac <program> [arguments]") }
            unsetenv("BENCH")
            guard CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() else {
                throw Failure("allow the program with your command line to record the screen (System Settings, Privacy & Security, Screen & System Audio Recording), and start it again")
            }
            guard AXIsProcessTrustedWithOptions([kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary) else {
                throw Failure("allow the program with your command line to control the computer (System Settings, Privacy & Security, Accessibility), and start it again")
            }
            // Timers of programs that don't look important are late.
            let activity = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .latencyCritical], reason: "measuring")
            defer { ProcessInfo.processInfo.endActivity(activity) }
            let screen = try await Screen.start()
            try run(command, mode, on: screen)
        } catch {
            let text = (error as? Failure)?.text ?? error.localizedDescription
            if let quoted = try? JSONEncoder().encode(text) { say("error", ["text": String(decoding: quoted, as: UTF8.self)]) }
            if running > 0 { kill(running, SIGKILL) }
            exit(1)
        }
    }

    /// Everything here waits, which functions that are asynchronous must not.
    static func run(_ command: [String], _ mode: String, on screen: Screen) throws {
        let session = try Session(command, on: screen)
        if mode == "type" { try session.type() }
        if mode == "scroll" { try session.scroll() }
        if mode != "start" && mode != "type" { try session.steps() }
        session.program.close()
    }
}
