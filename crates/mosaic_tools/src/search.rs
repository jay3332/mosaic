//! Finding things by words: for documentation and icons.

use std::collections::{BTreeMap, HashMap};

use mosaic_base::diagnostic::closest;

/// Things that can be found by the words that describe them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Index {
    /// For every word, in its [stem](stem), what it describes and how well.
    words: BTreeMap<String, HashMap<usize, f32>>,
    count: usize,
}

/// A thing that was found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Hit {
    /// The number that it was added with.
    pub thing: usize,
    /// How well it fits, compared with the others.
    pub score: f32,
    /// Whether all words of the question describe it.
    pub complete: bool,
}

impl Index {
    /// Adds words that describe a thing. `weight` tells how much they say about it.
    pub fn add(&mut self, thing: usize, text: &str, weight: f32) {
        self.count = self.count.max(thing + 1);
        for word in words(text) {
            let known = self.words.entry(stem(&word)).or_default();
            let best = known.entry(thing).or_insert(0.0);
            *best = best.max(weight);
        }
    }

    /// Adds the words of a name. Each of them says less beside others: who asks for a title means `Title` before `set_title`.
    pub fn add_name(&mut self, thing: usize, name: &str, weight: f32) {
        let count = words(name).len().max(1);
        self.add(thing, name, weight * (0.45 + 0.55 / count as f32));
    }

    /// Everything that at least one of the words describes, the best first.
    pub fn search(&self, question: &str) -> Vec<Hit> {
        let mut asked = words(question);
        // "a list of the names" asks for lists and names. If there is nothing else, those words count.
        if asked.iter().any(|word| !is_filler(word)) {
            asked.retain(|word| !is_filler(word));
        }
        let mut stems: Vec<String> = asked.iter().map(|word| stem(word)).collect();
        stems.sort();
        stems.dedup();
        let mut scores: HashMap<usize, (f32, usize)> = HashMap::new();
        for asked in &stems {
            // Words of the index that fit, and how well.
            let mut fitting: Vec<(&str, f32)> = Vec::new();
            if self.words.contains_key(asked) {
                fitting.push((asked, 1.0));
            }
            // The start of a word, as people type it.
            if asked.chars().count() >= 3 {
                let longer = self.words.range(asked.clone()..);
                let longer = longer.take_while(|(word, _)| word.starts_with(asked.as_str()));
                fitting.extend(longer.filter(|(word, _)| *word != asked).map(|(word, _)| {
                    (word.as_str(), 0.5 * asked.len() as f32 / word.len() as f32)
                }));
            }
            if fitting.is_empty() {
                fitting.extend(self.similar(asked).map(|word| (word, 0.6)));
            }
            // A word that describes little says more.
            let found = fitting.iter().map(|(word, _)| self.words[*word].len());
            let found: usize = found.sum();
            let rarity = (1.0 + self.count as f32 / found as f32).ln();
            let mut best: HashMap<usize, f32> = HashMap::new();
            for (word, how_well) in fitting {
                for (thing, weight) in &self.words[word] {
                    let score = weight * rarity * how_well;
                    let best = best.entry(*thing).or_insert(0.0);
                    *best = best.max(score);
                }
            }
            for (thing, score) in best {
                let all = scores.entry(thing).or_insert((0.0, 0));
                all.0 += score;
                all.1 += 1;
            }
        }
        let mut hits: Vec<Hit> = scores
            .into_iter()
            .map(|(thing, (score, found))| {
                let part = found as f32 / stems.len() as f32;
                Hit {
                    thing,
                    score: score * part * part,
                    complete: found == stems.len(),
                }
            })
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.thing.cmp(&b.thing)));
        hits
    }

    /// The word that somebody has misspelled.
    fn similar(&self, word: &str) -> Option<&str> {
        // A name is meant more often than a word in a text.
        let best = |things: &HashMap<usize, f32>| things.values().fold(0.0f32, |a, b| a.max(*b));
        let top = self.words.values().map(best).fold(0.0f32, f32::max);
        let all = self.words.iter();
        let names = all.clone().filter(|(_, things)| best(things) >= top * 0.5);
        closest(word, names.map(|(name, _)| name.as_str()))
            .or_else(|| closest(word, all.map(|(name, _)| name.as_str())))
    }
}

/// Whether a text has a word of a question, or one that starts like it.
pub(crate) fn has_word_of(text: &str, question: &str) -> bool {
    let stems = |text| words(text).into_iter().map(|word| stem(&word));
    let asked: Vec<_> = stems(question).filter(|word| !is_filler(word)).collect();
    stems(text).any(|word| asked.iter().any(|asked| word.starts_with(asked.as_str())))
}

/// The words of a text or name in lower case: `TextField`, `text_field` and `text field` have the same two.
pub(crate) fn words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    for run in text.split(|c: char| !c.is_alphanumeric()) {
        let mut word = String::new();
        let mut was_lower = false;
        for c in run.chars() {
            if c.is_uppercase() && was_lower {
                words.push(std::mem::take(&mut word));
            }
            was_lower = c.is_lowercase();
            word.extend(c.to_lowercase());
        }
        if !word.is_empty() {
            words.push(word);
        }
    }
    words
}

/// Words that say nothing about what is looked for.
fn is_filler(word: &str) -> bool {
    const FILLERS: &[&str] = &[
        "a",
        "an",
        "and",
        "as",
        "at",
        "be",
        "by",
        "can",
        "do",
        "does",
        "for",
        "from",
        "how",
        "i",
        "in",
        "into",
        "is",
        "it",
        "me",
        "my",
        "of",
        "on",
        "or",
        "some",
        "something",
        "that",
        "the",
        "this",
        "three",
        "to",
        "two",
        "use",
        "what",
        "when",
        "which",
        "with",
    ];
    FILLERS.contains(&word)
}

/// The part of an English word that its forms share. `deleting`, `deletes` and `deleted` are all `delet`.
fn stem(word: &str) -> String {
    let mut stem = word.to_owned();
    if !word.is_ascii() || word.len() < 4 {
        return stem;
    }
    if let Some(start) = stem.strip_suffix("ies") {
        stem = format!("{start}y");
    } else if stem.ends_with('s') && !["ss", "us", "is"].iter().any(|end| stem.ends_with(end)) {
        stem.pop();
        if ["ch", "sh", "ss", "x"]
            .iter()
            .any(|end| stem.strip_suffix('e').is_some_and(|s| s.ends_with(end)))
        {
            stem.pop();
        }
    }
    for (ending, shortest) in [("ing", 6), ("ed", 5), ("er", 6), ("ion", 7)] {
        let has_ending = stem.len() >= shortest && stem.ends_with(ending);
        let rest = &stem[..stem.len() - if has_ending { ending.len() } else { 0 }];
        let is_word = rest.contains(['a', 'e', 'i', 'o', 'u', 'y'])
            && (ending != "ion" || rest.ends_with(['s', 't']));
        if has_ending && is_word {
            stem = rest.to_owned();
            // `running`, but `filling`.
            let bytes = stem.as_bytes();
            if let [.., a, b] = bytes
                && a == b
                && !b"aeioulsz".contains(b)
            {
                stem.pop();
            }
            break;
        }
    }
    if stem.len() > 3 && stem.ends_with('e') {
        stem.pop();
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_the_words_of_sentences() {
        assert_eq!(words("TextField"), ["text", "field"]);
        assert_eq!(
            words("text_field.on_change"),
            ["text", "field", "on", "change"]
        );
        assert_eq!(words("Reads  UTF8, or `x`!"), ["reads", "utf8", "or", "x"]);
        assert_eq!(words("trash-2"), ["trash", "2"]);
        assert_eq!(words("größer ΑΒ"), ["größer", "αβ"]);
    }

    #[test]
    fn forms_of_a_word_are_one() {
        for forms in [
            &["delete", "deletes", "deleting", "deleted", "deletion"][..],
            &["animate", "animation", "animating", "animations"],
            &["run", "running", "runs"],
            &["entry", "entries"],
            &["pick", "picker", "picking"],
            &["box", "boxes"],
            &["scroll", "scrolling", "scrolls"],
            &["select", "selection", "selected"],
            &["press", "presses", "pressed"],
            &["slide", "slider"],
        ] {
            let first = stem(forms[0]);
            for form in forms {
                assert_eq!(stem(form), first, "{form}");
            }
        }
        // Not everything that looks like an ending is one.
        for word in ["ring", "bed", "status", "this", "class", "red", "ios"] {
            assert_eq!(stem(word), word);
        }
    }

    #[test]
    fn a_text_has_words_of_a_question() {
        assert!(has_word_of("Sorted by what it gives", "sorting an array"));
        assert!(has_word_of("the configuration", "config"));
        assert!(!has_word_of("an item", "sorting an array"));
    }

    #[test]
    fn the_best_comes_first() {
        let mut index = Index::default();
        for (i, (name, text)) in [
            ("Dialog", "a window in front of everything"),
            ("Window", "a window with a title"),
            ("List", "many things below each other"),
            ("Windowed", "a list that only makes what is seen"),
        ]
        .into_iter()
        .enumerate()
        {
            index.add(i, name, 10.0);
            index.add(i, text, 1.0);
        }
        let find = |question: &str| -> Vec<usize> {
            index.search(question).iter().map(|hit| hit.thing).collect()
        };
        assert_eq!(find("window")[0], 1);
        assert_eq!(find("the windows in front")[0], 0);
        assert_eq!(find("lst"), find("list"));
        assert_eq!(find("list")[..2], [2, 3]);
        assert_eq!(find("dia"), [0]);
        assert_eq!(find("zebra"), [] as [usize; 0]);
        assert_eq!(find(""), [] as [usize; 0]);
        assert!(!index.search("dialog zebra")[0].complete);
        // With nothing but fillers, those count.
        assert!(!find("with a").is_empty());
    }
}
