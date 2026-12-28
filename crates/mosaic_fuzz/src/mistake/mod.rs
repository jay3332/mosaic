//! Programs with one mistake.
//!
//! Most mistakes come from the texts in `rules_*.txt`: a few declarations or statements that are
//! right, one part that is changed so that a rule of the specification is broken, the code of the
//! diagnostic and the place where it belongs. They are put into a right program at a place that
//! fits. [`changes`] changes the program itself.

pub mod changes;
mod codes;

use std::ops::Range;
use std::rc::Rc;

use crate::ast::*;
use crate::make::Case;
use crate::rng::Rng;
use crate::ui::*;
use crate::walk::Change;

pub use codes::{Code, NOT_COVERED, codes_of};

/// Where the text of a rule belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Declarations of a module.
    Items,
    /// Statements in a function.
    Stmt,
    /// One view.
    View,
    /// One member of a component.
    Member,
    /// Statements in a test that has rendered a component as `view`.
    Test,
    /// A whole file. A line `@@` stands for the declarations of a right program.
    File,
    /// Several files, each after a line `--- path`.
    Package,
}

/// How the mistake is found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finder {
    /// By reading one file.
    Checker,
    /// With all kernels and specs, as `mosaic check` does it.
    Prover,
}

/// A rule of the specification with a text that keeps it, and the same text with one change that
/// breaks it.
#[derive(Clone, Debug)]
pub struct Rule {
    /// The code of the diagnostic.
    pub code: &'static str,
    /// Whether it is only a warning.
    pub is_warning: bool,
    /// Where the text belongs.
    pub place: Place,
    /// Whether the specification only says that the program is wrong, and leaves the code open: any
    /// of the same group is right.
    pub is_free: bool,
    /// Other codes that may be reported with it or instead of it, because of what stands around it in a program.
    pub others: Vec<&'static str>,
    /// Who reports it.
    pub finder: Finder,
    /// Whether the checker says something else or nothing yet, which is written down. Such a rule is
    /// only tried by itself.
    pub is_open: bool,
    text: &'static str,
}

/// Characters for the start and the end of the place that is reported. No generated text has them.
const OPEN: char = '\u{f0000}';
const CLOSE: char = '\u{f0001}';

/// A file with the places at which something should be reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Its path in the source root.
    pub path: String,
    /// Its text.
    pub text: String,
    /// Where the mistake may be reported, in bytes.
    pub marks: Vec<Range<usize>>,
}

/// A right program, the same with one mistake, and what must be said about it.
#[derive(Clone, Debug)]
pub struct Mistake {
    /// The code.
    pub code: &'static str,
    /// Whether it is a warning.
    pub is_warning: bool,
    /// Whether any other code of the same group is right too.
    pub is_free: bool,
    /// Other codes that may be reported with it or instead of it, because of what stands around it.
    pub others: Vec<&'static str>,
    /// Who reports it.
    pub finder: Finder,
    /// The files without the mistake.
    pub right: Vec<File>,
    /// The files with it.
    pub wrong: Vec<File>,
}

/// All rules with texts.
pub fn rules() -> Vec<Rule> {
    const FILES: [&str; 5] = [
        include_str!("rules_syntax.txt"),
        include_str!("rules_types.txt"),
        include_str!("rules_code.txt"),
        include_str!("rules_views.txt"),
        include_str!("rules_whole.txt"),
    ];
    let mut all = Vec::new();
    for file in FILES {
        for part in file.split("=== ").skip(1) {
            let (head, text) = part.split_once('\n').expect("a rule has a text");
            let mut words = head.split_whitespace();
            let code = words.next().expect("a rule has a code");
            let (mut place, mut finder) = (Place::Items, Finder::Checker);
            let (mut is_warning, mut is_free, mut is_open) = (false, false, false);
            let mut others = Vec::new();
            for word in words {
                match word {
                    "stmt" => place = Place::Stmt,
                    "view" => place = Place::View,
                    "member" => place = Place::Member,
                    "test" => place = Place::Test,
                    "file" => place = Place::File,
                    "package" => place = Place::Package,
                    "warning" => is_warning = true,
                    "free" => is_free = true,
                    "prove" => finder = Finder::Prover,
                    "open" => is_open = true,
                    _ if word.starts_with("or=") => others.extend(word[3..].split(',')),
                    _ => panic!("the rule {code} has the unknown word `{word}`"),
                }
            }
            all.push(Rule {
                code,
                is_warning,
                is_free,
                others,
                place,
                finder,
                is_open,
                text: text.strip_suffix('\n').unwrap_or(text),
            });
        }
    }
    all
}

/// Makes one mistake in a program. The seed chooses it. Nothing if the program has no place for it,
/// or if the checker doesn't find it.
pub fn mistake(case: &Case, seed: u64, rules: &[Rule]) -> Option<Mistake> {
    let mut rng = Rng::new(seed ^ 0x6d69_7374);
    if rng.chance(35) {
        return rng.pick(&changes::BREAKS).change(case, &mut rng);
    }
    let rule = rng.pick(rules);
    if rule.finder == Finder::Prover || rule.is_open {
        return None;
    }
    rule.within(case, &mut rng)
}

impl Rule {
    /// The text, right or wrong, with signs around the place that is reported.
    fn text(&self, is_wrong: bool) -> String {
        let is_marked = self.text.contains('«');
        let mut out = String::new();
        let mut rest = self.text;
        while let Some(at) = rest.find(['‹', '«', '»']) {
            out.push_str(&rest[..at]);
            let sign = rest[at..].chars().next().expect("found above");
            rest = &rest[at + sign.len_utf8()..];
            match sign {
                '«' => out.push(OPEN),
                '»' => out.push(CLOSE),
                _ => {
                    let end = rest.find('›').expect("a change has an end");
                    let (right, wrong) =
                        rest[..end].split_once('¦').expect("a change has two sides");
                    rest = &rest[end + '›'.len_utf8()..];
                    if !is_marked {
                        out.push(OPEN);
                    }
                    // A mark can start or end inside of one of the sides.
                    for c in (if is_wrong { wrong } else { right }).chars() {
                        out.push(match c {
                            '«' => OPEN,
                            '»' => CLOSE,
                            c => c,
                        });
                    }
                    if !is_marked {
                        out.push(CLOSE);
                    }
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// The smallest program for this rule, without anything around it.
    pub fn alone(&self) -> Mistake {
        self.mistake(|text| match self.place {
            Place::Items | Place::File | Place::Package => text.replace("@@", ""),
            Place::Stmt => format!("func main() needs {{ }} {{\n{text}\n}}\n"),
            Place::View => format!("component Main {{\nColumn {{\n{text}\n}}\n}}\n"),
            Place::Member => format!("component Main {{\n{text}\n\"main\"\n}}\n"),
            Place::Test => format!("component Main {{ \"main\" }}\ntest \"main\" {{\nlet view = render Main()\n{text}\n}}\n"),
        })
    }

    /// The rule in a program: its text is put somewhere where it fits. Nothing if there is no such
    /// place.
    pub fn within(&self, case: &Case, rng: &mut Rng) -> Option<Mistake> {
        let place = match self.place {
            Place::Items | Place::File | Place::Package | Place::Test => 0,
            Place::Stmt => count(case, |put| &mut put.blocks),
            Place::View => count(case, |put| &mut put.views),
            Place::Member => case
                .program
                .parts
                .iter()
                .filter(|p| is_component(p))
                .count(),
        };
        let at = match self.place {
            Place::Items => rng.below(case.program.items.len() + 1),
            Place::Stmt | Place::View | Place::Member if place == 0 => return None,
            Place::Stmt | Place::View | Place::Member => rng.below(place),
            Place::File | Place::Package | Place::Test => 0,
        };
        let inner = rng.bits();
        Some(self.mistake(|text| {
            let raw: Rc<str> = text.into();
            let mut new = case.clone();
            match self.place {
                Place::Items => new.program.items.insert(at, Item::Raw(raw)),
                Place::File | Place::Package => {
                    let own = if text.contains("@@") {
                        case.source()
                    } else {
                        String::new()
                    };
                    return text.replace("@@", &own);
                }
                Place::Test => new.script.insert(0, Action::Raw(raw)),
                Place::Member => {
                    let mut parts = new.program.parts.iter_mut().filter(|p| is_component(p));
                    parts
                        .nth(at)
                        .expect("counted before")
                        .members
                        .push(Member::Raw(raw));
                }
                Place::Stmt | Place::View => {
                    let mut put = Put {
                        inner: Rng::new(inner),
                        ..Put::default()
                    };
                    match self.place {
                        Place::Stmt => {
                            put.blocks = Places {
                                at: Some(at),
                                text: Some(raw),
                                count: 0,
                            }
                        }
                        _ => {
                            put.views = Places {
                                at: Some(at),
                                text: Some(raw),
                                count: 0,
                            }
                        }
                    }
                    put.walk(&mut new.program);
                }
            }
            new.source()
        }))
    }

    fn mistake(&self, whole: impl Fn(&str) -> String) -> Mistake {
        let files = |is_wrong| {
            let text = whole(&self.text(is_wrong));
            if self.place != Place::Package {
                return vec![File::new("main.mos", &text)];
            }
            text.split("--- ")
                .skip(1)
                // The last one can be empty: a language without translations.
                .map(|part| part.split_once('\n').unwrap_or((part, "")))
                .map(|(path, text)| File::new(&path.replace([OPEN, CLOSE], ""), text))
                .collect()
        };
        Mistake {
            code: self.code,
            is_warning: self.is_warning,
            is_free: self.is_free,
            others: self.others.clone(),
            finder: self.finder,
            right: files(false),
            wrong: files(true),
        }
    }
}

impl File {
    /// Takes the signs out of a text.
    fn new(path: &str, marked: &str) -> Self {
        let mut text = String::with_capacity(marked.len());
        let (mut open, mut marks) = (Vec::new(), Vec::new());
        for c in marked.chars() {
            match c {
                OPEN => open.push(text.len()),
                CLOSE => marks.push(open.pop().expect("a mark starts before it ends")..text.len()),
                c => text.push(c),
            }
        }
        assert!(open.is_empty(), "a mark in {path} has no end");
        Self {
            path: path.into(),
            text,
            marks,
        }
    }
}

/// Places of one kind, and which of them is meant.
#[derive(Default)]
struct Places {
    count: usize,
    at: Option<usize>,
    text: Option<Rc<str>>,
}

impl Places {
    /// Counts a place, and gives the text if it is the one.
    fn next(&mut self) -> Option<Rc<str>> {
        let is_it = self.at == Some(self.count);
        self.count += 1;
        if is_it { self.text.take() } else { None }
    }
}

/// Counts places for statements and views, or puts a text at one.
struct Put {
    blocks: Places,
    views: Places,
    inner: Rng,
}

impl Default for Put {
    fn default() -> Self {
        Self {
            blocks: Places::default(),
            views: Places::default(),
            inner: Rng::new(0),
        }
    }
}

impl Put {
    /// Looks at all code in which a rule may print something. Constants, contexts and the conditions of types may not.
    fn walk(&mut self, program: &mut Program) {
        let mut hidden = Vec::new();
        each_constant(program, |e| {
            let nothing = Expr::new(Kind::None, e.ty.clone());
            hidden.push(std::mem::replace(e, nothing));
        });
        self.walk_program(program);
        let mut hidden = hidden.into_iter();
        each_constant(program, |e| *e = hidden.next().expect("they are all there"));
    }
}

/// What is evaluated while compiling.
fn each_constant(program: &mut Program, mut what: impl FnMut(&mut Expr)) {
    for def in &mut program.types {
        if let Shape::Refined(_, _, cond) = &mut def.shape {
            what(cond);
        }
    }
    for item in &mut program.items {
        if let Item::Const(_, _, value) = item {
            what(value);
        }
    }
    for part in &mut program.parts {
        if let PartKind::Context(_, value) = &mut part.kind {
            what(value);
        }
    }
}

fn count(case: &Case, which: impl Fn(&mut Put) -> &mut Places) -> usize {
    let mut put = Put::default();
    put.walk(&mut case.program.clone());
    which(&mut put).count
}

impl Change for Put {
    fn block(&mut self, block: &mut Block) {
        // A block with one expression is written after `=` or `=>`, or is the value of an `if`.
        // Statements that take the code away from there would leave the rest without a value.
        let Some(places) = (0..block.len())
            .rev()
            .find(|i| !matches!(block[*i], Stmt::Expr(_)))
        else {
            return;
        };
        if let Some(text) = self.blocks.next() {
            block.insert(self.inner.below(places + 1), Stmt::Raw(text));
        }
    }

    fn views(&mut self, views: &mut Vec<View>) {
        // One view alone can be the root of a component, where nothing can stand next to it.
        let is_view = |view: &&View| !matches!(view, View::Let(..));
        if views.iter().filter(is_view).count() > 1
            && let Some(text) = self.views.next()
        {
            views.insert(self.inner.below(views.len() + 1), View::Raw(text));
        }
    }
}

fn is_component(part: &Part) -> bool {
    matches!(part.kind, PartKind::Component)
}
