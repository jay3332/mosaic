import AppKit

@main
enum Rows {
    @MainActor
    static func main() {
        Application.run("Rows", RowsController())
    }
}

final class RowsController: NSViewController, NSTableViewDataSource, NSTableViewDelegate, NSTextFieldDelegate {
    private let all = rows(10_000)
    private lazy var shown = all
    private let filter = NSTextField()
    private let count = NSTextField(labelWithString: "")
    private let table = NSTableView()

    override func loadView() {
        filter.placeholderString = "Filter"
        filter.delegate = self

        for (column, width) in [(Column.id, 80.0), (Column.label, 720.0)] {
            let made = NSTableColumn(identifier: column)
            made.width = width
            table.addTableColumn(made)
        }
        table.headerView = nil
        table.style = .plain
        table.rowHeight = 32
        table.intercellSpacing = .zero
        table.selectionHighlightStyle = .none
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        table.dataSource = self
        table.delegate = self
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true
        scroll.automaticallyAdjustsContentInsets = false

        view = NSView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
        for part in [filter, count, scroll] {
            part.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(part)
        }
        NSLayoutConstraint.activate([
            filter.topAnchor.constraint(equalTo: view.topAnchor, constant: 16),
            filter.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 16),
            filter.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -16),
            count.topAnchor.constraint(equalTo: filter.bottomAnchor, constant: 8),
            count.leadingAnchor.constraint(equalTo: filter.leadingAnchor),
            scroll.topAnchor.constraint(equalTo: view.topAnchor, constant: 96),
            scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
        showCount()
    }

    private func showCount() {
        count.stringValue = "\(shown.count) of \(all.count)"
    }

    func controlTextDidChange(_ notification: Notification) {
        shown = all.matching(filter.stringValue)
        table.reloadData()
        table.scroll(.zero)
        showCount()
    }

    func numberOfRows(in tableView: NSTableView) -> Int {
        shown.count
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        guard let column = tableColumn?.identifier else { return nil }
        let cell = tableView.makeView(withIdentifier: column, owner: nil) as? Cell ?? Cell(column)
        cell.textField?.stringValue = column == Column.id ? String(shown[row].id) : shown[row].label
        return cell
    }
}

enum Column {
    static let id = NSUserInterfaceItemIdentifier("id")
    static let label = NSUserInterfaceItemIdentifier("label")
}

final class Cell: NSTableCellView {
    init(_ column: NSUserInterfaceItemIdentifier) {
        super.init(frame: .zero)
        identifier = column
        let text = NSTextField(labelWithString: "")
        text.lineBreakMode = .byTruncatingTail
        text.textColor = column == Column.id ? .secondaryLabelColor : .labelColor
        text.translatesAutoresizingMaskIntoConstraints = false
        addSubview(text)
        textField = text
        NSLayoutConstraint.activate([
            text.leadingAnchor.constraint(equalTo: leadingAnchor, constant: column == Column.id ? 16 : 0),
            text.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            text.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("Cells are made in code")
    }
}
