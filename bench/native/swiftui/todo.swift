import SwiftUI

struct Item: Identifiable {
    let id = UUID()
    var text: String
    var isDone = false
}

enum Filter: String, CaseIterable {
    case all = "All", open = "Open", done = "Done"

    func shows(_ item: Item) -> Bool {
        switch self {
        case .all: true
        case .open: !item.isDone
        case .done: item.isDone
        }
    }
}

struct TodoView: View {
    @State private var items: [Item] = []
    @State private var draft = ""
    @State private var filter = Filter.all

    private var draftText: String { draft.trimmingCharacters(in: .whitespaces) }

    var body: some View {
        let open = items.count { !$0.isDone }
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("To do")
                    .font(.system(size: 32))
                HStack(spacing: 8) {
                    TextField("New item", text: $draft, prompt: Text("What needs doing?"))
                        .onSubmit(add)
                        .accessibilityIdentifier("draft")
                    Button("Add", action: add)
                        .disabled(draftText.isEmpty)
                        .accessibilityIdentifier("add")
                }
                Picker("Show", selection: $filter) {
                    ForEach(Filter.allCases, id: \.self) { Text($0.rawValue) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
                Text("\(open) left")
                    .accessibilityIdentifier("left")
                if items.contains(where: filter.shows) {
                    LazyVStack(spacing: 0) {
                        ForEach($items) { $item in
                            if filter.shows(item) {
                                ItemView(item: $item) { items.removeAll { $0.id == item.id } }
                            }
                        }
                    }
                } else {
                    Text("Nothing here")
                        .foregroundStyle(.secondary)
                        .accessibilityIdentifier("empty")
                }
                if open < items.count {
                    Button("Clear done") { items.removeAll(where: \.isDone) }
                        .accessibilityIdentifier("clear")
                }
            }
            .frame(maxWidth: 520)
            .padding(16)
            .frame(maxWidth: .infinity)
        }
    }

    private func add() {
        guard !draftText.isEmpty else { return }
        items.append(Item(text: draftText))
        draft = ""
    }
}

struct ItemView: View {
    @Binding var item: Item
    let remove: () -> Void
    @State private var change: String?
    @FocusState private var isEditorFocused: Bool

    var body: some View {
        HStack(spacing: 8) {
            if let change {
                TextField("Edit item", text: Binding { change } set: { self.change = $0 })
                    .focused($isEditorFocused)
                    .onAppear { isEditorFocused = true }
                    .onSubmit(save)
                    .onExitCommand { self.change = nil }
                    .onChange(of: isEditorFocused) { if !isEditorFocused { self.change = nil } }
                    .accessibilityIdentifier("editor")
            } else {
                Toggle(isOn: $item.isDone) {
                    Text(verbatim: item.text)
                        .strikethrough(item.isDone)
                        .foregroundStyle(item.isDone ? .secondary : .primary)
                        .lineLimit(1)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(.rect)
                }
                .toggleStyle(.checkbox)
                .accessibilityIdentifier("toggle")
                Button("Edit") { change = item.text }
                    .accessibilityIdentifier("edit")
                Button("Delete", action: remove)
                    .accessibilityIdentifier("remove")
            }
        }
        .frame(height: 40)
    }

    private func save() {
        guard let text = change?.trimmingCharacters(in: .whitespaces) else { return }
        change = nil
        if text.isEmpty { remove() } else { item.text = text }
    }
}

@main struct TodoApp: App {
    var body: some Scene {
        Window("To do", id: "todo") { TodoView() }
            .defaultSize(width: 800, height: 600)
    }
}
