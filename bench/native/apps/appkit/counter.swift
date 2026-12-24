import AppKit

@main
enum Counter {
    @MainActor
    static func main() {
        Application.run("Counter", CounterController())
    }
}

final class CounterController: NSViewController {
    private var count = 0 {
        didSet { show() }
    }
    private let number = NSTextField(labelWithString: "")
    private let less = NSButton(title: "Less", target: nil, action: nil)
    private let more = NSButton(title: "More", target: nil, action: nil)

    override func loadView() {
        number.font = .monospacedDigitSystemFont(ofSize: 40, weight: .regular)
        less.target = self
        less.action = #selector(decrease)
        more.target = self
        more.action = #selector(increase)

        let buttons = NSStackView(views: [less, more])
        buttons.spacing = 8
        let column = NSStackView(views: [number, buttons])
        column.orientation = .vertical
        column.spacing = 16
        column.translatesAutoresizingMaskIntoConstraints = false
        view = NSView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
        view.addSubview(column)
        NSLayoutConstraint.activate([
            column.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            column.centerYAnchor.constraint(equalTo: view.centerYAnchor),
        ])
        show()
    }

    private func show() {
        number.integerValue = count
        less.isEnabled = count > 0
    }

    @objc private func decrease() {
        count -= 1
    }

    @objc private func increase() {
        count += 1
    }
}
