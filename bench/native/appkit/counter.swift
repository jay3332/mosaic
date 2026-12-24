import AppKit

final class CounterController: NSViewController {
    private var count = 0 {
        didSet {
            number.stringValue = String(count)
            less.isEnabled = count > 0
        }
    }
    private let number = label("0", id: "count")
    private lazy var less = button("Less", id: "less", target: self, action: #selector(takeOne))
    private lazy var more = button("More", id: "more", target: self, action: #selector(addOne))

    override func loadView() {
        number.font = .monospacedDigitSystemFont(ofSize: 40, weight: .regular)
        less.isEnabled = false
        let column = stack(.vertical, spacing: 16, [number, stack(.horizontal, spacing: 8, [less, more])])
        column.alignment = .centerX
        column.translatesAutoresizingMaskIntoConstraints = false
        view = NSView()
        view.addSubview(column)
        NSLayoutConstraint.activate([
            column.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            column.centerYAnchor.constraint(equalTo: view.centerYAnchor),
        ])
    }

    @objc private func takeOne() { count -= 1 }
    @objc private func addOne() { count += 1 }
}

@main enum Counter {
    static func main() { AppDelegate.run("Counter", content: CounterController()) }
}
