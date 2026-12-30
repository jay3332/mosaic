import UIKit
import UniformTypeIdentifiers
import XCTest

/// Plays the user of the probe, reads what the probe writes, and compares what is on the screen with what it should have drawn.
///
/// `ios.sh` builds and runs it. Only for the simulator, whose programs can use the files of the Mac: the probe writes there, and the tests read it.
final class Tests: XCTestCase {
    private let app = XCUIApplication(bundleIdentifier: "org.mosaic.Probe")
    private let folder = URL(fileURLWithPath: ProcessInfo.processInfo.environment["OUT"] ?? NSTemporaryDirectory())
    private var log: URL { folder.appendingPathComponent("\(name.filter { $0.isLetter }).log") }
    /// So many lines have been seen.
    private var read = 0
    private static var pictures = 0

    override func setUp() {
        continueAfterFailure = false
    }

    override func tearDown() {
        let focus = lines().filter { $0.hasPrefix("event 1 Focus(") }
        XCTAssert(zip(focus, focus.dropFirst()).allSatisfy { $0 != $1 }, "the focus comes or goes twice: \(focus)")
        if let run = testRun, run.totalFailureCount > 0 || Date().timeIntervalSince(run.startDate ?? Date()) > 120 {
            picture("failed")
            // Of many frames only the first and the last: their times show whether the program was slow or the system.
            let all = lines()
            let known = all.indices.filter { i in
                let frame = { (j: Int) in all.indices.contains(j) && all[j].hasPrefix("frame ") }
                return !all[i].hasPrefix("wake ") && !(frame(i - 1) && frame(i) && frame(i + 1))
            }
            print("the probe has said:\n" + known.suffix(40).map { all[$0] }.joined(separator: "\n"))
        }
        app.terminate()
    }

    // The probe.

    /// Starts it anew with these variables.
    private func start(_ variables: [String: String] = [:]) {
        try? FileManager.default.removeItem(at: log)
        read = 0
        app.launchEnvironment = variables.merging(["PROBE_LOG": log.path]) { a, _ in a }
        app.launch()
        waitFor("frame 1 ")
        waitFor("Focus(true)")
    }

    private func lines() -> [String] {
        let text = (try? String(contentsOf: log, encoding: .utf8)) ?? ""
        return text.split(separator: "\n").map(String.init)
    }

    /// Seconds to wait for what the system does. The machines are slow now and then: a way to the home screen has taken more than 20.
    private let patience = 60.0

    private func find(_ parts: [String], _ patience: Double) -> String? {
        let end = Date(timeIntervalSinceNow: patience)
        repeat {
            let all = lines()
            if let i = all.indices.first(where: { i in i >= read && parts.allSatisfy(all[i].contains) }) {
                read = i + 1
                return all[i]
            }
            Thread.sleep(forTimeInterval: 0.1)
        } while Date() < end
        return nil
    }

    @discardableResult
    private func waitFor(_ parts: String..., file: StaticString = #filePath, line: UInt = #line) -> String {
        guard let found = find(parts, patience) else {
            XCTFail("no line with \(parts) after line \(read)", file: file, line: line)
            return ""
        }
        return found
    }

    private func until(_ what: String, file: StaticString = #filePath, line: UInt = #line, _ holds: () -> Bool) {
        let end = Date(timeIntervalSinceNow: patience)
        while !holds() {
            if Date() > end {
                return XCTFail("never happened: \(what)", file: file, line: line)
            }
            Thread.sleep(forTimeInterval: 0.1)
        }
    }

    /// The number behind this name in the line.
    private func number(_ name: String, in line: String) -> Double {
        guard let range = line.range(of: "\\b\(name)[:=] ?-?[0-9.]+", options: .regularExpression) else {
            XCTFail("no \(name) in \(line)")
            return .nan
        }
        return Double(line[range].drop { !"-0123456789".contains($0) }) ?? .nan
    }

    private func metrics() -> String {
        lines().last { $0.contains("Metrics {") } ?? ""
    }

    // The screen.

    private var isPad: Bool { UIDevice.current.userInterfaceIdiom == .pad }

    /// Keeps a picture for people to look at.
    private func picture(_ name: String) {
        Self.pictures += 1
        let file = String(format: "%02d-%@-%@.png", Self.pictures, log.deletingPathExtension().lastPathComponent, name)
        try? XCUIScreen.main.screenshot().pngRepresentation.write(to: folder.appendingPathComponent(file))
    }

    /// Waits until the picture is there, everywhere but under the bars and the keyboard.
    private func shows(_ what: String, file: StaticString = #filePath, line: UInt = #line) {
        var last: String?
        for _ in 0..<20 {
            last = difference()
            if last == nil { return }
            Thread.sleep(forTimeInterval: 0.3)
        }
        XCTFail("\(what): \(last!)", file: file, line: line)
    }

    private func difference() -> String? {
        let metrics = metrics()
        let scale = number("scale", in: metrics)
        let size = String(metrics.drop { $0 != "}" })
        let (width, height) = (Int(number("width", in: size)), Int(number("height", in: size)))
        guard var image = XCUIScreen.main.screenshot().image.cgImage else { return "no picture" }
        let orientation = XCUIScreen.main.screenshot().image.imageOrientation
        if orientation != .up {
            // Turned by the way it is held.
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            let upright = UIImage(cgImage: image, scale: 1, orientation: orientation)
            image = UIGraphicsImageRenderer(size: upright.size, format: format).image { _ in upright.draw(at: .zero) }.cgImage!
        }
        guard image.width == width, image.height == height else {
            return "the probe has \(width)x\(height), the picture \(image.width)x\(image.height)"
        }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        let space = CGColorSpace(name: CGColorSpace.sRGB)!
        let context = CGContext(
            data: &pixels, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4, space: space,
            bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        let inset = { (name: String) in Int((self.number(name, in: metrics) * scale).rounded()) }
        let (left, top) = (inset("left"), inset("top"))
        let (right, bottom) = (width - inset("right"), height - max(inset("bottom"), inset("keyboard")))
        var (wrong, most, first) = (0, 0, "")
        // Since version 26, iPads draw something in the lower right corner that the user can hold to change the size of the window.
        let grip = isPad ? Int(40 * scale) : 0
        for y in top..<bottom {
            for x in left..<(y > height - grip ? min(right, width - grip) : right) {
                let wanted = [x * 255 / width, y * 255 / height, (x / 16 + y / 16) % 2 == 0 ? 200 : 120]
                for (i, w) in wanted.enumerated() {
                    let off = abs(Int(pixels[(y * width + x) * 4 + i]) - w)
                    // The screen has more colors than the picture, so there and back again isn't exact.
                    if off > 3 {
                        if wrong == 0 { first = "\(pixels[((y * width + x) * 4)..<((y * width + x) * 4 + 3)]) instead of \(wanted) at \(x), \(y)" }
                        wrong += 1
                        most = max(most, off)
                    }
                }
            }
        }
        return wrong == 0 ? nil : "\(first), \(wrong) are wrong, by \(most) at most"
    }

    private func at(_ x: Double, _ y: Double) -> XCUICoordinate {
        app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y))
    }

    // The tests.

    func testPictures() {
        start()
        picture("start")
        shows("the first picture")
        XCTAssertEqual(number("scale", in: metrics()), Double(XCUIScreen.main.screenshot().image.scale))
    }

    func testFingers() {
        start()
        at(100, 300).tap()
        var line = waitFor("Pointer", "kind: Touch", "phase: Down")
        XCTAssertEqual(number("x", in: line), 100, accuracy: 0.5)
        XCTAssertEqual(number("y", in: line), 300, accuracy: 0.5)
        waitFor("Pointer", "phase: Up")
        at(100, 300).press(forDuration: 0.1, thenDragTo: at(200, 500))
        waitFor("Pointer", "phase: Down")
        waitFor("Pointer", "phase: Move")
        line = waitFor("Pointer", "phase: Up")
        XCTAssertEqual(number("x", in: line), 200, accuracy: 2)
        XCTAssertEqual(number("y", in: line), 500, accuracy: 2)
        // Two of them.
        app.pinch(withScale: 2, velocity: 1)
        line = waitFor("Pointer", "phase: Down")
        let other = waitFor("Pointer", "phase: Down")
        XCTAssertNotEqual(number("id", in: line), number("id", in: other))
    }

    func testKeyboard() {
        start(["PROBE_TEXT": "1"])
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 20))
        // The first time, it explains itself.
        let introduction = app.buttons["Continue"]
        if introduction.waitForExistence(timeout: 2) { introduction.tap() }
        until("the keyboard is known") { number("keyboard", in: metrics()) > 100 }
        XCTAssertEqual(number("keyboard", in: metrics()), app.frame.height - app.keyboards.firstMatch.frame.minY, accuracy: 60)
        for letter in ["h", "e", "l", "l", "o"] {
            // The first is a capital letter, and the keys change a moment after it.
            app.keyboards.keys.matching(NSPredicate(format: "label ==[c] %@", letter)).firstMatch.tap()
        }
        picture("typed")
        // The system would like to highlight the word that it may correct, but doesn't know where it is.
        if let difference = difference() { XCTFail("while typing: \(difference)") }
        let space = app.keyboards.keys["space"]
        if space.exists {
            space.tap()
        } else {
            // That of iPads has no name. It is in the middle of the lowest row.
            at(app.frame.midX, app.keyboards.buttons["emoji"].frame.midY).tap()
        }
        until("the text is there") { lines().contains { $0.lowercased().hasPrefix("text \"hello ") } }
        app.keyboards.keys["delete"].tap()
        until("a letter is gone") { lines().last { $0.hasPrefix("text ") }?.lowercased() == "text \"hello\"" }
        shows("above the keyboard")
        // The caret is the program's, so the system mustn't draw one that blinks.
        for _ in 0..<12 {
            if let difference = difference() {
                picture("caret")
                XCTFail("above the keyboard: \(difference)")
                break
            }
            Thread.sleep(forTimeInterval: 0.15)
        }
    }

    /// A keyboard with real keys.
    func testKeys() {
        start(["PROBE_TEXT": "1"])
        app.typeKey("a", modifierFlags: [])
        waitFor("Key(", "physical: KeyA")
        until("the text is there") { lines().last { $0.hasPrefix("text ") }?.lowercased() == "text \"a\"" }
        app.typeKey(.leftArrow, modifierFlags: [])
        waitFor("Key(", "pressed: true, named: Left")
        app.typeKey("c", modifierFlags: .command)
        waitFor("Key(", "character: \"c\"", "shortcut: true")
        waitFor("Modifiers(", "meta: false")
        app.typeKey("v", modifierFlags: .command)
        waitFor("notice Clipboard", "copied ")
    }

    func testDialogs() {
        start()
        shows("before the dialogs")
        openDialog("s")
        press("Save", "save")
        waitFor("notice Dialog", "probe.png")
        for name in ["Open", "Cancel", "Cancel"] {
            openDialog("o")
            if name == "Open" {
                // It shows the files that were used last, and this one may not be among them.
                let file = app.cells.matching(NSPredicate(format: "label BEGINSWITH 'probe'")).firstMatch
                guard reach(file) else {
                    picture("nothing")
                    print(app.debugDescription)
                    return XCTFail("the file isn't there")
                }
                file.tap()
            }
            press(name, name.lowercased())
            waitFor("notice Dialog", name == "Open" ? "probe.png" : "[]")
        }
        Thread.sleep(forTimeInterval: 1)
        shows("after the dialogs")
    }

    /// With a shortcut. The dialog before gets the keys until it has disappeared, and nobody says when that is.
    private func openDialog(_ key: String) {
        for i in 1...4 {
            Thread.sleep(forTimeInterval: 1)
            app.typeKey(key, modifierFlags: .command)
            if find(["dialog RequestId"], 5) != nil {
                print("a dialog after \(i) times \(key)")
                return
            }
        }
        XCTFail("no dialog")
    }

    /// Goes to the files of this device until the dialog has this. The dialog belongs to another program, which takes up to half a minute to
    /// start the first time, and may begin with the list of places, where nothing can be saved.
    private func reach(_ element: XCUIElement) -> Bool {
        continueAfterFailure = true
        defer { continueAfterFailure = false }
        for _ in 0..<20 {
            if element.waitForExistence(timeout: 3) { return true }
            // A dialog that is loading replaces its parts, and it is a failure to ask one that is gone. Then the next round finds the new one.
            let options = XCTExpectedFailure.Options()
            options.isStrict = false
            XCTExpectFailure("the dialog is still loading", options: options) {
                let folder = NSPredicate(format: "label IN {'On My iPhone', 'On My iPad', 'Browse'}")
                let all = app.descendants(matching: .any).matching(folder).allElementsBoundByIndex
                if let last = all.last(where: { $0.isHittable }) { last.tap() }
            }
        }
        return false
    }

    /// A button of a dialog, after a picture of it.
    private func press(_ name: String, _ picture: String) {
        let button = app.buttons[name].firstMatch
        let there = reach(button)
        Thread.sleep(forTimeInterval: 1)
        self.picture(picture)
        if there {
            button.tap()
        } else {
            print(app.debugDescription)
            XCTFail("no button \(name)")
        }
    }

    func testTurning() {
        start()
        // Only here: right after the start of the system, setting it may take longer than XCTest waits, even if it is upright already.
        addTeardownBlock { XCUIDevice.shared.orientation = .portrait }
        let (width, height) = (app.frame.width, app.frame.height)
        XCUIDevice.shared.orientation = .landscapeLeft
        waitFor("Resized", "width: \(height), height: \(width)")
        Thread.sleep(forTimeInterval: 1)
        picture("turned")
        shows("on its side")
        XCUIDevice.shared.orientation = .landscapeRight
        Thread.sleep(forTimeInterval: 2)
        shows("on the other side")
        XCUIDevice.shared.orientation = .portrait
        waitFor("Resized", "width: \(width), height: \(height)")
        Thread.sleep(forTimeInterval: 1)
        shows("upright again")
    }

    func testBackground() {
        // Not an animation, because this waits minutes for programs to have nothing to do before it presses anything.
        start(["PROBE_THREAD": "500", "PROBE_LOG_FRAMES": "1"])
        XCTAssertFalse(lines().contains("notice Resumed"), "it wasn't away")
        let pressed = Date()
        XCUIDevice.shared.press(.home)
        waitFor("Focus(false)")
        let left = Date()
        waitFor("notice Suspended")
        print("a way home: no focus after \(left.timeIntervalSince(pressed)) s, suspended \(Date().timeIntervalSince(left)) s later")
        Thread.sleep(forTimeInterval: 1)
        read = lines().count
        Thread.sleep(forTimeInterval: 2)
        XCTAssertNil(find(["frame 1 "], 0), "it draws although nobody sees it")
        app.activate()
        waitFor("notice Resumed")
        // In any order.
        let resumed = read
        waitFor("frame 1 ")
        read = resumed
        waitFor("Focus(true)")
        picture("back")
    }

    func testAddresses() {
        start()
        app.open(URL(string: "mosaic:hello?a=1")!)
        waitFor("notice Open", "mosaic:hello?a=1")
        // Started for it. Then it has no variables, and doesn't know where to write.
        app.terminate()
        app.open(URL(string: "mosaic:again")!)
        let field = app.textFields["Text"]
        XCTAssert(field.waitForExistence(timeout: 20))
        until("it knows the address") { field.value as? String == "mosaic:again" }
    }

    /// Tells the probe to do something.
    private func tell(_ line: String) {
        let line = line.replacingOccurrences(of: " ", with: "+").replacingOccurrences(of: "|", with: "%7C")
            .replacingOccurrences(of: "<", with: "%3C").replacingOccurrences(of: ">", with: "%3E")
        app.open(URL(string: "mosaic:tell/" + line)!)
    }

    func testNotifications() {
        let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let banner = system.descendants(matching: .any).matching(identifier: "NotificationShortLookView").firstMatch
        start()
        let allow = system.buttons["Allow"]
        XCTAssertFalse(allow.exists, "it asks before the first one")
        tell("notify Hello|<b>bold</b> text")
        if allow.waitForExistence(timeout: 20) {
            picture("question")
            allow.tap()
        }
        waitFor("notice Notification(RequestId(1), Shown)")
        XCTAssert(banner.waitForExistence(timeout: 20))
        picture("banner")
        XCTAssert(banner.label.contains("<b>bold</b> text"), banner.label)
        banner.tap()
        waitFor("notice Notification(RequestId(1), Clicked)")
        // With buttons, which are under it.
        tell("notify Buttons|text|Yes|No")
        waitFor("notice Notification(RequestId(2), Shown)")
        let no = system.buttons["No"]
        for i in 0..<4 where !no.exists {
            // On a slow machine the banner goes away before the finger is there.
            if banner.waitForExistence(timeout: 5) {
                if i % 2 == 0 {
                    banner.press(forDuration: 1.5)
                } else {
                    // Pulling it down does the same.
                    let middle = banner.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
                    middle.press(forDuration: 0.1, thenDragTo: middle.withOffset(CGVector(dx: 0, dy: 300)))
                }
            }
            if !no.waitForExistence(timeout: 5) {
                tell("renotify 2 Buttons|text|Yes|No")
            }
        }
        if no.exists {
            picture("buttons")
            no.tap()
            waitFor("notice Notification(RequestId(2), Action(1))")
        } else {
            XCTAssert(isPad, "no buttons")
            print("skipped: the simulator of the iPad doesn't open the notification, so there are no buttons to press")
        }
        tell("notify Third|text")
        waitFor("notice Notification(RequestId(3), Shown)")
        XCTAssert(banner.waitForExistence(timeout: 20))
        tell("renotify 3 Fourth|text")
        waitFor("notice Notification(RequestId(3), Shown)")
        until("the other one is there") { banner.exists && banner.label.contains("Fourth") }
        tell("withdraw 3")
        until("it is gone") { !banner.exists }
        XCTAssertNil(find(["notice Notification"], 1))
        // At a time, also when the program has ended by then.
        tell("plan never 4000 Never|text")
        waitFor("notice Notification(RequestId(4), Planned)")
        tell("unplan never")
        tell("plan soon 12000 Soon|text")
        waitFor("notice Notification(RequestId(5), Planned)")
        XCTAssertFalse(banner.waitForExistence(timeout: 1), "it is there before its time")
        app.terminate()
        XCTAssert(banner.waitForExistence(timeout: 40), "it comes although the program has ended")
        picture("planned")
        XCTAssert(banner.label.contains("Soon"), banner.label)
    }

    /// What the probe says for these bytes.
    private func sum(_ bytes: Data) -> String {
        let sum = bytes.reduce(UInt32(1)) { $0 &* 31 &+ UInt32(bitPattern: Int32(Int8(bitPattern: $1))) }
        return "content \(bytes.count) bytes, sum \(sum)"
    }

    /// The system asks when a program reads what another one has copied.
    private var allow: XCUIElement { XCUIApplication(bundleIdentifier: "com.apple.springboard").buttons["Allow Paste"] }

    /// Reads something in the program with the tests, which has to be in front for that.
    private func paste(_ type: String) -> Data? {
        final class Answer: @unchecked Sendable {
            let lock = NSLock()
            var data: Data??
        }
        let answer = Answer()
        // The question of the system holds up whoever asks for more than the names of the types.
        DispatchQueue.global().async {
            let items = UIPasteboard.general.itemProviders
            let bring = { (data: Data?) in answer.lock.withLock { answer.data = .some(data) } }
            guard let item = items.first(where: { $0.registeredTypeIdentifiers.contains(type) }) else {
                return bring(nil)
            }
            _ = item.loadDataRepresentation(forTypeIdentifier: type) { data, _ in bring(data) }
        }
        until("\(type) is there") {
            if allow.exists {
                allow.tap()
            }
            return answer.lock.withLock { answer.data != nil }
        }
        return answer.data ?? nil
    }

    /// Does something in the program with the tests, in front of the probe, and goes back.
    private func elsewhere(_ use: () -> Void) {
        let own = XCUIApplication(bundleIdentifier: Bundle.main.bundleIdentifier!)
        own.activate()
        XCTAssert(own.wait(for: .runningForeground, timeout: patience))
        use()
        app.activate()
        waitFor("Focus(true)")
    }

    func testClipboard() {
        start()
        let own = UTType(mimeType: "application/x-own")!.identifier
        tell("offer html=<b>bold</b>|later:500:png=64x48|text=plain|application/x-own=one")
        waitFor("done offer")
        // What it has copied itself.
        tell("forms")
        waitFor("ClipboardForms", "[Html, Png, Text, Other(\"application/x-own\")]")
        tell("read text")
        waitFor("ClipboardContent", "Text(\"plain\")")
        // The system wants all of it at once, although nobody has asked for it yet.
        until("the picture is made") { lines().contains("makes png on another thread") }
        elsewhere {
            let types = UIPasteboard.general.types
            print("a clipboard has \(types)")
            for type in ["public.html", "public.png", "public.utf8-plain-text", own] {
                XCTAssert(types.contains(type), type)
            }
            XCTAssertEqual(paste("public.utf8-plain-text"), Data("plain".utf8))
            XCTAssertEqual(paste(own), Data("one".utf8))
            XCTAssert(String(decoding: paste("public.html") ?? Data(), as: UTF8.self).contains("<b>bold</b>"))
            let picture = UIImage(data: paste("public.png") ?? Data())
            XCTAssertEqual(picture?.size, CGSize(width: 64, height: 48))
        }

        // What others have copied.
        let picture = UIGraphicsImageRenderer(size: CGSize(width: 30, height: 20)).pngData { context in
            UIColor.red.setFill()
            context.fill(CGRect(x: 5, y: 5, width: 10, height: 10))
        }
        elsewhere {
            let html = Data("<i>small</i>".utf8)
            UIPasteboard.general.items = [["public.png": picture, "public.html": html, "public.utf8-plain-text": "small", own: Data([7, 0, 9])]]
        }
        tell("forms")
        let forms = waitFor("ClipboardForms", "Png")
        for form in ["Html", "Text", "Other(\"application/x-own\")"] {
            XCTAssert(forms.contains(form), forms)
        }
        XCTAssertFalse(allow.waitForExistence(timeout: 2), "it asks although nothing is read")
        for (form, content) in [
            ("png", sum(picture)), ("text", "Text(\"small\")"), ("html", "<i>small</i>"), ("application/x-own", sum(Data([7, 0, 9]))), ("image/jpeg", "None"),
        ] {
            tell("read " + form)
            until("the answer for \(form)") {
                if allow.exists {
                    allow.tap()
                }
                return find([content], 0) != nil
            }
        }

        // Files.
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("a file.txt")
        try? Data("in the file".utf8).write(to: file)
        elsewhere {
            let item = NSItemProvider(contentsOf: file)!
            item.suggestedName = "a file"
            UIPasteboard.general.itemProviders = [item]
        }
        tell("read files")
        var answer: String?
        until("the file") {
            if allow.exists {
                allow.tap()
            }
            answer = find(["ClipboardContent", "Files(["], 0)
            return answer != nil
        }
        let path = answer!.split(separator: "\"")[1]
        // The system doesn't always say how it was called, but always gives the ending.
        print("a clipboard gives a file as \(path)")
        XCTAssert(path.hasSuffix(".txt"))
        XCTAssertEqual(try? String(contentsOfFile: String(path), encoding: .utf8), "in the file")
    }

    func testAccessibility() {
        start()
        let button = app.buttons["Press me"]
        XCTAssert(button.waitForExistence(timeout: 20))
        print(app.debugDescription)
        let scale = Double(XCUIScreen.main.screenshot().image.scale)
        XCTAssertEqual(button.frame.minX, 10 / scale, accuracy: 0.5)
        XCTAssertEqual(button.frame.width, 100 / scale, accuracy: 0.5)
        XCTAssert(app.descendants(matching: .any)["Check me"].exists)
        // VoiceOver does this with two taps.
        app.descendants(matching: .any)["Check me"].tap()
        waitFor("Pointer", "phase: Down")
    }

    /// The system knows which field has the keyboard. Without that, tests of programs can't type into it.
    func testTyping() {
        start(["PROBE_TEXT": "1"])
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 20))
        let introduction = app.buttons["Continue"]
        if introduction.waitForExistence(timeout: 2) { introduction.tap() }
        let field = app.textFields["Text"]
        XCTAssert(field.waitForExistence(timeout: 20))
        until("the field has the keyboard") { field.value(forKey: "hasKeyboardFocus") as? Bool == true }
        field.typeText("Milk")
        until("the text is there") { lines().contains { $0.lowercased() == "text \"milk\"" } }
        until("the field says it") { (field.value as? String)?.lowercased() == "milk" }
    }

    /// For a while: which of these lets tests type.
    func testDiagnose() {
        continueAfterFailure = true
        let out = folder.appendingPathComponent("diagnose.log")
        var text = ""
        func say(_ line: String) {
            text += line + "\n"
            try? text.write(to: out, atomically: true, encoding: .utf8)
        }
        for variant in ["none", "native", "responder", "inner", "traits"] {
            start(["PROBE_TEXT": "1", "PROBE_VARIANT": variant])
            _ = app.keyboards.firstMatch.waitForExistence(timeout: 20)
            let introduction = app.buttons["Continue"]
            if introduction.waitForExistence(timeout: 2) { introduction.tap() }
            let field = app.textFields[variant == "native" ? "Native" : "Text"]
            say("=== \(variant): exists \(field.waitForExistence(timeout: 20))")
            Thread.sleep(forTimeInterval: 2)
            guard field.exists else { say(app.debugDescription); continue }
            say("hasKeyboardFocus: \(String(describing: field.value(forKey: "hasKeyboardFocus")))")
            say("keyboards: \(app.keyboards.count)")
            say(app.debugDescription)
            XCTExpectFailure("typing", options: .nonStrict()) { field.typeText("Milk") }
            Thread.sleep(forTimeInterval: 2)
            say("value: \(String(describing: field.value)), lines: \(lines().filter { $0.hasPrefix("text ") })")
            app.terminate()
        }
    }

    /// The last one, because the system keeps the size.
    func testWindow() throws {
        try XCTSkipUnless(isPad, "only iPads have windows")
        start()
        let (width, height) = (app.frame.width, app.frame.height)
        // The grip is the system's, which sometimes ignores it soon after the start. The program doesn't hear of the touch either way.
        let tries = (1...3).first { _ in
            at(width - 6, height - 6).press(forDuration: 0.5, thenDragTo: at(width - 300, height - 400))
            return find(["Resized"], 6) != nil
        }
        guard let tries else { return XCTFail("the window keeps its size") }
        Thread.sleep(forTimeInterval: 2)
        picture("smaller")
        // It goes on a little after the finger, and has sizes that it prefers.
        let window = app.windows.firstMatch
        print("a window of \(window.frame), before \(width) x \(height), after \(tries) drags")
        XCTAssertLessThan(number("width", in: metrics()), width - 200)
        XCTAssertLessThan(number("height", in: metrics()), height - 200)
        XCTAssertEqual(number("width", in: metrics()), window.frame.width, accuracy: 1)
        XCTAssertEqual(number("height", in: metrics()), window.frame.height, accuracy: 1)
        window.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 100, dy: 300)).tap()
        let line = waitFor("Pointer", "phase: Down")
        XCTAssertEqual(number("x", in: line), 100, accuracy: 1)
        XCTAssertEqual(number("y", in: line), 300, accuracy: 1)
    }

    func testAnimation() {
        start(["PROBE_ANIMATE": "1", "PROBE_LOG_FRAMES": "1"])
        Thread.sleep(forTimeInterval: 4)
        let frames = lines().filter { $0.hasPrefix("frame 1 ") }
        let times = frames.map { number("time", in: $0) }.suffix(frames.count / 2)
        let rate = Double(times.count - 1) / (times.last! - times.first!) * 1000
        print("\(rate) frames per second")
        XCTAssertGreaterThan(rate, 10)
        XCTAssertLessThan(rate, 125)
        XCTAssert(zip(times, times.dropFirst()).allSatisfy { $0 < $1 })
    }
}
