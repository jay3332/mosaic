import SwiftUI

struct RowsView: View {
    @State private var rows: [Row]
    /// The rows that the filter lets through.
    @State private var shown: [Row]
    @State private var filter = ""
    @State private var position = ScrollPosition(edge: .top)

    init() {
        let rows = makeRows(10_000)
        _rows = State(initialValue: rows)
        _shown = State(initialValue: rows)
    }

    var body: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 8) {
                TextField("Filter", text: $filter, prompt: Text("Filter"))
                    .accessibilityIdentifier("filter")
                Text(verbatim: "\(shown.count) of \(rows.count)")
                    .accessibilityIdentifier("shown")
            }
            .padding(16)
            .frame(height: 96, alignment: .top)

            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(shown) { RowView(row: $0) }
                }
            }
            .scrollPosition($position)
        }
        .onChange(of: filter) {
            let text = filter.lowercased()
            shown = text.isEmpty ? rows : rows.filter { $0.label.contains(text) }
            position.scrollTo(edge: .top)
        }
    }
}

struct RowView: View {
    let row: Row

    var body: some View {
        HStack(spacing: 0) {
            Text(verbatim: "\(row.id)")
                .foregroundStyle(.secondary)
                .frame(width: 64, alignment: .leading)
                .accessibilityIdentifier("number")
            Text(verbatim: row.label)
                .accessibilityIdentifier("label")
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 16)
        .frame(height: 32)
    }
}

@main struct RowsApp: App {
    var body: some Scene {
        Window("Rows", id: "rows") { RowsView() }
            .defaultSize(width: 800, height: 600)
    }
}
