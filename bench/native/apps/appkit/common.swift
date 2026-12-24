import AppKit

final class AppDelegate: NSObject, NSApplicationDelegate {
    private let window: NSWindow

    init(title: String, content: NSViewController) {
        let size = NSSize(width: 800, height: 600)
        window = NSWindow(contentRect: NSRect(origin: .zero, size: size), styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: true)
        super.init()
        window.title = title
        window.contentViewController = content
        window.setContentSize(size)
        window.center()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    static func run(_ title: String, content: NSViewController) {
        let app = NSApplication.shared
        let delegate = AppDelegate(title: title, content: content)
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        app.mainMenu = menu(title)
        withExtendedLifetime(delegate) { app.run() }
    }

    private static func menu(_ title: String) -> NSMenu {
        func submenu(_ title: String, _ items: [NSMenuItem]) -> NSMenuItem {
            let item = NSMenuItem(), menu = NSMenu(title: title)
            menu.items = items
            item.submenu = menu
            return item
        }
        let menu = NSMenu()
        menu.items = [
            submenu(title, [
                NSMenuItem(title: "Hide \(title)", action: #selector(NSApplication.hide), keyEquivalent: "h"),
                NSMenuItem(title: "Quit \(title)", action: #selector(NSApplication.terminate), keyEquivalent: "q"),
            ]),
            submenu("Edit", [
                NSMenuItem(title: "Undo", action: Selector(("undo:")), keyEquivalent: "z"),
                NSMenuItem(title: "Redo", action: Selector(("redo:")), keyEquivalent: "Z"),
                .separator(),
                NSMenuItem(title: "Cut", action: #selector(NSText.cut), keyEquivalent: "x"),
                NSMenuItem(title: "Copy", action: #selector(NSText.copy), keyEquivalent: "c"),
                NSMenuItem(title: "Paste", action: #selector(NSText.paste), keyEquivalent: "v"),
                NSMenuItem(title: "Select All", action: #selector(NSText.selectAll), keyEquivalent: "a"),
            ]),
            submenu("Window", [
                NSMenuItem(title: "Close", action: #selector(NSWindow.performClose), keyEquivalent: "w"),
                NSMenuItem(title: "Minimize", action: #selector(NSWindow.performMiniaturize), keyEquivalent: "m"),
            ]),
        ]
        return menu
    }
}

final class FlippedView: NSView {
    override var isFlipped: Bool { true }
}

func label(_ text: String = "", size: CGFloat = NSFont.systemFontSize, color: NSColor = .labelColor, id: String? = nil) -> NSTextField {
    let field = NSTextField(labelWithString: text)
    field.font = .systemFont(ofSize: size)
    field.textColor = color
    field.setAccessibilityIdentifier(id)
    return field
}

func button(_ title: String, id: String, target: AnyObject, action: Selector) -> NSButton {
    let button = NSButton(title: title, target: target, action: action)
    button.setAccessibilityIdentifier(id)
    button.setContentHuggingPriority(.defaultHigh, for: .horizontal)
    return button
}

func input(_ text: String = "", placeholder: String = "", label: String, id: String, delegate: NSTextFieldDelegate) -> NSTextField {
    let field = NSTextField(string: text)
    field.placeholderString = placeholder
    field.usesSingleLineMode = true
    field.cell?.isScrollable = true
    field.delegate = delegate
    field.setAccessibilityLabel(label)
    field.setAccessibilityIdentifier(id)
    field.setContentHuggingPriority(.defaultLow, for: .horizontal)
    return field
}

func stack(_ orientation: NSUserInterfaceLayoutOrientation, spacing: CGFloat, _ views: [NSView]) -> NSStackView {
    let stack = NSStackView(views: views)
    stack.orientation = orientation
    stack.distribution = .fill
    stack.spacing = spacing
    stack.alignment = orientation == .vertical ? .leading : .centerY
    return stack
}
