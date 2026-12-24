//! Making any text small, by its tokens and brackets. For programs that this crate didn't write, or
//! that aren't right.

use std::ops::Range;

use super::{Limits, TOGETHER};

/// A token with the white space and the comments before it.
#[derive(Debug)]
struct Token {
    text: String,
    /// The bracket that belongs to this one.
    other: Option<usize>,
}

struct Shrinker<'a> {
    tokens: Vec<Token>,
    gone: Vec<bool>,
    left: usize,
    fails: &'a mut dyn FnMut(&[String]) -> Vec<bool>,
}

/// Makes a text shorter for which `fails` holds, as long as it holds. `fails` gets up to
/// [`TOGETHER`] texts and says it for each.
pub fn shrink(text: &str, limits: Limits, fails: &mut dyn FnMut(&[String]) -> Vec<bool>) -> String {
    let tokens = tokens(text);
    let gone = vec![false; tokens.len()];
    let mut shrinker = Shrinker {
        tokens,
        gone,
        left: limits.tries,
        fails,
    };
    while shrinker.round() && shrinker.left > 0 {}
    shrinker.without(&[]).trim().to_string() + "\n"
}

impl Shrinker<'_> {
    /// The text without some more tokens.
    fn without(&self, more: &[Range<usize>]) -> String {
        let mut out = String::new();
        for (i, token) in self.tokens.iter().enumerate() {
            if !self.gone[i] && !more.iter().any(|range| range.contains(&i)) {
                out.push_str(&token.text);
            }
        }
        out
    }

    /// Goes over everything once. Says whether something is gone.
    fn round(&mut self) -> bool {
        let mut any = false;
        let mut groups: Vec<Range<usize>> = std::iter::once(0..self.tokens.len()).collect();
        let mut at = 0;
        while at < groups.len() && self.left > 0 {
            let group = groups[at].clone();
            at += 1;
            any |= self.pieces(&group);
            for unit in self.units(&group).into_iter().filter(|u| u.len() > 1) {
                let (open, close) = (unit.start, unit.end - 1);
                // The brackets alone, so that what is in them takes the place of all.
                any |= self.attempt(vec![vec![open..open + 1, close..close + 1]]);
                groups.push(open + 1..close);
            }
        }
        any
    }

    /// The tokens and groups that stand next to each other in a group and are still there.
    fn units(&self, group: &Range<usize>) -> Vec<Range<usize>> {
        let mut units = Vec::new();
        let mut i = group.start;
        while i < group.end {
            let end = self.tokens[i]
                .other
                .filter(|close| *close > i && !self.gone[i])
                .map_or(i, |close| close)
                + 1;
            if !self.gone[i] {
                units.push(i..end);
            }
            i = end;
        }
        units
    }

    fn pieces(&mut self, group: &Range<usize>) -> bool {
        let mut any = false;
        let mut size = self.units(group).len();
        while size > 0 && self.left > 0 {
            let step = if size <= 4 { 1 } else { size };
            let mut at = 0;
            loop {
                let units = self.units(group);
                let mut tries = Vec::new();
                while at + size <= units.len().max(at + 1)
                    && at < units.len()
                    && tries.len() < TOGETHER
                {
                    let end = (at + size).min(units.len());
                    tries.push(
                        std::iter::once(units[at].start..units[end - 1].end).collect::<Vec<_>>(),
                    );
                    at += step;
                }
                if tries.is_empty() || self.left == 0 {
                    break;
                }
                let tried = tries.len() * step;
                if self.attempt(tries) {
                    any = true;
                    at = at.saturating_sub(tried);
                }
            }
            size = if size > 8 { size / 2 } else { size - 1 };
        }
        any
    }

    /// Tries to take out each of these, and then all that can go together.
    fn attempt(&mut self, tries: Vec<Vec<Range<usize>>>) -> bool {
        let texts: Vec<String> = tries.iter().map(|ranges| self.without(ranges)).collect();
        self.left = self.left.saturating_sub(texts.len());
        let holds = (self.fails)(&texts);
        let good: Vec<Vec<Range<usize>>> = tries
            .into_iter()
            .zip(holds)
            .filter(|(_, h)| *h)
            .map(|(t, _)| t)
            .collect();
        let Some(first) = good.first().cloned() else {
            return false;
        };
        let all: Vec<Range<usize>> = good.iter().flatten().cloned().collect();
        let mut take = first;
        if good.len() > 1 {
            let text = self.without(&all);
            if (self.fails)(&[text])[0] {
                take = all;
            }
        }
        for i in take.into_iter().flatten() {
            self.gone[i] = true;
        }
        true
    }
}

/// The tokens of a text, roughly: strings and comments are whole, words and numbers too, and
/// everything else is alone.
fn tokens(text: &str) -> Vec<Token> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0;
    let mut start = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        let mut other = None;
        match c {
            '"' => i = string_end(&chars, i),
            '\'' => {
                i += 1;
                while i < chars.len() && chars[i] != '\'' && chars[i] != '\n' {
                    i += if chars[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            _ if c.is_alphanumeric() || c == '_' => {
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
            }
            '(' | '[' | '{' => {
                open.push(tokens.len());
                i += 1;
            }
            ')' | ']' | '}' => {
                let sign = |c| match c {
                    ')' => '(',
                    ']' => '[',
                    _ => '{',
                };
                if open
                    .last()
                    .is_some_and(|at| tokens[*at].text.ends_with(sign(c)))
                {
                    other = open.pop();
                }
                i += 1;
            }
            _ => i += 1,
        }
        i = i.min(chars.len());
        if let Some(open) = other {
            tokens[open].other = Some(tokens.len());
        }
        tokens.push(Token {
            text: chars[start..i].iter().collect(),
            other,
        });
        start = i;
    }
    tokens
}

/// The place after a string, with what is in its `${ }`.
fn string_end(chars: &[char], start: usize) -> usize {
    let is_long = chars[start..].starts_with(&['"', '"', '"']);
    let mut i = start + if is_long { 3 } else { 1 };
    while i < chars.len() {
        match chars[i] {
            '\\' => i += 2,
            '"' if !is_long => return i + 1,
            '"' if chars[i..].starts_with(&['"', '"', '"']) => return i + 3,
            '$' if chars.get(i + 1) == Some(&'{') => {
                let mut depth = 0;
                i += 1;
                while i < chars.len() {
                    match chars[i] {
                        '"' => {
                            i = string_end(chars, i);
                            continue;
                        }
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            _ => i += 1,
        }
    }
    chars.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_matters() {
        let text = "func a() { let x = f(1, [2, \"a ${g(\"}\")} b\"], 3) }\nfunc b() { print(needle(1 + 2, (4))) // c\n }\n";
        let mut fails = |texts: &[String]| -> Vec<bool> {
            texts
                .iter()
                .map(|t| t.contains("needle") && t.contains("2"))
                .collect()
        };
        let short = shrink(text, Limits::default(), &mut fails);
        assert!(short.len() <= "needle 2\n".len(), "{short}");
    }

    #[test]
    fn keeps_brackets_together() {
        let text = "a { b ( c [ d ] ) e } f";
        let balanced = |t: &str| t.matches('{').count() == t.matches('}').count();
        let mut fails = |texts: &[String]| -> Vec<bool> {
            texts
                .iter()
                .map(|t| {
                    assert!(balanced(t), "{t}");
                    t.contains('d')
                })
                .collect()
        };
        assert_eq!(shrink(text, Limits::default(), &mut fails), "d\n");
    }
}
