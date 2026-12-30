//! Changes in the way that people change programs: arguments, members, statements and words are left out, doubled, or stand in each
//! other's place.

use std::ops::Range;
use std::path::{Path, PathBuf};

use super::dice::Dice;

/// The packages of the examples, or those whose path has the text in `ONLY`.
pub fn packages() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut found = Vec::new();
    for folder in ["ports", "apps", "."] {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("the entry can be read").path();
            let is_code = path.extension().is_some_and(|e| e == "mos");
            if (is_code || path.join("mosaic.toml").exists())
                && path.to_string_lossy().contains(&only)
            {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Pairs of brackets, with what is between them.
pub fn groups(text: &str) -> Vec<Range<usize>> {
    let mut open = Vec::new();
    let mut found = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => open.push(at + 1),
            ')' | ']' | '}' => found.extend(open.pop().map(|start| start..at)),
            _ => {}
        }
    }
    found
}

/// The parts of a list with commas.
pub fn parts(text: &str, group: Range<usize>) -> Vec<Range<usize>> {
    let (mut depth, mut start) = (0, group.start);
    let mut found = Vec::new();
    for (at, c) in text[group.clone()].char_indices() {
        let at = group.start + at;
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                found.push(start..at);
                start = at + 1;
            }
            _ => {}
        }
    }
    if start < group.end {
        found.push(start..group.end);
    }
    found
}

/// Lines that belong together: a line, those that are further in, and the one that closes it.
pub fn pieces(text: &str) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push((at, line, line.len() - line.trim_start().len()));
        at += line.len();
    }
    let mut found = Vec::new();
    for (i, (start, line, depth)) in lines.iter().enumerate() {
        if line.trim().is_empty() || line.trim_start().starts_with(['}', ')', ']', '/']) {
            continue;
        }
        let inside = lines[i + 1..].iter();
        let inside = inside.take_while(|(_, line, d)| d > depth || line.trim().is_empty());
        let mut end = i + inside.count();
        let closes = |line: &str| line.trim_start().starts_with(['}', ')', ']']);
        if lines
            .get(end + 1)
            .is_some_and(|(_, line, d)| d == depth && closes(line))
        {
            end += 1;
        }
        found.push(*start..lines[end].0 + lines[end].1.len());
    }
    found
}

/// Names, words and numbers.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for (at, c) in text.char_indices() {
        if !c.is_alphanumeric() && c != '_' {
            continue;
        }
        match found.last_mut() {
            Some(last) if last.end == at => last.end += c.len_utf8(),
            _ => found.push(at..at + c.len_utf8()),
        }
    }
    found
}

/// Puts two parts of a text in each other's place.
pub fn swap(text: &mut String, a: &Range<usize>, b: &Range<usize>) {
    let (first, second) = if a.start <= b.start { (a, b) } else { (b, a) };
    if first.end > second.start {
        return;
    }
    let (left, right) = (
        text[first.clone()].to_owned(),
        text[second.clone()].to_owned(),
    );
    text.replace_range(second.clone(), &left);
    text.replace_range(first.clone(), &right);
}

/// Leaves a part out, doubles it, or swaps it with another one.
pub fn change(text: &mut String, all: &[Range<usize>], between: &str, dice: &mut Dice) {
    let Some(one) = dice.pick(all).cloned() else {
        return;
    };
    match dice.below(4) {
        0 => {
            // With the comma, so that the rest stays a list.
            let end = one.end
                + if text[one.end..].starts_with(between) {
                    between.len()
                } else {
                    0
                };
            text.replace_range(one.start..end, "");
        }
        1 => {
            let copy = format!("{between}{}", &text[one.clone()]);
            text.insert_str(one.end, &copy);
        }
        _ => {
            if let Some(other) = dice.pick(all).cloned() {
                swap(text, &one, &other);
            }
        }
    }
}

/// A text with one or two changes.
pub fn changed(text: &str, dice: &mut Dice) -> String {
    let mut text = text.to_owned();
    for _ in 0..1 + dice.below(2) {
        match dice.below(8) {
            0 | 1 => {
                let groups = groups(&text);
                if let Some(group) = dice.pick(&groups) {
                    let parts = parts(&text, group.clone());
                    change(&mut text, &parts, ",", dice);
                }
            }
            2 | 3 => {
                let pieces = pieces(&text);
                change(&mut text, &pieces, "", dice);
            }
            4 => {
                // Members of one block, which are more alike than any two.
                let pieces = pieces(&text);
                let near = dice.below(pieces.len());
                let near = near..(near + 6).min(pieces.len());
                change(&mut text, &pieces[near], "", dice);
            }
            5 | 6 => {
                let words = words(&text);
                let (Some(one), Some(other)) = (dice.pick(&words), dice.pick(&words)) else {
                    continue;
                };
                let new = text[other.clone()].to_owned();
                text.replace_range(one.clone(), &new);
            }
            _ => {
                const SIGNS: [&str; 18] = [
                    "(", ")", "{", "}", "?", ".", ",", "=>", "->", "??", ":", "=", "<", ">", "!",
                    "await ", "\n", "",
                ];
                let ends: Vec<Range<usize>> = words(&text).iter().map(|w| w.end..w.end).collect();
                if let (Some(at), Some(sign)) = (dice.pick(&ends), dice.pick(&SIGNS)) {
                    let next = text[at.end..].chars().next().map_or(0, char::len_utf8);
                    let end = at.end + if dice.one_in(2) { next } else { 0 };
                    text.replace_range(at.start..end, sign);
                }
            }
        }
    }
    text
}

/// The lines around the first and the last change.
pub fn difference(old: &str, new: &str) -> String {
    let same = |a: &mut dyn Iterator<Item = &str>, b: &mut dyn Iterator<Item = &str>| {
        a.zip(b).take_while(|(a, b)| a == b).count()
    };
    let start = same(&mut old.lines(), &mut new.lines());
    let end = same(&mut old.lines().rev(), &mut new.lines().rev());
    let count = new.lines().count();
    let lines = new.lines().skip(start.saturating_sub(3));
    let shown = (count.saturating_sub(end) + 3)
        .saturating_sub(start.saturating_sub(3))
        .min(60);
    lines.take(shown).collect::<Vec<_>>().join("\n")
}
