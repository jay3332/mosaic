import AppKit

final class RowsController: NSViewController {
    private let rows = makeRows(10_000)
    /// The rows that the filter lets through.
    private lazy var shown = rows
    private lazy var filter = input(placeholder: "Filter", label: "Filter", id: "filter", delegate: self)
    private let count = label(id: "shown")
    private let table = NSTableView()

    override func loadView() {
        for (name, width) in [("number", 80.0), ("label", 100.0)] {
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier(name))
            column.width = width
            table.addTableColumn(column)
        }
        table.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        table.headerView = nil
        table.style = .plain
        table.rowSizeStyle = .custom
        table.rowHeight = 32
        table.intercellSpacing = .zero
        table.selectionHighlightStyle = .none
        table.setAccessibilityLabel("Rows")
        table.dataSource = self
        table.delegate = self

        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.hasVerticalScroller = true

        view = NSView()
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

    private func showCount() { count.stringValue = "\(shown.count) of \(rows.count)" }
}

extension RowsController: NSTextFieldDelegate {
    func controlTextDidChange(_ notification: Notification) {
        let text = filter.stringValue.lowercased()
        shown = text.isEmpty ? rows : rows.filter { $0.label.contains(text) }
        showCount()

        // Fills the views that are there with new rows. `reloadData` would make all of them anew.
        NSAnimationContext.beginGrouping()
        NSAnimationContext.current.duration = 0
        table.noteNumberOfRowsChanged()
        NSAnimationContext.endGrouping()
        table.scroll(.zero)
        var made = IndexSet()
        table.enumerateAvailableRowViews { _, index in if index < shown.count { made.insert(index) } }
        table.reloadData(forRowIndexes: made, columnIndexes: [0, 1])
    }
}

extension RowsController: NSTableViewDataSource, NSTableViewDelegate {
    func numberOfRows(in tableView: NSTableView) -> Int { shown.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row index: Int) -> NSView? {
        guard let id = tableColumn?.identifier else { return nil }
        let isNumber = id.rawValue == "number"
        let cell = tableView.makeView(withIdentifier: id, owner: nil) as? NSTableCellView ?? makeCell(id, isNumber: isNumber)
        cell.textField!.stringValue = isNumber ? String(shown[index].id) : shown[index].label
        return cell
    }

    private func makeCell(_ id: NSUserInterfaceItemIdentifier, isNumber: Bool) -> NSTableCellView {
        let cell = NSTableCellView(), text = label(color: isNumber ? .secondaryLabelColor : .labelColor, id: id.rawValue)
        text.translatesAutoresizingMaskIntoConstraints = false
        cell.identifier = id
        cell.textField = text
        cell.addSubview(text)
        NSLayoutConstraint.activate([
            text.leadingAnchor.constraint(equalTo: cell.leadingAnchor, constant: isNumber ? 16 : 0),
            text.trailingAnchor.constraint(equalTo: cell.trailingAnchor),
            text.centerYAnchor.constraint(equalTo: cell.centerYAnchor),
        ])
        return cell
    }
}

@main enum Rows {
    static func main() { AppDelegate.run("Rows", content: RowsController()) }
}
