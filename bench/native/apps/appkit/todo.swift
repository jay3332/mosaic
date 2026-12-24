import AppKit

@main
enum Todo {
    @MainActor
    static func main() {
        Application.run("To do", TodoController())
    }
}

enum Filter: Int, CaseIterable {
    case all, open, done

    var title: String {
        switch self {
        case .all: "All"
        case .open: "Open"
        case .done: "Done"
        }
    }

    func accepts(isDone: Bool) -> Bool {
        self == .all || isDone == (self == .done)
    }
}

extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}

final class TodoController: NSViewController, NSTextFieldDelegate {
    private var items: [ItemView] = []
    private let draft = NSTextField()
    private let addButton = NSButton(title: "Add", target: nil, action: nil)
    private let filters = NSSegmentedControl(labels: Filter.allCases.map(\.title), trackingMode: .selectOne, target: nil, action: nil)
    private let left = NSTextField(labelWithString: "")
    private let list = NSStackView()
    private let nothing = NSTextField(labelWithString: "Nothing here")
    private let clear = NSButton(title: "Clear done", target: nil, action: nil)

    override func loadView() {
        let title = NSTextField(labelWithString: "To do")
        title.font = .systemFont(ofSize: 32)
        draft.placeholderString = "What needs doing?"
        draft.delegate = self
        draft.target = self
        draft.action = #selector(add)
        // Only Enter adds an item, and not leaving the field.
        (draft.cell as? NSTextFieldCell)?.sendsActionOnEndEditing = false
        addButton.target = self
        addButton.action = #selector(add)
        filters.selectedSegment = Filter.all.rawValue
        filters.target = self
        filters.action = #selector(update)
        list.orientation = .vertical
        list.spacing = 8
        nothing.textColor = .secondaryLabelColor
        clear.target = self
        clear.action = #selector(clearDone)

        let entry = NSStackView(views: [draft, addButton])
        entry.spacing = 8
        entry.distribution = .fill
        let column = NSStackView(views: [title, entry, filters, left, list, nothing, clear])
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 12
        let page = Page()
        page.addSubview(column)
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
        scroll.documentView = page
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        column.translatesAutoresizingMaskIntoConstraints = false
        page.translatesAutoresizingMaskIntoConstraints = false
        let wide = column.widthAnchor.constraint(equalToConstant: 520)
        wide.priority = .defaultHigh
        NSLayoutConstraint.activate([
            page.topAnchor.constraint(equalTo: scroll.contentView.topAnchor),
            page.leadingAnchor.constraint(equalTo: scroll.contentView.leadingAnchor),
            page.trailingAnchor.constraint(equalTo: scroll.contentView.trailingAnchor),
            column.topAnchor.constraint(equalTo: page.topAnchor, constant: 16),
            column.bottomAnchor.constraint(equalTo: page.bottomAnchor, constant: -16),
            column.centerXAnchor.constraint(equalTo: page.centerXAnchor),
            column.leadingAnchor.constraint(greaterThanOrEqualTo: page.leadingAnchor, constant: 16),
            wide,
            entry.widthAnchor.constraint(equalTo: column.widthAnchor),
            list.widthAnchor.constraint(equalTo: column.widthAnchor),
        ])
        view = scroll
        update()
    }

    func controlTextDidChange(_ notification: Notification) {
        addButton.isEnabled = !draft.stringValue.trimmed.isEmpty
    }

    @objc private func add() {
        let text = draft.stringValue.trimmed
        if !text.isEmpty {
            let item = ItemView(text, changed: { [weak self] in self?.update() }, deleted: { [weak self] in self?.remove($0) })
            items.append(item)
            list.addArrangedSubview(item)
            item.widthAnchor.constraint(equalTo: list.widthAnchor).isActive = true
            draft.stringValue = ""
            update()
        }
        view.window?.makeFirstResponder(draft)
    }

    private func remove(_ item: ItemView) {
        items.removeAll { $0 === item }
        item.removeFromSuperview()
        update()
    }

    @objc private func clearDone() {
        for item in items where item.isDone { item.removeFromSuperview() }
        items.removeAll(where: \.isDone)
        update()
    }

    @objc private func update() {
        let filter = Filter(rawValue: filters.selectedSegment) ?? .all
        for item in items { item.isHidden = !filter.accepts(isDone: item.isDone) }
        left.stringValue = "\(items.filter { !$0.isDone }.count) left"
        list.isHidden = items.allSatisfy(\.isHidden)
        nothing.isHidden = !list.isHidden
        clear.isHidden = !items.contains(where: \.isDone)
        addButton.isEnabled = !draft.stringValue.trimmed.isEmpty
    }
}

/// What is scrolled. It starts at the top, which other views in AppKit don't.
final class Page: NSView {
    override var isFlipped: Bool { true }
}

final class ItemView: NSStackView, NSTextFieldDelegate {
    private var text: String
    private let changed: () -> Void
    private let deleted: (ItemView) -> Void
    private let box = NSButton(checkboxWithTitle: "", target: nil, action: nil)
    private let editButton = NSButton(title: "Edit", target: nil, action: nil)
    private let deleteButton = NSButton(title: "Delete", target: nil, action: nil)
    private let editor = NSTextField()

    var isDone: Bool { box.state == .on }

    init(_ text: String, changed: @escaping () -> Void, deleted: @escaping (ItemView) -> Void) {
        self.text = text
        self.changed = changed
        self.deleted = deleted
        super.init(frame: .zero)
        box.target = self
        box.action = #selector(toggle)
        editButton.target = self
        editButton.action = #selector(edit)
        deleteButton.target = self
        deleteButton.action = #selector(remove)
        editor.delegate = self
        spacing = 8
        distribution = .fill
        // The text takes the room that the buttons leave.
        box.setContentHuggingPriority(NSLayoutConstraint.Priority(1), for: .horizontal)
        for part in [box, editor, editButton, deleteButton] { addArrangedSubview(part) }
        setEditing(false)
        show()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("Items are made in code")
    }

    private func show() {
        box.attributedTitle = NSAttributedString(string: text, attributes: [
            .font: NSFont.systemFont(ofSize: NSFont.systemFontSize),
            .foregroundColor: isDone ? NSColor.secondaryLabelColor : NSColor.labelColor,
            .strikethroughStyle: isDone ? NSUnderlineStyle.single.rawValue : 0,
        ])
    }

    private func setEditing(_ isEditing: Bool) {
        editor.isHidden = !isEditing
        for part in [box, editButton, deleteButton] { part.isHidden = isEditing }
    }

    @objc private func toggle() {
        show()
        changed()
    }

    @objc private func edit() {
        editor.stringValue = text
        setEditing(true)
        window?.makeFirstResponder(editor)
    }

    @objc private func remove() {
        deleted(self)
    }

    /// Takes the keyboard away from the field, which ends editing.
    private func cancel() {
        window?.makeFirstResponder(nil)
        setEditing(false)
    }

    private func save() {
        let new = editor.stringValue.trimmed
        cancel()
        if new.isEmpty {
            deleted(self)
        } else {
            text = new
            show()
        }
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy command: Selector) -> Bool {
        switch command {
        case #selector(NSResponder.insertNewline(_:)): save()
        case #selector(NSResponder.cancelOperation(_:)): cancel()
        default: return false
        }
        return true
    }

    func controlTextDidEndEditing(_ notification: Notification) {
        setEditing(false)
    }
}
