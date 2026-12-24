import AppKit

private final class Item {
    var text: String
    var isDone = false

    init(_ text: String) { self.text = text }
}

private enum Filter: String, CaseIterable {
    case all = "All", open = "Open", done = "Done"

    func shows(_ item: Item) -> Bool {
        switch self {
        case .all: true
        case .open: !item.isDone
        case .done: item.isDone
        }
    }
}

final class TodoController: NSViewController {
    private var items: [Item] = []
    private var filter = Filter.all

    private lazy var draft = input(placeholder: "What needs doing?", label: "New item", id: "draft", delegate: self)
    private lazy var add = button("Add", id: "add", target: self, action: #selector(addItem))
    private lazy var filters = NSSegmentedControl(labels: Filter.allCases.map(\.rawValue), trackingMode: .selectOne, target: self, action: #selector(changeFilter))
    private let left = label(id: "left")
    private let list = stack(.vertical, spacing: 0, [])
    private let empty = label("Nothing here", color: .secondaryLabelColor, id: "empty")
    private lazy var clear = button("Clear done", id: "clear", target: self, action: #selector(clearDone))

    override func loadView() {
        add.isEnabled = false
        filters.selectedSegment = 0
        let form = stack(.horizontal, spacing: 8, [draft, add])
        let page = stack(.vertical, spacing: 12, [label("To do", size: 32), form, filters, left, list, empty, clear])

        let document = FlippedView(), scroll = NSScrollView()
        scroll.documentView = document
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        document.addSubview(page)
        document.translatesAutoresizingMaskIntoConstraints = false
        page.translatesAutoresizingMaskIntoConstraints = false
        let width = page.widthAnchor.constraint(equalTo: document.widthAnchor, constant: -32)
        width.priority = .windowSizeStayPut - 1
        NSLayoutConstraint.activate([
            document.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
            document.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            document.widthAnchor.constraint(equalTo: scroll.contentView.widthAnchor),
            page.topAnchor.constraint(equalTo: document.topAnchor, constant: 16),
            page.bottomAnchor.constraint(equalTo: document.bottomAnchor, constant: -16),
            page.centerXAnchor.constraint(equalTo: document.centerXAnchor),
            page.widthAnchor.constraint(lessThanOrEqualToConstant: 520),
            width,
            form.widthAnchor.constraint(equalTo: page.widthAnchor),
            list.widthAnchor.constraint(equalTo: page.widthAnchor),
        ])
        view = scroll
        update()
    }

    /// Shows the items that the filter lets through. Views stay with their items.
    private func update() {
        let shown = items.filter(filter.shows)
        let old = list.arrangedSubviews.compactMap { $0 as? ItemView }
        for view in old where !shown.contains(where: { $0 === view.item }) { view.removeFromSuperview() }
        for (index, item) in shown.enumerated() {
            if let view = old.first(where: { $0.item === item }) {
                view.update()
            } else {
                let view = ItemView(item, owner: self)
                list.insertArrangedSubview(view, at: index)
                view.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
            }
        }
        let open = items.count { !$0.isDone }
        left.stringValue = "\(open) left"
        list.isHidden = shown.isEmpty
        empty.isHidden = !shown.isEmpty
        clear.isHidden = open == items.count
    }

    private var draftText: String { draft.stringValue.trimmingCharacters(in: .whitespaces) }

    @objc private func addItem() {
        let text = draftText
        guard !text.isEmpty else { return }
        items.append(Item(text))
        draft.stringValue = ""
        add.isEnabled = false
        update()
    }

    @objc private func changeFilter() {
        filter = Filter.allCases[filters.selectedSegment]
        update()
    }

    @objc private func clearDone() {
        items.removeAll(where: \.isDone)
        update()
    }

    fileprivate func toggle(_ item: Item) {
        item.isDone.toggle()
        update()
    }

    fileprivate func remove(_ item: Item) {
        items.removeAll { $0 === item }
        update()
    }

    fileprivate func change(_ item: Item, to text: String) {
        if text.isEmpty {
            remove(item)
        } else {
            item.text = text
            update()
        }
    }
}

extension TodoController: NSTextFieldDelegate {
    func controlTextDidChange(_ notification: Notification) { add.isEnabled = !draftText.isEmpty }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(insertNewline) else { return false }
        addItem()
        return true
    }
}

private final class ItemView: NSView, NSTextFieldDelegate {
    let item: Item
    private unowned let owner: TodoController
    private let row: NSStackView
    private let toggle: NSButton
    private var editor: NSTextField?

    init(_ item: Item, owner: TodoController) {
        self.item = item
        self.owner = owner
        toggle = NSButton(checkboxWithTitle: "", target: nil, action: nil)
        row = stack(.horizontal, spacing: 8, [toggle])
        super.init(frame: .zero)
        toggle.target = self
        toggle.action = #selector(toggleItem)
        toggle.lineBreakMode = .byTruncatingTail
        toggle.setAccessibilityIdentifier("toggle")
        toggle.setContentHuggingPriority(.defaultLow, for: .horizontal)
        toggle.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        row.addArrangedSubview(button("Edit", id: "edit", target: self, action: #selector(startEditing)))
        row.addArrangedSubview(button("Delete", id: "remove", target: self, action: #selector(deleteItem)))
        fill(with: row)
        heightAnchor.constraint(equalToConstant: 40).isActive = true
        update()
    }

    required init?(coder: NSCoder) { fatalError("Not made from a nib") }

    func update() {
        toggle.state = item.isDone ? .on : .off
        toggle.attributedTitle = NSAttributedString(string: item.text, attributes: [
            .font: NSFont.systemFont(ofSize: NSFont.systemFontSize),
            .foregroundColor: item.isDone ? NSColor.secondaryLabelColor : .labelColor,
            .strikethroughStyle: item.isDone ? NSUnderlineStyle.single.rawValue : 0,
        ])
    }

    private func fill(with view: NSView) {
        view.translatesAutoresizingMaskIntoConstraints = false
        addSubview(view)
        NSLayoutConstraint.activate([
            view.leadingAnchor.constraint(equalTo: leadingAnchor),
            view.trailingAnchor.constraint(equalTo: trailingAnchor),
            view.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @objc private func toggleItem() { owner.toggle(item) }
    @objc private func deleteItem() { owner.remove(item) }

    @objc private func startEditing() {
        let editor = input(item.text, label: "Edit item", id: "editor", delegate: self)
        self.editor = editor
        row.isHidden = true
        fill(with: editor)
        window?.makeFirstResponder(editor)
    }

    private func stopEditing() {
        guard let editor else { return }
        self.editor = nil
        editor.removeFromSuperview()
        row.isHidden = false
    }

    func controlTextDidEndEditing(_ notification: Notification) { stopEditing() }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
        switch selector {
        case #selector(insertNewline):
            let text = control.stringValue.trimmingCharacters(in: .whitespaces)
            stopEditing()
            owner.change(item, to: text)
        case #selector(cancelOperation): stopEditing()
        default: return false
        }
        return true
    }
}

@main enum Todo {
    static func main() { AppDelegate.run("To do", content: TodoController()) }
}
