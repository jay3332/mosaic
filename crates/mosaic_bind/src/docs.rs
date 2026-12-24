//! Documentation of a library, made shorter.
//!
//! In the [model](crate::model), a text has one line for each paragraph and each item of a list, however long. The writer
//! breaks long lines. An empty line separates paragraphs.

/// How much documentation goes into the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Docs {
    /// None.
    None,
    /// The first paragraph, up to about 300 characters. The library has the rest.
    #[default]
    Short,
    /// All of it.
    Full,
}

/// The longest text for [`Docs::Short`], in characters, if a sentence ends before.
const SHORT: usize = 300;

/// Gives a comment, without the signs that make it one, the form of the model.
pub fn tidy(text: &str, how: Docs) -> String {
    let all = match how {
        Docs::None => return String::new(),
        Docs::Short => shorten(&paragraphs(text)),
        Docs::Full => paragraphs(text).join("\n"),
    };
    all.trim_matches('\n').to_owned()
}

/// The text of `/* … */`, without a `*` or `**` at the start of each line.
pub(crate) fn inside(comment: &str) -> String {
    let text = comment.strip_prefix("/*").unwrap_or(comment);
    let text = text
        .strip_suffix("*/")
        .unwrap_or(text)
        .trim_start_matches(['*', '!', '<']);
    let lines = text.lines().map(|line| {
        let line = line.trim_end();
        let short = line.trim_start();
        let stars = short.trim_start_matches('*');
        // `*text*` at the start of a line has no space behind the star.
        if stars.len() < short.len() && (stars.is_empty() || stars.starts_with(' ')) {
            stars.strip_prefix(' ').unwrap_or(stars).to_owned()
        } else {
            line.to_owned()
        }
    });
    let text = lines.collect::<Vec<_>>().join("\n");
    // `/*** Title ***/`
    let bare = text.trim_end().trim_end_matches('*');
    let is_border = bare.ends_with(char::is_whitespace);
    if is_border { bare } else { &text }.trim().to_owned()
}

/// Joins the lines of each paragraph, with one space between words. Lists and code between fences stay as they are.
fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut goes_on = false;
    let mut is_code = false;
    for line in text.lines() {
        let line = line.trim_end();
        let words = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let words = words.as_str();
        if words.starts_with("```") {
            is_code = !is_code;
            goes_on = false;
            out.push(words.to_owned());
        } else if is_code {
            out.push(line.to_owned());
        } else if words.is_empty() {
            if out.last().is_some_and(|last| !last.is_empty()) {
                out.push(String::new());
            }
            goes_on = false;
        } else if goes_on && !starts_item(words) {
            if let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(words);
            }
        } else {
            out.push(words.to_owned());
            goes_on = true;
        }
    }
    out
}

/// Whether a line begins an item of a list, a heading or a row of a table.
fn starts_item(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    // `1. One`, but not `7.17.0, …`
    let is_number = |rest: &str| {
        let after = rest.strip_prefix(['.', ')']);
        after.is_some_and(|after| after.is_empty() || after.starts_with(' '))
    };
    line.starts_with(['-', '*', '|', '#', '+']) || rest.len() < line.len() && is_number(rest)
}

/// The first paragraph, and of a long one the sentences that fit.
fn shorten(all: &[String]) -> String {
    let Some(first) = all.iter().find(|line| !line.is_empty()) else {
        return String::new();
    };
    if first.chars().count() <= SHORT && !first.ends_with(':') {
        return first.clone();
    }
    let whole = first.char_indices().nth(SHORT);
    let limit = whole.map_or(first.len(), |(i, _)| i);
    let mut end = None;
    for (i, c) in first[..limit].char_indices() {
        let after = first[i + c.len_utf8()..].strip_prefix(' ');
        // `e.g. this`, but `connection D. If` too.
        let next = after.and_then(|after| after.chars().next());
        let before = first[..i].rsplit(' ').next().unwrap_or("");
        if matches!(c, '.' | '!' | '?' | ':')
            && next.is_some_and(|next| !next.is_lowercase())
            && !before.contains('.')
        {
            end = Some(i + c.len_utf8());
        }
    }
    match end {
        Some(end) => first[..end].trim_end_matches(':').to_owned(),
        // "One of these:" has nothing behind it here.
        None if whole.is_none() => first.trim_end_matches(':').to_owned(),
        None => {
            let end = first[..limit].rfind(' ').unwrap_or(limit);
            format!("{}…", first[..end].trim_end_matches(','))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_for_each_paragraph() {
        let text = "\n  Opens a  file,\n  and more.\n\n\n  Modes:\n  - `r` to\n    read\n  - `w`\n\n1. One\n2) Two\n```\na\n  b\n```\n";
        let full = tidy(text, Docs::Full);
        let wanted = "Opens a file, and more.\n\nModes:\n- `r` to read\n- `w`\n\n1. One\n2) Two\n```\na\n  b\n```";
        assert_eq!(full, wanted);
        assert_eq!(tidy(text, Docs::Short), "Opens a file, and more.");
        assert_eq!(tidy(text, Docs::None), "");
        assert_eq!(tidy("\n \n", Docs::Short), "");
        assert_eq!(
            tidy("Added in\n7.17.0, and later", Docs::Full),
            "Added in 7.17.0, and later"
        );
    }

    #[test]
    fn long_ones_end_with_a_sentence() {
        let sentence = "This is a sentence, e.g. a short one.";
        let long = vec![sentence; 20].join(" ");
        let short = tidy(&long, Docs::Short);
        assert!(
            short.chars().count() <= SHORT && short.ends_with("short one."),
            "{short}"
        );
        let endless = vec!["word,"; 200].join(" ");
        let short = tidy(&endless, Docs::Short);
        assert!(short.ends_with("word…"), "{short}");
        let wide = "é".repeat(1000);
        assert_eq!(tidy(&wide, Docs::Short).chars().count(), SHORT + 1);
    }
}
