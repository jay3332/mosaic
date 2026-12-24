struct Row: Identifiable {
    let id: Int
    let label: String
}

/// The first rows, with the labels of `bench/web/shared/data.js`.
func makeRows(_ count: Int) -> [Row] {
    let adjectives = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy"]
    let colours = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"]
    let nouns = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard"]
    var seed = 1
    func pick(_ words: [String]) -> String {
        seed = seed * 2141 % 1_000_003
        return words[seed % words.count]
    }
    return (1...count).map { Row(id: $0, label: "\(pick(adjectives)) \(pick(colours)) \(pick(nouns))") }
}
