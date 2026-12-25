//! A `}` is typed in good, odd and random programs. What is said about them has to stay the same every time.

use mosaic_base::{FileId, Span};
use mosaic_syntax::ast::{ItemKind, Module};
use mosaic_syntax::format::{format, format_range};
use mosaic_syntax::token::TokenKind;
use mosaic_syntax::tree::Tree;
use mosaic_tools::files::with_breaks;

use super::{Pieces, beginning, closed};
use crate::common::{Random, mos_files, parse_text};

#[path = "../../../mosaic_syntax/tests/format/generate/mod.rs"]
mod generate;

/// The places of all `}` that aren't in a string.
fn braces(text: &str) -> Vec<Span> {
    let mut strings = 0;
    let parsed = parse_text(text);
    let tokens = parsed.tokens.iter().filter(|token| {
        match token.kind {
            TokenKind::StrStart => strings += 1,
            TokenKind::StrEnd => strings -= 1,
            _ => {}
        }
        token.kind == TokenKind::RBrace && strings == 0
    });
    tokens.map(|token| token.span).collect()
}

/// What becomes of a text when the `}` before `‸` was typed.
#[track_caller]
fn gives(typed: &str, expected: &str) {
    let at = typed.find('‸').unwrap() as u32;
    let text = typed.replace('‸', "");
    let closing = Span::new(FileId::default(), at - 1, at);
    let new = typed_in(&text, closing).unwrap();
    assert_eq!(new.as_deref().unwrap_or(&text), expected);
}

/// Types a `}`, and says what is wrong with the result.
fn typed_in(text: &str, closing: Span) -> Result<Option<String>, String> {
    let before = parse_text(text);
    let Some(new) = closed(text, &before, closing) else {
        return Ok(None);
    };
    let wrong = |what: &str| Err(format!("{what}\n{text}\n--- at {closing:?}\n{new}"));
    if !new.ends_with(&text[closing.end as usize..]) {
        return wrong("something behind it has changed");
    }
    // Neither the lexer nor the pieces are asked here.
    if bare(text) != bare(&new) {
        return wrong("other code");
    }
    let after = parse_text(&new);
    if before.is_ok() != after.is_ok() || meaning(&before.module) != meaning(&after.module) {
        return wrong("another program");
    }
    if before.comments.len() != after.comments.len() {
        return wrong("other comments");
    }
    let closing = new.len() - (text.len() - closing.end as usize);
    let closing = Span::new(FileId::default(), closing as u32 - 1, closing as u32);
    let again = closed(&new, &after, closing);
    if again.is_some_and(|again| again != new) {
        return wrong("typing it again changes more");
    }
    Ok(Some(new))
}

/// A text without all that the formatter may change: `0xFF` becomes `0xff`, `(x) => x` loses its parentheses, and
/// `on drag(x) => { … }` the `=>`.
fn bare(text: &str) -> String {
    let stays = |c: &char| !c.is_whitespace() && !matches!(c, ',' | ';' | '(' | ')');
    let stay = text.chars().filter(stays);
    let all: String = stay.map(|c| c.to_ascii_lowercase()).collect();
    all.replace("=>{", "{")
}

fn meaning(module: &Module) -> String {
    Tree::from(module).to_string()
}

#[test]
fn what_is_around_is_written_in_another_way() {
    // The change of the first line belongs to those before it.
    gives(
        "func total(\n  items: List<Item>) -> float {\n  items.map(item => item.price * item.count).sum() * tax_of(country) }‸\n",
        "func total(items: List<Item>) -> float {\n  items.map(item => item.price * item.count).sum() * tax_of(country)\n}\n",
    );
    gives(
        "func f(\n  a: int) {\n  g(a,\n    b); if a {\n  b\n  c\n      }‸\n  d }\n",
        "func f(\n  a: int) {\n  g(a,\n    b); if a {\n      b\n      c\n    }\n  d }\n",
    );
}

/// The stars of a comment move with its first line, and other lines in a comment stay.
#[test]
fn comments_of_several_lines() {
    gives(
        "func f() {\n  if a {\n /*\n  * Why.\n  */\n b\n }‸\n}\n",
        "func f() {\n  if a {\n    /*\n     * Why.\n     */\n    b\n  }\n}\n",
    );
    gives(
        "func f() {\n  if a {\n /* Why\n  not. */\n b\n }‸\n}\n",
        "func f() {\n  if a {\n    /* Why\n  not. */\n    b\n  }\n}\n",
    );
}

/// The formatter would put each argument on a line of its own.
#[test]
fn it_moves_with_its_first_line() {
    let long = "a_long_name_for_a_value_in_a_list, another_long_name_for_a_value_in_a_list, yet_another_one";
    gives(
        &format!(
            "func f() {{\n  g(() => {{ 1 }}, {long}, () => {{\n  let a = 1\n        // Why.\n      a\n    }}‸, 2)\n}}\n"
        ),
        &format!(
            "func f() {{\n  g(() => {{ 1 }}, {long}, () => {{\n    let a = 1\n    // Why.\n    a\n  }}, 2)\n}}\n"
        ),
    );
}

#[test]
fn nothing_happens() {
    for typed in [
        // The names of an import change places.
        "import a.{C, B}‸\n",
        // Something is missing.
        "func f() {\n  let = 1\n  if a {\n  b\n }‸\n}\n",
        // In a string.
        "func f() -> string = \"${if a {  \"b\" }‸}\"\n",
    ] {
        gives(typed, &typed.replace('‸', ""));
    }
}

/// Texts between two tokens.
const GAPS: &[&str] = &[
    "",
    " ",
    "    ",
    "\n",
    "\n",
    "\n      ",
    "\n\n\n  ",
    "\r\n",
    "\t",
    ", ",
    "\n, ",
    "; ",
    " // why\n",
    "\n// why  \n    ",
    " /* why */ ",
    "/* why\n   not */",
    "\n  /// what\n",
];

/// Changes what stands between random tokens, as long as the program stays correct.
fn disturb(text: &str, random: &mut Random, changes: usize) -> String {
    let mut text = text.to_owned();
    for _ in 0..changes {
        let tokens = parse_text(&text).tokens;
        let at = random.below(tokens.len());
        let start = tokens[at].span.end as usize;
        let end = tokens
            .get(at + 1)
            .map_or(start, |next| next.span.start as usize);
        let has_comment = text[start..end].contains('/');
        let end = if has_comment { start } else { end };
        let changed = format!("{}{}{}", &text[..start], random.pick(GAPS), &text[end..]);
        if parse_text(&changed).is_ok() {
            text = changed;
        }
    }
    text
}

/// What happened in how many places.
#[derive(Default, Debug)]
struct Count {
    changed: usize,
    tidy: usize,
    left: usize,
}

impl Count {
    /// Types some of the `}` in a text. In an import the formatter also moves names and comments, so it often stays.
    fn type_in(&mut self, name: &str, text: &str, random: &mut Random, most: usize) {
        let mut places = braces(text);
        while places.len() > most {
            places.swap_remove(random.below(places.len()));
        }
        let items = parse_text(text).module.items;
        for place in places {
            let mut around = items.iter().filter(|item| item.span.end >= place.end);
            let is_import = around
                .next()
                .is_some_and(|item| matches!(item.kind, ItemKind::Import(_)));
            match typed_in(text, place) {
                Err(error) => panic!("{name}: {error}"),
                Ok(Some(new)) if new == text => self.tidy += 1,
                Ok(Some(_)) => self.changed += 1,
                Ok(None) => match format_range(text, place.start..place.end) {
                    Ok(Some(_)) if !is_import => self.left += 1,
                    _ => self.tidy += 1,
                },
            }
        }
    }

    /// Nearly always something can be done. Where an item has `static async`, which the formatter turns around, it can't.
    fn is_useful(&self) {
        println!("{self:?}");
        assert!(self.changed > 50 * self.left, "{self:?}");
    }
}

#[test]
fn random_programs() {
    let mut count = Count::default();
    for seed in 0..1500 {
        let random = &mut Random::new(seed + 1);
        let text = generate::program(random);
        if parse_text(&text).is_ok() {
            let changes = random.below(20);
            let text = disturb(&text, random, changes);
            count.type_in(&format!("seed {seed}"), &text, random, 6);
        }
    }
    count.is_useful();
}

/// In the library and the examples, a few items at a time.
#[test]
fn all_over_the_library() {
    let mut count = Count::default();
    let mut random = Random::new(7);
    for (name, text) in mos_files("std").into_iter().chain(mos_files("examples")) {
        let items = parse_text(&text).module.items;
        for _ in 0..3 {
            let first = random.below(items.len().max(1));
            let last = (first + random.below(3)).min(items.len().saturating_sub(1));
            let Some(part) = items.get(first).zip(items.get(last)) else {
                continue;
            };
            let part = &text[part.0.span.start as usize..part.1.span.end as usize];
            if part.len() < 20_000 && parse_text(part).is_ok() {
                let changes = random.below(12);
                let part = disturb(part, &mut random, changes);
                count.type_in(&name, &part, &mut random, 5);
            }
        }
    }
    count.is_useful();
}

/// Where everything is tidy, nothing changes.
#[test]
fn what_is_tidy_stays() {
    for seed in 0..500 {
        let random = &mut Random::new(seed + 1);
        let Ok(text) = format(&generate::program(random)) else {
            continue;
        };
        for place in braces(&text) {
            let new = typed_in(&text, place).unwrap();
            assert_eq!(new.as_ref().unwrap_or(&text), &text, "seed {seed}");
        }
    }
}

/// The usual case: only the lines of the closed thing are in the wrong column, and all of them come right.
#[test]
fn only_the_indentation_is_wrong() {
    let mut count = 0;
    let texts = (0..1000).map(|seed| generate::program(&mut Random::new(seed + 1)));
    let library = mos_files("std").into_iter().map(|(_, text)| text);
    let mut random = Random::new(3);
    for text in texts.chain(library.filter(|text| text.len() < 6000)) {
        let Ok(mut tidy) = format(&text) else {
            continue;
        };
        if random.below(3) == 0 {
            tidy = with_breaks(&tidy, "\r\n");
        }
        let parsed = parse_text(&tidy);
        let pieces = Pieces::of(&tidy, &parsed);
        for place in braces(&tidy).into_iter().take(20) {
            let inside = beginning(&parsed, place) as usize..place.end as usize;
            let inside = pieces.list.iter().filter(|p| inside.contains(&p.start));
            let mut typed = String::new();
            let mut at = 0;
            let mut is_simple = true;
            for piece in inside {
                let before = tidy[at..piece.start].trim_end_matches(' ');
                typed.push_str(before);
                let columns = match before.ends_with('\n') {
                    true => random.below(12),
                    false => piece.start - at - before.len(),
                };
                typed.push_str(&" ".repeat(columns));
                typed.push_str(&tidy[piece.start..piece.end]);
                at = piece.end;
                // The other lines of a string or comment don't move with its first one.
                is_simple &= !tidy[piece.start..piece.end].contains('\n');
            }
            if !is_simple {
                continue;
            }
            let end = typed.len() as u32;
            typed.push_str(&tidy[at..]);
            let new = typed_in(&typed, Span::new(FileId::default(), end - 1, end)).unwrap();
            let wanted = Some(&tidy).filter(|tidy| **tidy != typed);
            assert_eq!(new.as_ref(), wanted, "{typed}");
            count += 1;
        }
    }
    assert!(count > 1000, "{count}");
}
