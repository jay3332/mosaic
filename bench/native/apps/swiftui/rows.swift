import SwiftUI

@main
struct RowsApp: App {
    var body: some Scene {
        Window("Rows", id: "rows") {
            RowsView()
        }
        .defaultSize(width: 800, height: 600)
    }
}

/// The rows that contain a text.
struct Found {
    static let all = rows(10_000)

    let text: String
    let matches: [Row]

    init(_ text: String) {
        self.text = text
        matches = Self.all.matching(text)
    }
}

struct RowsView: View {
    @State private var filter = ""
    @State private var found = Found("")

    var body: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 8) {
                TextField("Filter", text: $filter)
                    .textFieldStyle(.roundedBorder)
                Text(verbatim: "\(found.matches.count) of \(Found.all.count)")
            }
            .padding(16)
            .frame(height: 96, alignment: .top)
            ScrollViewReader { list in
                List(found.matches) { row in
                    RowView(row: row)
                        .listRowInsets(EdgeInsets())
                        .listRowSeparator(.hidden)
                }
                .listStyle(.plain)
                .environment(\.defaultMinListRowHeight, 32)
                // Once the list has the new rows.
                .onChange(of: found.text) {
                    if let first = found.matches.first {
                        list.scrollTo(first.id, anchor: .top)
                    }
                }
            }
        }
        .onChange(of: filter) { found = Found(filter) }
    }
}

struct RowView: View {
    let row: Row

    var body: some View {
        HStack(spacing: 0) {
            Text(verbatim: "\(row.id)")
                .foregroundStyle(.secondary)
                .frame(width: 64, alignment: .leading)
            Text(verbatim: row.label)
        }
        .padding(.leading, 16)
        .frame(maxWidth: .infinity, minHeight: 32, maxHeight: 32, alignment: .leading)
    }
}
