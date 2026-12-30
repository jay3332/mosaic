//! Programs are typed letter by letter, and the editor makes the changes that the server sends after each `}`. What was
//! typed has to be there afterwards, and nothing else.

use mosaic_base::Severity;
use mosaic_base::json::Json;
use mosaic_base::{FileId, obj};
use mosaic_syntax::format::format;
use mosaic_syntax::parse;
use mosaic_syntax::token::TokenKind;
use mosaic_syntax::tree::Tree;

use crate::client::{Session, apply, list, offset, position};
use crate::common::{Random, mos_files};

#[path = "../../../mosaic_syntax/tests/format/generate/mod.rs"]
mod generate;

/// Braces of all kinds, in strings, comments, templates and matches, beside letters of many scripts.
const PROGRAMS: &[&str] = &[
    r##"/* Grüße: } שלום { не закрыто
 * 日本語 } 😀
 */
enum Weather { case sun, case rain(mm: float) }

template Calm(wide: px = 2px) for Button {
  set pad_x = wide // 間 }
  when hovered { set opacity = 50%; when active { set radius = 1px /* { */ } }
}

func words(weather: Weather, имя: string) -> string = match weather {
  case sun => "☀️ {dry} ${имя} } 😀"
  case rain(mm) if mm > 1.0 => { let 数 = "}"; "$mm mm, ${if mm > 10.0 { "a ${"lot } {"}" } else { "مرحبا" }}" }
  case rain(_) => match имя { case "{" => "😀😀", case _ => { "}" } }
}
import std.ui.{Button}
"##,
    r##"/// 名前 { }
func text(n: int) -> string {
  let s = """
    {
      日本語 ${if n > 1 { "}" } else { "{" }}
    }
    """
  let r = #"} \{ 😀"#
  if n > 2 { // 好 {
    return s
  } else if n > 1 { return """
      Привет, ${n} 👩‍👩‍👧
        }
      """ } else {
    for i in [1, 2, 3] { /* { */ g(i, x => { "é}${x}" }, () => { r }) }
  }
  ["😀 {": [1, n], "}": []].map(e => { let a = e; a })
}
"##,
    r##"component Bed {
  property seeds: List<Seed> = sow(Seed(name: "🌱"))
  state weather: Weather = .sun
  event change?(weather: Weather)
  computed total = run(() => { let n = seeds.count; return n + 1 })
  Column(gap: space.md) {
    Text("$total Samen: ${words(weather)}")
    // Ein Beet {
    for seed in seeds key seed.name { Row { Text(seed.name); Text("${seed.days}") } }
    if total > 2 { "много" } else { match weather { case .sun => Text("晴れ"), case _ => { Spacer() } } }
    Button(on click => { weather = .rain(mm: 2.5); change(weather) }) { "Rain 🌧" }
    Drag(on move(at) => { x = at.x }, on end { x = 0 })
  }
}

test "it rains }" {
  let view = render Bed()
  view.find(.button, "Rain {").click()
  expect view.text.contains("2.5")
}
import std.ui.{Button}
"##,
];

/// How somebody writes the white space at the start of a line.
#[derive(Clone, Copy, Debug)]
enum Indent {
    AsItIs,
    Nothing,
    Tabs,
    /// The editor adds what the line above has, and somebody types it once more.
    Twice,
    Random,
}

const INDENTS: &[Indent] = &[
    Indent::AsItIs,
    Indent::Nothing,
    Indent::Tabs,
    Indent::Twice,
    Indent::Random,
];

/// A text with other white space at the start of its lines, but not in strings and comments.
fn indented(text: &str, indent: Indent, random: &mut Random) -> String {
    let parsed = parse(FileId::default(), text);
    let mut inside: Vec<(u32, u32)> = parsed
        .comments
        .iter()
        .map(|c| (c.span.start, c.span.end))
        .collect();
    let mut strings = Vec::new();
    for token in &parsed.tokens {
        match token.kind {
            TokenKind::StrStart => strings.push(token.span.start),
            TokenKind::StrEnd => inside.extend(strings.pop().map(|start| (start, token.span.end))),
            _ => inside.push((token.span.start, token.span.end)),
        }
    }
    let mut out = String::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at as u32;
        at += line.len();
        let code = line.trim_start_matches([' ', '\t']);
        if inside.iter().any(|(from, to)| *from < start && start < *to) || code.trim().is_empty() {
            out.push_str(line);
            continue;
        }
        let before = line.len() - code.len();
        out.push_str(&match indent {
            Indent::AsItIs => " ".repeat(before),
            Indent::Nothing => String::new(),
            Indent::Tabs => "\t".repeat(before / 2),
            Indent::Twice => " ".repeat(before * 2),
            Indent::Random => " ".repeat(random.below(9)),
        });
        out.push_str(code);
    }
    out
}

/// A text without what the formatter may change.
fn bare(text: &str) -> String {
    let stays = |c: &char| !c.is_whitespace() && !matches!(c, ',' | ';' | '(' | ')');
    let all: String = text.chars().filter(stays).collect();
    all.to_lowercase().replace("=>{", "{")
}

/// What a program says, and how many mistakes it has.
fn meaning(text: &str) -> (String, usize) {
    let parsed = parse(FileId::default(), text);
    let errors = parsed.diagnostics.iter();
    let errors = errors.filter(|d| d.severity == Severity::Error).count();
    (Tree::from(&parsed.module).to_string(), errors)
}

struct Editor {
    session: Session,
    caret: usize,
    breaks: &'static str,
    /// How often the server had changes.
    changed: usize,
}

impl Editor {
    fn new() -> Self {
        Self {
            session: Session::new(""),
            caret: 0,
            breaks: "\n",
            changed: 0,
        }
    }

    /// Puts a text where the caret is, or in the place of what is selected behind it.
    fn insert(&mut self, new: &str, selected: usize) {
        let session = &mut self.session;
        let end = self.caret + selected;
        let place = obj! {
            "start" => position(&session.text, self.caret),
            "end" => position(&session.text, end),
        };
        let uri = session.uri.clone();
        session
            .client
            .change(&uri, vec![obj! { "range" => place, "text" => new }]);
        session.text.replace_range(self.caret..end, new);
    }

    /// What an editor does after a `}`.
    fn tidy(&mut self, what: &str) {
        let before = self.session.text.clone();
        let at = position(&before, self.caret);
        let more = vec![("position", at), ("ch", "}".into()), ("options", obj! {})];
        let answer = self
            .session
            .ask("onTypeFormatting", more)
            .expect("an answer");
        if answer == Json::Null || list(&answer, "").is_empty() {
            return;
        }
        self.changed += 1;
        let edits = list(&answer, "");
        let after = apply(&before, edits);
        let caret = after.len() - (before.len() - self.caret);
        let shown = || {
            format!(
                "{what}\n--- before\n{}‸{}\n--- after\n{after}\n",
                &before[..self.caret],
                &before[self.caret..]
            )
        };
        for edit in edits {
            let end = |key: &str| offset(&before, edit.at("range").unwrap().get(key).unwrap());
            assert!(
                end("end") <= self.caret,
                "the caret moves: {edit}\n{}",
                shown()
            );
        }
        assert_eq!(
            after[caret..],
            before[self.caret..],
            "behind it: {}",
            shown()
        );
        assert!(after[..caret].ends_with('}'), "{}", shown());
        assert_eq!(bare(&after), bare(&before), "other code: {}", shown());
        assert_eq!(
            meaning(&after),
            meaning(&before),
            "another program: {}",
            shown()
        );
        let changes = edits.iter().map(|edit| {
            obj! {
                "range" => edit.at("range").unwrap().clone(),
                "text" => edit.get("newText").unwrap().clone(),
            }
        });
        // Each change of a message counts in the text after those before it.
        let changes = changes.rev().collect();
        let uri = self.session.uri.clone();
        self.session.client.change(&uri, changes);
        self.session.text = after;
        self.caret = caret;
        // Nobody can tell what breaks lines in a file with a single one.
        if self.breaks != "\n" && !before.contains('\n') {
            let all = self.session.text.replace('\n', self.breaks);
            self.caret = all.len() - (self.session.text.len() - caret);
            self.session.replace(&all);
        }
    }

    /// Types a part of a text that is otherwise there already.
    fn write(&mut self, text: &str, from: usize, to: usize, closes: bool, what: &str) {
        self.session
            .replace(&format!("{}{}", &text[..from], &text[to..]));
        self.caret = from;
        self.breaks = if text.contains("\r\n") { "\r\n" } else { "\n" };
        // The brackets that the editor closes, and what closes them.
        let mut opened = Vec::new();
        let mut closed = Vec::new();
        for token in &parse(FileId::default(), text).tokens {
            let (start, end) = (token.span.start as usize, token.span.end as usize);
            match token.kind {
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => opened.push(end),
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                    let Some(open) = opened.pop() else { continue };
                    if closes && open > from && end <= to {
                        closed.push((open, &text[start..end]));
                        closed.push((end, ""));
                    }
                }
                _ => {}
            }
        }
        closed.sort_unstable();
        let mut at = from;
        while at < to {
            let c = text[at..].chars().next().unwrap();
            let len = if text[at..].starts_with("\r\n") {
                2
            } else {
                c.len_utf8()
            };
            let letter = &text[at..at + len];
            at += len;
            match closed
                .binary_search_by_key(&at, |b| b.0)
                .map(|i| closed[i].1)
            {
                Err(_) => self.insert(letter, 0),
                // The editor has put it there already.
                Ok("") => {}
                Ok(other) => self.insert(&format!("{letter}{other}"), 0),
            }
            self.caret += len;
            if letter == "}" {
                self.tidy(what);
            }
        }
        // All of it is there.
        let now = self.session.text.clone();
        assert_eq!(
            bare(&now),
            bare(text),
            "{what}\n--- wanted\n{text}\n--- now\n{now}"
        );
        assert_eq!(
            meaning(&now),
            meaning(text),
            "{what}\n--- wanted\n{text}\n--- now\n{now}"
        );
        // The lines of a string stay as far from the code as they were when the code moved.
        let tidy = |text: &str| {
            let tidy = format(text).ok()?;
            let lines = tidy.lines().map(|line| {
                if text.contains("\"\"\"") {
                    line.trim_start()
                } else {
                    line
                }
            });
            Some(lines.collect::<Vec<_>>().join("\n"))
        };
        assert_eq!(tidy(&now), tidy(text), "{what}\n{now}");
        // The server has the same text as the editor.
        let range = self.session.about("formatting");
        if let Ok(tidy) = format(&now) {
            let tidy = if now.contains("\r\n") {
                tidy.replace('\n', "\r\n")
            } else {
                tidy
            };
            assert_eq!(apply(&now, list(&range, "")), tidy, "{what}\n{now}");
        }
    }
}

#[test]
fn letter_by_letter() {
    let random = &mut Random::new(5);
    let mut editor = Editor::new();
    for (number, program) in PROGRAMS.iter().enumerate() {
        assert_eq!(
            meaning(program).1,
            0,
            "program {number}: {:?}",
            parse(FileId::default(), program).diagnostics
        );
        for (i, indent) in INDENTS.iter().enumerate() {
            let mut text = indented(program, *indent, random);
            if i % 2 == 1 {
                text = text.replace('\n', "\r\n");
            }
            for closes in [false, true] {
                let what = format!("program {number}, {indent:?}, closes: {closes}");
                editor.write(&text, 0, text.len(), closes, &what);
            }
        }
    }
    assert!(editor.changed > 100, "{}", editor.changed);
}

/// The formatter puts `}` where another one was, which must not look like a line that goes away with the caret in it.
#[test]
fn the_caret_stays() {
    let mut editor = Editor::new();
    let text = "template Big for Row {\n when b {\n}\nuse Large\n   }\n";
    editor.write(text, 0, text.len() - 1, false, "a template");
    let tidy = "template Big for Row {\n  when b {}\n  use Large\n}\n";
    assert_eq!(editor.session.text, tidy);
}

/// Where something is in brackets, and all of it with what is before the bracket in its line.
fn part(text: &str, random: &mut Random) -> (usize, usize) {
    let mut open = Vec::new();
    let mut parts = vec![(0, text.len())];
    for token in &parse(FileId::default(), text).tokens {
        match token.kind {
            TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => {
                open.push(token.span.start as usize)
            }
            TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                let Some(start) = open.pop() else { continue };
                let end = token.span.end as usize;
                if token.kind == TokenKind::RBrace && end - start < 400 {
                    parts.push((start, end));
                    parts.push((text[..start].rfind('\n').map_or(0, |at| at + 1), end));
                }
            }
            _ => {}
        }
    }
    *random.pick(&parts)
}

/// A program of any kind, written in any way.
fn program(random: &mut Random, files: &[(String, String)]) -> Option<(String, String)> {
    let (name, text) = match random.below(3) {
        0 => ("random".to_owned(), generate::program(random)),
        1 => ("own".to_owned(), (*random.pick(PROGRAMS)).to_owned()),
        _ => {
            let (name, text) = random.pick(files);
            let items = parse(FileId::default(), text).module.items;
            let first = random.below(items.len().max(1));
            let last = first + random.below(3);
            let start = items.get(first)?.span.start as usize;
            let end = items.get(last).or(items.last())?.span.end as usize;
            (name.clone(), text[start..end].to_owned())
        }
    };
    let mut text = indented(&text, *random.pick(INDENTS), random);
    if random.below(3) == 0 {
        text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    (text.len() < 4000).then_some((name, text))
}

fn rounds(usual: u64) -> u64 {
    let rounds = std::env::var("MOSAIC_ROUNDS").ok();
    rounds
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(usual)
}

fn files() -> Vec<(String, String)> {
    let mut files = mos_files("std");
    files.extend(mos_files("examples"));
    files
}

#[test]
fn programs_of_all_kinds() {
    let files = files();
    let mut editor = Editor::new();
    for seed in 0..rounds(60) {
        let random = &mut Random::new(seed + 11);
        let Some((name, mut text)) = program(random, &files) else {
            continue;
        };
        if random.below(4) == 0 {
            // Something else is wrong in the file.
            let tokens = parse(FileId::default(), &text).tokens;
            let token = random.pick(&tokens).span;
            text.replace_range(token.start as usize..token.end as usize, "");
        }
        let (from, to) = part(&text, random);
        let closes = random.below(2) == 0;
        let what = format!("seed {seed}: {name}, closes: {closes}");
        editor.write(&text, from, to, closes, &what);
    }
    assert!(editor.changed > 0);
}

/// Some lines are selected and made tidy, or replaced by a `}`.
#[test]
fn a_selection() {
    let files = files();
    let mut editor = Editor::new();
    let mut changed = 0;
    for seed in 0..rounds(60) {
        let random = &mut Random::new(seed + 5);
        let Some((name, text)) = program(random, &files) else {
            continue;
        };
        let mut place = || {
            let mut at = random.below(text.len() + 1);
            while !text.is_char_boundary(at) || text[..at].ends_with('\r') {
                at -= 1;
            }
            at
        };
        let (a, b) = (place(), place());
        let (from, to) = (a.min(b), a.max(b));
        editor.session.replace(&text);
        let range = obj! { "start" => position(&text, from), "end" => position(&text, to) };
        let answer = editor.session.ask(
            "rangeFormatting",
            vec![("range", range), ("options", obj! {})],
        );
        let answer = answer.expect("an answer");
        if answer != Json::Null {
            let new = apply(&text, list(&answer, ""));
            let shown = || format!("seed {seed}: {name}, {from}..{to}\n{text}\n--- after\n{new}");
            // The formatter also turns `static async` around, and sorts the names of an import.
            let letters = |text: &str| {
                let mut all: Vec<char> = bare(text).chars().collect();
                all.sort_unstable();
                all
            };
            assert!(letters(&new) == letters(&text), "other code: {}", shown());
            if !text.contains("import ") {
                assert_eq!(
                    meaning(&new),
                    meaning(&text),
                    "another program: {}",
                    shown()
                );
            }
            assert_eq!(
                new.matches("\r\n").count() > 0,
                text.matches("\r\n").count() > 0,
                "{}",
                shown()
            );
            if text.contains("\r\n") {
                assert_eq!(
                    new.matches("\r\n").count(),
                    new.matches('\n').count(),
                    "{}",
                    shown()
                );
            }
            changed += usize::from(new != text);
            let items = |text| parse(FileId::default(), text).module.items;
            // The comments before an item belong to it.
            let mut start = 0;
            for (old, now) in items(&text).iter().zip(&items(&new)) {
                let (old, now) = (old.span, now.span);
                let is_behind = std::mem::replace(&mut start, old.end) as usize > to;
                if (old.end as usize) < from || is_behind {
                    let old = &text[old.start as usize..old.end as usize];
                    let now = &new[now.start as usize..now.end as usize];
                    assert_eq!(old, now, "not selected: {}", shown());
                }
            }
        }
        editor.breaks = if text.contains("\r\n") { "\r\n" } else { "\n" };
        editor.caret = from;
        editor.insert("}", to - from);
        editor.caret += 1;
        editor.tidy(&format!("seed {seed}: {name}"));
    }
    println!("{changed} selections, {} braces", editor.changed);
    assert!(changed > 0);
}
