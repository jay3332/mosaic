//! Runs the productions as a parsing expression grammar.

use std::collections::HashMap;

use super::lexer::{HARD, Kind, Token, Wrong, tokens};
use super::notation::{Node, productions};

/// What the grammar depends on besides the next tokens.
type Mode = u8;
/// The place is in a head, where `{` doesn't start children.
const HEAD: Mode = 1;
/// The innermost open bracket is `(`, `[` or `${`.
const FREE: Mode = 2;

/// A piece of a production, ready to run.
#[derive(Clone, Debug)]
enum Step {
    Rule(usize),
    Token(Test),
    Quoted(String),
    Mark(Mark),
    Choice(Vec<Step>),
    Sequence(Vec<(Step, Change)>),
    Optional(Box<Step>),
    Repeated(Box<Step>, bool),
    Ahead(Box<Step>),
    Not(Box<Step>),
}

/// The mode of a part of a sequence.
#[derive(Clone, Copy, Debug)]
enum Change {
    /// That of the sequence.
    Same,
    /// It is after a `<head>`.
    Head,
    /// It is in brackets.
    Set(Mode),
}

#[derive(Clone, Copy, Debug)]
enum Test {
    Name,
    HardKeyword,
    UpperName,
    LowerName,
    Word,
    Kind(Kind),
}

#[derive(Clone, Copy, Debug)]
enum Mark {
    SameLine,
    Joined,
    Touching,
    AfterName,
    Children,
    Head,
    LineEnd,
    AfterClosing,
    ValueFollows,
}

/// The productions, ready to recognize texts.
pub struct Grammar {
    names: Vec<String>,
    rules: Vec<Step>,
    pub(super) nodes: HashMap<String, Node>,
}

impl Default for Grammar {
    fn default() -> Self {
        Self::new(super::CHAPTER)
    }
}

/// Whether a letter has the Unicode property Uppercase.
fn is_upper(word: &str) -> bool {
    word.chars().next().is_some_and(char::is_uppercase)
}

impl Grammar {
    /// Reads the productions of a chapter.
    pub fn new(chapter: &str) -> Self {
        let mut all = productions(chapter);
        // A code block in the specification may be a part of a component or function.
        all.push(("Snippet".to_string(), Node::Name("Members".to_string())));
        let names: Vec<String> = all.iter().map(|(name, _)| name.clone()).collect();
        let rules = all.iter().map(|(_, node)| step(node, &names)).collect();
        Self {
            names,
            rules,
            nodes: all.into_iter().collect(),
        }
    }

    /// Whether a text is a module; if not, why.
    pub fn accepts(&self, text: &str) -> Result<(), Wrong> {
        self.accepts_as(text, "Module")
    }

    /// Whether a text matches this production from beginning to end.
    pub fn accepts_as(&self, text: &str, production: &str) -> Result<(), Wrong> {
        let tokens = tokens(text)?;
        let start = self
            .names
            .iter()
            .position(|n| n == production)
            .expect("the production exists");
        let mut run = Run {
            grammar: self,
            text,
            tokens: &tokens,
            known: HashMap::default(),
            furthest: 0,
            wanted: String::new(),
            quiet: 0,
        };
        let end = run.rule(start, 0, 0);
        if end.is_some_and(|end| tokens[end].kind == Kind::End) {
            return Ok(());
        }
        if let Some(end) = end {
            run.fail(end, "the end");
        }
        let token = &tokens[run.furthest];
        let message = format!(
            "found {:?} instead of {}",
            &text[token.range.clone()],
            run.wanted
        );
        Err(Wrong {
            code: "syntax",
            at: token.range.start,
            message,
        })
    }
}

fn step(node: &Node, names: &[String]) -> Step {
    let boxed = |node: &Node| Box::new(step(node, names));
    match node {
        Node::Name(name) => match names.iter().position(|n| n == name) {
            Some(rule) => Step::Rule(rule),
            None => Step::Token(match name.as_str() {
                "name" => Test::Name,
                "hard-keyword" => Test::HardKeyword,
                "upper-name" => Test::UpperName,
                "lower-name" => Test::LowerName,
                "word" => Test::Word,
                "number" => Test::Kind(Kind::Number),
                "index" => Test::Kind(Kind::Index),
                "char" => Test::Kind(Kind::Char),
                "color" => Test::Kind(Kind::Color),
                "string" => Test::Kind(Kind::Str),
                "string-start" => Test::Kind(Kind::StrStart),
                "string-text" => Test::Kind(Kind::StrText),
                "string-name" => Test::Kind(Kind::StrName),
                "string-end" => Test::Kind(Kind::StrEnd),
                _ => panic!("`{name}` isn't defined"),
            }),
        },
        Node::Quoted(text) => Step::Quoted(text.clone()),
        Node::Mark(mark) => Step::Mark(match mark.as_str() {
            "same-line" => Mark::SameLine,
            "joined" => Mark::Joined,
            "touching" => Mark::Touching,
            "after-name" => Mark::AfterName,
            "children" => Mark::Children,
            "head" => Mark::Head,
            "line-end" => Mark::LineEnd,
            "after-closing" => Mark::AfterClosing,
            "value-follows" => Mark::ValueFollows,
            _ => panic!("the mark <{mark}> has no meaning here"),
        }),
        Node::Choice(options) => Step::Choice(options.iter().map(|o| step(o, names)).collect()),
        Node::Sequence(parts) => {
            let (mut inside, mut head) = (Vec::new(), false);
            let mut steps = Vec::new();
            for part in parts {
                if let Node::Quoted(text) = part
                    && matches!(text.as_str(), ")" | "]" | "}")
                {
                    inside.pop();
                }
                let around = if head { Change::Head } else { Change::Same };
                steps.push((
                    step(part, names),
                    inside.last().copied().map_or(around, Change::Set),
                ));
                match part {
                    Node::Quoted(text) if matches!(text.as_str(), "(" | "[" | "${") => {
                        inside.push(FREE)
                    }
                    Node::Quoted(text) if text == "{" => inside.push(0),
                    Node::Mark(mark) if mark == "head" => head = true,
                    _ => {}
                }
            }
            Step::Sequence(steps)
        }
        Node::Optional(part) => Step::Optional(boxed(part)),
        Node::Repeated(part, once) => Step::Repeated(boxed(part), *once),
        Node::Ahead(part) => Step::Ahead(boxed(part)),
        Node::Not(part) => Step::Not(boxed(part)),
    }
}

/// One text that is being recognized.
struct Run<'a> {
    grammar: &'a Grammar,
    text: &'a str,
    tokens: &'a [Token],
    /// Where each production that was tried ends.
    known: HashMap<(u32, u32, Mode), Option<usize>, std::hash::BuildHasherDefault<Mix>>,
    /// The furthest token that didn't fit, and what would have.
    furthest: usize,
    wanted: String,
    /// Whether what fails now is only looked at.
    quiet: u32,
}

/// A small hash for small keys.
#[derive(Default)]
struct Mix(u64);

impl std::hash::Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u32(u32::from(*byte));
        }
    }

    fn write_u32(&mut self, number: u32) {
        self.0 = (self.0.rotate_left(17) ^ u64::from(number)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }

    fn write_u8(&mut self, number: u8) {
        self.write_u32(u32::from(number));
    }
}

impl Run<'_> {
    fn of(&self, at: usize) -> &str {
        &self.text[self.tokens[at].range.clone()]
    }

    fn rule(&mut self, rule: usize, at: usize, mode: Mode) -> Option<usize> {
        let key = (rule as u32, at as u32, mode);
        if let Some(known) = self.known.get(&key) {
            return *known;
        }
        // A production that starts with itself would end here.
        self.known.insert(key, None);
        let grammar = self.grammar;
        let end = self.step(&grammar.rules[rule], at, mode);
        self.known.insert(key, end);
        end
    }

    /// Where a piece ends that starts at a token, if it matches.
    fn step(&mut self, step: &Step, at: usize, mode: Mode) -> Option<usize> {
        match step {
            Step::Rule(rule) => self.rule(*rule, at, mode),
            Step::Token(test) => {
                if self.is(*test, at) {
                    return Some(at + 1);
                }
                self.fail(at, &format!("{test:?}"))
            }
            Step::Quoted(text) => {
                if self.of(at) == text && matches!(self.tokens[at].kind, Kind::Word | Kind::Symbol)
                {
                    return Some(at + 1);
                }
                self.fail(at, text)
            }
            Step::Mark(mark) => {
                if self.holds(*mark, at, mode) {
                    return Some(at);
                }
                self.fail(at, &format!("{mark:?}"))
            }
            Step::Choice(options) => options
                .iter()
                .find_map(|option| self.step(option, at, mode)),
            Step::Sequence(steps) => {
                let mut end = at;
                for (step, change) in steps {
                    let mode = match change {
                        Change::Same => mode,
                        Change::Head => mode | HEAD,
                        Change::Set(mode) => *mode,
                    };
                    end = self.step(step, end, mode)?;
                }
                Some(end)
            }
            Step::Optional(part) => Some(self.step(part, at, mode).unwrap_or(at)),
            Step::Repeated(part, once) => {
                let mut end = match self.step(part, at, mode) {
                    None if *once => return None,
                    None => return Some(at),
                    Some(end) => end,
                };
                let mut before = at;
                while end > before {
                    before = end;
                    end = self.step(part, end, mode).unwrap_or(end);
                }
                Some(end)
            }
            Step::Ahead(part) => self.looks(part, at, mode).then_some(at),
            Step::Not(part) => (!self.looks(part, at, mode)).then_some(at),
        }
    }

    fn looks(&mut self, part: &Step, at: usize, mode: Mode) -> bool {
        self.quiet += 1;
        let matches = self.step(part, at, mode).is_some();
        self.quiet -= 1;
        matches
    }

    fn fail(&mut self, at: usize, wanted: &str) -> Option<usize> {
        if self.quiet == 0 && at >= self.furthest {
            if at > self.furthest {
                self.furthest = at;
                self.wanted.clear();
            }
            if self.wanted.len() < 200 {
                self.wanted
                    .push_str(if self.wanted.is_empty() { "" } else { ", " });
                self.wanted.push_str(wanted);
            }
        }
        None
    }

    fn is(&self, test: Test, at: usize) -> bool {
        let kind = self.tokens[at].kind;
        let word = self.of(at);
        let is_name = || kind == Kind::Word && word != "_" && !HARD.contains(&word);
        match test {
            Test::Name => is_name(),
            Test::HardKeyword => kind == Kind::Word && HARD.contains(&word),
            Test::UpperName => is_name() && is_upper(word),
            Test::LowerName => is_name() && !is_upper(word),
            Test::Word => kind == Kind::Word && word != "_",
            Test::Kind(wanted) => kind == wanted,
        }
    }

    fn holds(&self, mark: Mark, at: usize, mode: Mode) -> bool {
        let token = &self.tokens[at];
        let before = at.checked_sub(1).map(|at| &self.tokens[at]);
        let touches = before.is_some_and(|before| before.range.end == token.range.start);
        match mark {
            Mark::SameLine => !token.newline,
            Mark::Joined => mode & FREE != 0 || !token.newline,
            Mark::Touching => touches,
            Mark::AfterName => touches && before.is_some_and(|before| before.kind == Kind::Word),
            Mark::Children => mode & HEAD == 0,
            Mark::Head => true,
            Mark::LineEnd => token.newline,
            Mark::AfterClosing => {
                before.is_some_and(|b| matches!(b.kind, Kind::Str | Kind::StrEnd))
                    || (at > 0
                        && matches!(self.of(at - 1), ")" | "}")
                        && self.tokens[at - 1].kind == Kind::Symbol)
            }
            Mark::ValueFollows => {
                let is_spaced = !touches;
                let touches_next = self
                    .tokens
                    .get(at + 1)
                    .is_some_and(|next| next.range.start == token.range.end);
                !token.newline
                    && match (token.kind, self.of(at)) {
                        (Kind::Symbol, "." | "(" | "[") => is_spaced,
                        (Kind::Symbol, "-") => is_spaced && touches_next,
                        (Kind::Symbol, "!") => true,
                        (
                            Kind::Word,
                            "true" | "false" | "none" | "if" | "match" | "async" | "await"
                            | "spawn",
                        ) => true,
                        (Kind::Word, word) => !HARD.contains(&word),
                        (
                            Kind::Number | Kind::Str | Kind::StrStart | Kind::Char | Kind::Color,
                            _,
                        ) => true,
                        _ => false,
                    }
            }
        }
    }
}
