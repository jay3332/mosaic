//! Regular expressions, by going back when a way doesn't match. What the runtime's don't have is left out: such a one isn't read.

use std::cell::Cell;

/// Where the whole match and each group are, as numbers of characters.
pub(super) type Found = Vec<Option<(usize, usize)>>;

pub(super) struct Regex {
    ways: Ways,
    groups: usize,
    flags: Flags,
}

#[derive(Clone, Copy, Default)]
struct Flags {
    all: bool,
    any_case: bool,
    lines: bool,
    dot_is_all: bool,
}

/// Alternatives, each of which is a sequence.
type Ways = Vec<Vec<Part>>;

enum Part {
    Char(char),
    Any,
    Class(bool, Vec<Item>),
    Start,
    End,
    /// `\b`, and `\B` if it isn't one.
    Edge(bool),
    /// With its number, if it has one.
    Group(Option<usize>, Ways),
    /// `(?=…)`, and `(?!…)` if it must not match.
    Ahead(bool, Ways),
    Behind(bool, Ways),
    Same(usize),
    Repeat {
        of: Box<Self>,
        least: usize,
        most: usize,
        is_short: bool,
    },
}

enum Item {
    Range(char, char),
    /// Half of a character, which isn't in our texts.
    Half,
    /// What `\d` and the like stand for, or everything else.
    Kind(bool, fn(char) -> bool),
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_space(c: char) -> bool {
    c.is_whitespace() && c != '\u{85}' || c == '\u{feff}'
}

fn is_line_end(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

fn small(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

impl Regex {
    /// Reads `/…/flags`.
    pub fn new(text: &str) -> Option<Self> {
        let end = text.rfind('/')?;
        let mut flags = Flags::default();
        for flag in text[end + 1..].chars() {
            match flag {
                'g' => flags.all = true,
                'i' => flags.any_case = true,
                'm' => flags.lines = true,
                's' => flags.dot_is_all = true,
                'u' => {}
                _ => return None,
            }
        }
        let mut reader = Reader {
            text: text.get(1..end)?.chars().collect(),
            at: 0,
            groups: 0,
        };
        let ways = reader.ways()?;
        (reader.at == reader.text.len()).then_some(Self {
            ways,
            groups: reader.groups,
            flags,
        })
    }

    /// Whether it has the flag `g`.
    pub const fn is_for_all(&self) -> bool {
        self.flags.all
    }

    /// The first match from a place on.
    pub fn find(&self, text: &[char], from: usize) -> Option<Found> {
        let run = Run {
            text,
            flags: self.flags,
            steps: Cell::new(0),
        };
        (from..=text.len()).find_map(|start| {
            let mut found = vec![None; self.groups + 1];
            let mut end = None;
            run.ways(&self.ways, start, &mut found, &mut |at, _| {
                end = Some(at);
                true
            });
            found[0] = Some((start, end?));
            Some(found)
        })
    }

    /// All matches, one after the other.
    pub fn find_all(&self, text: &[char]) -> Vec<Found> {
        let (mut all, mut from) = (Vec::new(), 0);
        while from <= text.len() {
            let Some(found) = self.find(text, from) else {
                break;
            };
            let (start, end) = found[0].unwrap_or_default();
            from = end + usize::from(start == end);
            all.push(found);
        }
        all
    }
}

struct Reader {
    text: Vec<char>,
    at: usize,
    groups: usize,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.text.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }

    fn eat(&mut self, wanted: &str) -> bool {
        let count = wanted.chars().count();
        let is_there = self.text[self.at..]
            .iter()
            .copied()
            .take(count)
            .eq(wanted.chars());
        self.at += if is_there { count } else { 0 };
        is_there
    }

    fn ways(&mut self) -> Option<Ways> {
        let mut ways = vec![Vec::new()];
        while let Some(c) = self.peek() {
            match c {
                ')' => break,
                '|' => {
                    self.at += 1;
                    ways.push(Vec::new());
                }
                _ => {
                    let part = self.part()?;
                    let part = self.repeated(part)?;
                    ways.last_mut()?.push(part);
                }
            }
        }
        Some(ways)
    }

    fn part(&mut self) -> Option<Part> {
        Some(match self.next()? {
            '^' => Part::Start,
            '$' => Part::End,
            '.' => Part::Any,
            '[' => self.class()?,
            '(' => {
                let part = if self.eat("?:") {
                    Part::Group(None, self.ways()?)
                } else if self.eat("?=") {
                    Part::Ahead(true, self.ways()?)
                } else if self.eat("?!") {
                    Part::Ahead(false, self.ways()?)
                } else if self.eat("?<=") {
                    Part::Behind(true, self.ways()?)
                } else if self.eat("?<!") {
                    Part::Behind(false, self.ways()?)
                } else if self.peek() == Some('?') {
                    return None;
                } else {
                    self.groups += 1;
                    let number = self.groups;
                    Part::Group(Some(number), self.ways()?)
                };
                self.eat(")").then_some(part)?
            }
            '\\' => match self.peek()? {
                'b' | 'B' => Part::Edge(self.next()? == 'b'),
                digit @ '1'..='9' => {
                    self.at += 1;
                    Part::Same(digit as usize - '0' as usize)
                }
                _ => match self.escaped()? {
                    Item::Range(c, _) => Part::Char(c),
                    other => Part::Class(true, vec![other]),
                },
            },
            '*' | '+' | '?' => return None,
            c => Part::Char(c),
        })
    }

    /// What is behind a `\`.
    fn escaped(&mut self) -> Option<Item> {
        let c = self.next()?;
        let one = |c: char| Some(Item::Range(c, c));
        match c {
            'd' => Some(Item::Kind(true, |c| c.is_ascii_digit())),
            'D' => Some(Item::Kind(false, |c| c.is_ascii_digit())),
            'w' => Some(Item::Kind(true, is_word)),
            'W' => Some(Item::Kind(false, is_word)),
            's' => Some(Item::Kind(true, is_space)),
            'S' => Some(Item::Kind(false, is_space)),
            'p' | 'P' => {
                let end = self.text[self.at..].iter().position(|c| *c == '}')?;
                let name: String = self.text[self.at..=self.at + end].iter().collect();
                self.at += end + 1;
                let is: fn(char) -> bool = match &*name {
                    "{Alphabetic}" => char::is_alphabetic,
                    "{White_Space}" => char::is_whitespace,
                    "{Lowercase}" => char::is_lowercase,
                    "{Uppercase}" => char::is_uppercase,
                    _ => return None,
                };
                Some(Item::Kind(c == 'p', is))
            }
            'n' => one('\n'),
            'r' => one('\r'),
            't' => one('\t'),
            'f' => one('\u{c}'),
            'v' => one('\u{b}'),
            'b' => one('\u{8}'),
            '0' => one('\0'),
            'x' => self.code(2),
            'u' => self.code(4),
            c if c.is_ascii_alphanumeric() => None,
            c => one(c),
        }
    }

    fn code(&mut self, count: usize) -> Option<Item> {
        let digits: String = self.text.get(self.at..self.at + count)?.iter().collect();
        self.at += count;
        let code = u32::from_str_radix(&digits, 16).ok()?;
        Some(char::from_u32(code).map_or(Item::Half, |c| Item::Range(c, c)))
    }

    fn class(&mut self) -> Option<Part> {
        let is_in = !self.eat("^");
        let mut items = Vec::new();
        loop {
            let item = match self.next()? {
                ']' => return Some(Part::Class(is_in, items)),
                '\\' => self.escaped()?,
                c => Item::Range(c, c),
            };
            let is_range = self.peek() == Some('-') && self.text.get(self.at + 1) != Some(&']');
            items.push(match item {
                Item::Range(first, _) if is_range => {
                    self.at += 1;
                    let last = match self.next()? {
                        '\\' => match self.escaped()? {
                            Item::Range(last, _) => last,
                            _ => return None,
                        },
                        last => last,
                    };
                    Item::Range(first, last)
                }
                // `\ud800-\udfff`
                Item::Half if is_range => {
                    self.at += 2;
                    self.escaped()?
                }
                item => item,
            });
        }
    }

    fn repeated(&mut self, part: Part) -> Option<Part> {
        let (least, most) = match self.peek() {
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('?') => (0, 1),
            Some('{') => {
                self.at += 1;
                let least = self.number()?;
                let most = if !self.eat(",") {
                    least
                } else if self.peek() == Some('}') {
                    usize::MAX
                } else {
                    self.number()?
                };
                (self.peek() == Some('}')).then_some((least, most))?
            }
            _ => return Some(part),
        };
        self.at += 1;
        let is_short = self.eat("?");
        Some(Part::Repeat {
            of: Box::new(part),
            least,
            most,
            is_short,
        })
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        self.text[start..self.at]
            .iter()
            .collect::<String>()
            .parse()
            .ok()
    }
}

/// How often a match may go on, so that a bad pair of text and expression ends.
const LONGEST: u32 = 5_000_000;

struct Run<'t> {
    text: &'t [char],
    flags: Flags,
    steps: Cell<u32>,
}

/// What is behind a part: gets the place, and says whether it matches from there on.
type Rest<'r> = &'r mut dyn FnMut(usize, &mut Found) -> bool;

impl Run<'_> {
    fn ways(&self, ways: &Ways, at: usize, found: &mut Found, rest: Rest) -> bool {
        ways.iter().any(|parts| self.parts(parts, at, found, rest))
    }

    fn parts(&self, parts: &[Part], at: usize, found: &mut Found, rest: Rest) -> bool {
        match parts {
            [] => rest(at, found),
            [first, others @ ..] => self.part(first, at, found, &mut |at, found| {
                self.parts(others, at, found, rest)
            }),
        }
    }

    fn is_edge(&self, at: usize) -> bool {
        let is = |i: Option<usize>| {
            i.and_then(|i| self.text.get(i))
                .is_some_and(|c| is_word(*c))
        };
        is(at.checked_sub(1)) != is(Some(at))
    }

    fn is_same(&self, a: char, b: char) -> bool {
        a == b || self.flags.any_case && small(a) == small(b)
    }

    fn is_one(&self, part: &Part, c: char) -> Option<bool> {
        Some(match part {
            Part::Char(own) => self.is_same(*own, c),
            Part::Any => self.flags.dot_is_all || !is_line_end(c),
            Part::Class(is_in, items) => {
                let has = |c: char| {
                    items.iter().any(|item| match item {
                        Item::Range(first, last) => (*first..=*last).contains(&c),
                        Item::Half => false,
                        Item::Kind(is, f) => f(c) == *is,
                    })
                };
                let mut upper = c.to_uppercase();
                let is_there = has(c)
                    || self.flags.any_case && (has(small(c)) || upper.next().is_some_and(has));
                is_there == *is_in
            }
            _ => return None,
        })
    }

    fn part(&self, part: &Part, at: usize, found: &mut Found, rest: Rest) -> bool {
        self.steps.set(self.steps.get() + 1);
        if self.steps.get() > LONGEST {
            return false;
        }
        match part {
            Part::Start => {
                let is_start = at == 0 || self.flags.lines && is_line_end(self.text[at - 1]);
                is_start && rest(at, found)
            }
            Part::End => {
                let next = self.text.get(at);
                let is_end = next.is_none_or(|c| self.flags.lines && is_line_end(*c));
                is_end && rest(at, found)
            }
            Part::Edge(is) => self.is_edge(at) == *is && rest(at, found),
            Part::Group(number, ways) => self.ways(ways, at, found, &mut |end, found| {
                let Some(number) = *number else {
                    return rest(end, found);
                };
                let old = found[number].replace((at, end));
                let is_done = rest(end, found);
                if !is_done {
                    found[number] = old;
                }
                is_done
            }),
            Part::Ahead(is, ways) => {
                self.ways(ways, at, found, &mut |_, _| true) == *is && rest(at, found)
            }
            Part::Behind(is, ways) => {
                let is_there =
                    (0..=at).any(|start| self.ways(ways, start, found, &mut |end, _| end == at));
                is_there == *is && rest(at, found)
            }
            Part::Same(number) => {
                let (start, end) = found.get(*number).copied().flatten().unwrap_or((at, at));
                let next = at + (end - start);
                let is_there = self.text.get(at..next).is_some_and(|here| {
                    let before = &self.text[start..end];
                    here.iter().zip(before).all(|(a, b)| self.is_same(*a, *b))
                });
                is_there && rest(next, found)
            }
            Part::Repeat {
                of,
                least,
                most,
                is_short,
            } => self.repeat(of, (*least, *most, *is_short), at, found, rest),
            _ => {
                let is_there =
                    (self.text.get(at)).is_some_and(|c| self.is_one(part, *c) == Some(true));
                is_there && rest(at + 1, found)
            }
        }
    }

    fn repeat(
        &self,
        of: &Part,
        (least, most, is_short): (usize, usize, bool),
        at: usize,
        found: &mut Found,
        rest: Rest,
    ) -> bool {
        // Parts of one character need no calls inside of each other.
        if self.is_one(of, 'a').is_some() {
            let fits = |c: &&char| self.is_one(of, **c) == Some(true);
            let longest = self.text[at..].iter().take(most).take_while(fits).count();
            if longest < least {
                return false;
            }
            let mut counts = least..=longest;
            return if is_short {
                counts.any(|count| rest(at + count, found))
            } else {
                counts.rev().any(|count| rest(at + count, found))
            };
        }
        if least == 0 && is_short && rest(at, found) {
            return true;
        }
        let more = most > 0
            && self.part(of, at, found, &mut |end, found| {
                // A round that takes nothing would go on for ever.
                if end == at && least == 0 {
                    return false;
                }
                let left = (least.saturating_sub(1), most.saturating_sub(1), is_short);
                self.repeat(of, left, end, found, rest)
            });
        more || least == 0 && !is_short && rest(at, found)
    }
}

#[cfg(test)]
mod tests {
    use super::Regex;

    /// The matches, with their groups, between `|`.
    fn all(regex: &str, text: &str) -> String {
        let text: Vec<char> = text.chars().collect();
        let regex = Regex::new(regex).expect("it can be read");
        let found = regex.find_all(&text).into_iter().map(|found| {
            let parts = found.into_iter().map(|part| match part {
                Some((start, end)) => text[start..end].iter().collect(),
                None => "-".to_owned(),
            });
            parts.collect::<Vec<String>>().join(",")
        });
        found.collect::<Vec<_>>().join("|")
    }

    #[test]
    fn finds_what_javascript_finds() {
        let cases = [
            (r"/(-?)(\d*)\.?(\d*)/", "-12.50", "-12.50,-,12,50|,,,"),
            (r"/\B(?=(\d{3})+$)/g", "1234567", ",567|,567"),
            (r"/\B(?=(\d\d)*\d{3}$)/g", "1234567", ",34|,-"),
            (
                r"/'([^']*)'|([A-Za-z])\2*/g",
                "yyyy 'of' M",
                "yyyy,-,y|'of',of,-|M,-,M",
            ),
            (
                r"/^[^-]*(?:-(?!\d{3}(?!\w))\w{3,})*-([a-z]{2}|\d{3})(?!\w)/i",
                "zh-Hant-TW",
                "zh-Hant-TW,TW",
            ),
            (r"/^@/m", "a\n@b\n@c", "@|@"),
            (r"/a+?b|a*/", "aab", "aab|"),
            (r"/(a|ab)(c|bcd)(d*)/", "abcd", "abcd,a,bcd,"),
            (r"/(?<=\$)\d+(?<!0)/", "$150 20", "15"),
            (r"/[\]\-a-c]+/", "x]-bz", "]-b"),
            (r"/^\p{White_Space}+|\p{White_Space}+$/gu", " a b ", " | "),
            (r"/(a*)*b/", "aaaac", ""),
            (r"/[\ud800-\udfff]/", "-\u{1f600}", ""),
            (r"/[^\0-\x1f\x7f-\x9f]/", "\n\u{20ac}", "\u{20ac}"),
        ];
        for (regex, text, wanted) in cases {
            assert_eq!(all(regex, text), wanted, "{regex} in {text:?}");
        }
        for regex in ["/a/y", "/(?<name>a)/", "/(a/", "/*a/"] {
            assert!(Regex::new(regex).is_none(), "{regex}");
        }
    }
}
