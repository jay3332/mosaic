// The rows for the toolkits in Swift, with the labels of bench/web/shared/data.js.
import Foundation

struct Row: Identifiable, Sendable {
    let id: Int
    let label: String
}

/// The first `count` rows.
func rows(_ count: Int) -> [Row] {
    let adjectives = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy"]
    let colours = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"]
    let nouns = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard"]
    var seed = 1
    func pick(_ words: [String]) -> String {
        seed = seed * 2141 % 1_000_003
        return words[seed % words.count]
    }
    return (1...count).map { id in
        let adjective = pick(adjectives), colour = pick(colours), noun = pick(nouns)
        return Row(id: id, label: "\(adjective) \(colour) \(noun)")
    }
}

extension [Row] {
    /// The rows whose label contains the text, whatever the case.
    func matching(_ text: String) -> [Row] {
        text.isEmpty ? self : filter { $0.label.range(of: text, options: .caseInsensitive) != nil }
    }
}
