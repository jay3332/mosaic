//! The rows for the toolkits in Rust, with the labels of bench/web/shared/data.js.

const ADJECTIVES: [&str; 25] = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint", "clean", "elegant", "easy", "angry", "crazy", "helpful", "mushy", "odd", "unsightly", "adorable", "important", "inexpensive", "cheap", "expensive", "fancy"];
const COLOURS: [&str; 11] = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "brown", "white", "black", "orange"];
const NOUNS: [&str; 13] = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger", "pizza", "mouse", "keyboard"];

#[derive(Clone)]
pub struct Row {
    pub id: usize,
    pub label: String,
}

/// The first `count` rows.
pub fn rows(count: usize) -> Vec<Row> {
    let mut seed = 1;
    let mut pick = |words: &[&'static str]| {
        seed = seed * 2141 % 1_000_003;
        words[seed % words.len()]
    };
    (1..=count).map(|id| Row { id, label: format!("{} {} {}", pick(&ADJECTIVES), pick(&COLOURS), pick(&NOUNS)) }).collect()
}
