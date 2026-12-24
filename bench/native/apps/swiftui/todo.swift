import SwiftUI

@main
struct TodoApp: App {
    var body: some Scene {
        Window("To do", id: "todo") {
            TodoView()
        }
        .defaultSize(width: 800, height: 600)
    }
}

struct Item: Identifiable {
    let id = UUID()
    var text: String
    var isDone = false
}

enum Filter: String, CaseIterable {
    case all = "All"
    case open = "Open"
    case done = "Done"

    func accepts(_ item: Item) -> Bool {
        self == .all || item.isDone == (self == .done)
    }
}

extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
}

struct TodoView: View {
    @State private var items: [Item] = []
    @State private var filter = Filter.all
    @State private var draft = ""
    @FocusState private var isDrafting: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("To do")
                    .font(.system(size: 32))
                HStack(spacing: 8) {
                    TextField("What needs doing?", text: $draft)
                        .textFieldStyle(.roundedBorder)
                        .focused($isDrafting)
                        .onSubmit(add)
                    Button("Add", action: add)
                        .disabled(draft.trimmed.isEmpty)
                }
                Picker("Show", selection: $filter) {
                    ForEach(Filter.allCases, id: \.self) { filter in
                        Text(filter.rawValue)
                    }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                .fixedSize()
                Text(verbatim: "\(items.filter { !$0.isDone }.count) left")
                if items.contains(where: filter.accepts) {
                    list
                } else {
                    Text("Nothing here")
                        .foregroundStyle(.secondary)
                }
                if items.contains(where: \.isDone) {
                    Button("Clear done") { items.removeAll(where: \.isDone) }
                }
            }
            .frame(maxWidth: 520, alignment: .leading)
            .frame(maxWidth: .infinity)
            .padding(16)
        }
    }

    private var list: some View {
        VStack(spacing: 8) {
            ForEach($items) { $item in
                if filter.accepts(item) {
                    ItemView(item: $item) {
                        items.removeAll { $0.id == item.id }
                    }
                }
            }
        }
    }

    private func add() {
        let text = draft.trimmed
        if !text.isEmpty {
            items.append(Item(text: text))
            draft = ""
        }
        isDrafting = true
    }
}

struct ItemView: View {
    @Binding var item: Item
    let delete: () -> Void

    @State private var isEditing = false
    @State private var text = ""
    @FocusState private var isFocused: Bool

    var body: some View {
        if isEditing {
            TextField("Text", text: $text)
                .textFieldStyle(.roundedBorder)
                .labelsHidden()
                .focused($isFocused)
                .onAppear { isFocused = true }
                .onSubmit(save)
                .onExitCommand { isEditing = false }
                .onChange(of: isFocused) {
                    if !isFocused { isEditing = false }
                }
        } else {
            HStack(spacing: 8) {
                Toggle(isOn: $item.isDone) {
                    Text(verbatim: item.text)
                        .strikethrough(item.isDone)
                        .foregroundStyle(item.isDone ? .secondary : .primary)
                }
                Spacer()
                Button("Edit", action: edit)
                Button("Delete", action: delete)
            }
        }
    }

    private func edit() {
        text = item.text
        isEditing = true
    }

    private func save() {
        isEditing = false
        if text.trimmed.isEmpty {
            delete()
        } else {
            item.text = text.trimmed
        }
    }
}
