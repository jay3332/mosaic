//! Finding a short, real use of something: in the example programs, the package that is open, and the library itself.
//!
//! Tokens tell where a name stands, and how much a use teaches. The checker then tells whether the name means the declaration
//! that is asked for, and not another one that is called the same.

use mosaic_base::{FileId, Span};
use mosaic_check::{Look, Project, SemanticIndex, look};
use mosaic_syntax::token::{Token, TokenKind as T};

use crate::declarations::{Kind, Part, PartKind};

use super::{Library, Page, Topic};

include!(concat!(env!("OUT_DIR"), "/examples.rs"));

/// A program with an example of each component that the example programs don't show well.
pub(super) const GALLERY: &str = include_str!("gallery.mos");

/// A use of something.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Example {
    /// The file and the line that it is from, when it is from a real program.
    pub place: Option<(String, u32)>,
    /// One or more lines without a line break at the end.
    pub text: String,
}

/// Longer examples aren't quoted.
const MOST_LINES: usize = 10;

/// How many files are checked to find a use that means the right thing. Each one takes time.
const MOST_FILES: usize = 8;

/// What a use looks like.
enum Pattern<'a> {
    /// `Button(…) { … }`: the whole view.
    View(&'a str),
    /// `clock.now()`: the line around the use of something from a service.
    Service(&'a str),
    /// `gradient(…)`: the line around the call.
    Func(&'a str),
    /// `Border(…)`, `Size.zero`: the line around it, or a whole function that takes one. The language has most of its own types
    /// without such a name, and shows them where a value starts: `state seen: Set<int> = []`.
    Type(&'a str, bool),
    /// `use Primary`, `provide locale = …`: the line around it.
    Name(&'a str),
    /// `files.read`, `color.accent`, `.sorted`: the line around it. The first part can be missing.
    Member(Option<&'a str>, &'a str),
    /// `Row(pad: space.md)`, `Box(on hover(inside) => …)`: the view that is given an argument or listens to an event. The
    /// second part has the names of the views that it can be.
    Argument(Vec<&'a str>, Vec<&'a str>),
}

/// What an example is wanted for.
struct Wanted<'a> {
    pattern: Pattern<'a>,
    /// Where it is declared. An example has to mean one of these.
    declared: Vec<Span>,
    /// The type that a member belongs to: a value that is written with this type is probably the right one.
    owner: Option<&'a str>,
    /// It is in the library, where everybody finds it without an import.
    is_of_library: bool,
}

/// A place where the name stands in the right way.
struct Use {
    /// How much it teaches.
    score: i64,
    /// The number of the file among those that are searched.
    file: usize,
    /// Where the name is.
    name: u32,
    /// Where the quote begins and ends.
    from: usize,
    to: usize,
}

/// A file that can have an example.
#[derive(Clone, Copy)]
struct Program<'a> {
    path: &'a str,
    text: &'a str,
    /// `None` for the examples that are part of this program.
    file: Option<FileId>,
}

impl Library<'_> {
    /// The best use of a topic that there is. `None` if every use means something else with the same name.
    pub fn example(&self, topic: Topic) -> Option<Example> {
        let Some(page) = self.page(topic) else {
            let text = self.entry(topic)?.example?.to_owned();
            return Some(Example { place: None, text });
        };
        let is_component = page.declarations[0].kind == Kind::Component;
        if is_component && page.package.is_none() && self.part(topic).is_none() {
            if page.is_view() {
                return None;
            }
            if let Some(text) = in_gallery(&page.name) {
                return Some(Example { place: None, text });
            }
        }
        if let Some((_, part)) = self.part(topic)
            && part.kind == PartKind::Field
        {
            // `Font("serif", size: 19px)` says more about a field than `ink.font.size * 0.36`.
            let made = Wanted {
                pattern: Pattern::Argument(vec![&part.name], vec![&page.name]),
                ..self.wanted(topic, page)
            };
            let found = self.use_of(&made);
            let found = found.or_else(|| self.use_of(&self.wanted(topic, page)));
            // Fields are often given by their place alone, as in `Border(1px, color.border)`.
            return found.or_else(|| {
                let of_type = Wanted {
                    pattern: Pattern::Type(&page.name, false),
                    declared: page.declarations.iter().map(|d| d.span).collect(),
                    ..self.wanted(topic, page)
                };
                let is_made = |found: &Example| found.text.contains(&format!("{}(", page.name));
                self.use_of(&of_type).filter(is_made)
            });
        }
        let found = self.use_of(&self.wanted(topic, page));
        if found.is_some() {
            return found;
        }
        if let Some((declaration, part)) = self.part(topic) {
            // `Border(color.accent, 2px)` never names the field `color`, and still shows it. A place that only has the type doesn't.
            let is_field = declaration.kind == Kind::Struct && part.kind == PartKind::Field;
            let whole = Topic::Page(self.pages.iter().position(|one| one.name == page.name)?);
            let made = format!("{}(", page.name);
            return self
                .use_of(&self.wanted(whole, page))
                .filter(|example| is_field && example.text.contains(&made));
        }
        self.use_of(&self.argument_with(page)?)
    }

    fn use_of(&self, wanted: &Wanted) -> Option<Example> {
        let files = |is_right: &dyn Fn(FileId, &str) -> bool| -> Vec<Program> {
            let files = self.project.files().map(|file| {
                let source = self.sources().file(file);
                Program {
                    path: &source.path,
                    text: &source.text,
                    file: Some(file),
                }
            });
            files
                .filter(|p| p.file.is_some_and(|file| is_right(file, p.path)))
                .collect()
        };
        let own = files(&|file, _| !self.project.is_std(file));
        if !wanted.is_of_library {
            return self.best(wanted, &own);
        }
        let shipped = EXAMPLES.iter().map(|(path, text)| Program {
            path,
            text,
            file: None,
        });
        // The library is the last, because it uses what others don't have.
        self.best(wanted, &shipped.collect::<Vec<_>>())
            .or_else(|| self.best(wanted, &own))
            .or_else(|| {
                let library = files(&|file, path| {
                    self.project.is_std(file) && !path.starts_with("std/icons/")
                });
                self.best(wanted, &library)
            })
    }

    fn wanted<'a>(&'a self, topic: Topic, page: &'a Page) -> Wanted<'a> {
        let first = &page.declarations[0];
        let is_of_library = page.package.is_none();
        // `TestClock` stands in for `clock`, and is used by that name.
        let is_service = first.kind == Kind::Service && first.of.is_none();
        let Some((_, part)) = self.part(topic) else {
            let name = page.name.as_str();
            let pattern = match (first.kind, name.split_once('.')) {
                (_, Some((module, name))) => Pattern::Member(Some(module), name),
                (Kind::Component, _) => Pattern::View(name),
                (Kind::Service, _) if is_service => Pattern::Service(name),
                (Kind::Func, _) => Pattern::Func(name),
                (Kind::Extend, _) => Pattern::Type(name, true),
                (Kind::Struct | Kind::Enum | Kind::Type | Kind::Trait | Kind::Service, _) => {
                    Pattern::Type(name, false)
                }
                _ => Pattern::Name(name),
            };
            return Wanted {
                pattern,
                declared: page.declarations.iter().map(|d| d.span).collect(),
                owner: None,
                is_of_library,
            };
        };
        let mut declared = vec![part.span];
        let pattern = match part.kind {
            PartKind::Property | PartKind::Event => {
                let views = self.pages.iter().filter(|other| {
                    let has_own = || {
                        other.declarations[0]
                            .parts
                            .iter()
                            .any(|p| p.name == part.name)
                    };
                    other.is_component()
                        && (other.name == page.name || page.is_view() && !has_own())
                });
                let views: Vec<_> = views.collect();
                if part.kind == PartKind::Event {
                    declared = views.iter().map(|view| view.declarations[0].span).collect();
                }
                let views = views.iter().map(|page| page.name.as_str()).collect();
                Pattern::Argument(vec![&part.name], views)
            }
            _ => {
                let (group, name) = match part.name.rsplit_once('.') {
                    Some((group, name)) => (Some(group), name),
                    None => (None, part.name.as_str()),
                };
                Pattern::Member(group.or(is_service.then_some(&page.name)), name)
            }
        };
        Wanted {
            pattern,
            declared,
            owner: Some(&page.name),
            is_of_library,
        }
    }

    /// `Row(align: .center)` for the type `Align`, whose name is hardly ever written.
    fn argument_with<'a>(&'a self, page: &'a Page) -> Option<Wanted<'a>> {
        if page.package.is_some() || page.declarations[0].kind != Kind::Enum {
            return None;
        }
        let is_of_type = |part: &Part| {
            let ty = part.text.split_once(": ").map_or("", |(_, ty)| ty);
            part.kind == PartKind::Property && ty.split(" = ").next() == Some(&page.name)
        };
        let views = self.pages.iter().filter(|page| page.is_built_in);
        let parts = views.flat_map(|page| page.declarations.iter().flat_map(|d| &d.parts));
        let parts: Vec<&Part> = parts.filter(|part| is_of_type(part)).collect();
        let views = self.pages.iter().filter(|page| page.is_component());
        Some(Wanted {
            pattern: Pattern::Argument(
                parts.iter().map(|part| part.name.as_str()).collect(),
                views.map(|page| page.name.as_str()).collect(),
            ),
            declared: parts.iter().map(|part| part.span).collect(),
            owner: None,
            is_of_library: true,
        })
    }

    /// The use that teaches most, of those that mean what is wanted.
    fn best(&self, wanted: &Wanted, programs: &[Program]) -> Option<Example> {
        let mut uses = Vec::new();
        for (number, program) in programs.iter().enumerate() {
            // Reading every file would take longer than all the rest.
            let words = wanted.pattern.words();
            if !words.iter().any(|word| program.text.contains(word)) {
                continue;
            }
            let read;
            let tokens = match program.file {
                Some(file) => &self.project.parsed(file).tokens,
                None => {
                    read = mosaic_syntax::lex(FileId::default(), program.text);
                    &read.tokens
                }
            };
            find(Words(program.text, tokens), wanted, number, &mut uses);
        }
        uses.sort_by_key(|found| std::cmp::Reverse(found.score));
        let mut checked: Vec<(usize, FileId, SemanticIndex)> = Vec::new();
        for found in uses {
            let program = programs[found.file];
            let known = checked.iter().position(|(file, ..)| *file == found.file);
            let at = match known {
                Some(at) => at,
                None if checked.len() == MOST_FILES => continue,
                None => {
                    let Some((file, index)) = self.checked(program) else {
                        continue;
                    };
                    checked.push((found.file, file, index));
                    checked.len() - 1
                }
            };
            let (_, file, index) = &checked[at];
            let is_meant = match index.definition_at(*file, found.name) {
                Some(id) => wanted.declared.contains(&index.definitions[id].span),
                // What the language brings along is declared nowhere.
                None => matches!(wanted.pattern, Pattern::Type(_, true)),
            };
            if is_meant {
                let line = program.text[..found.from].matches('\n').count() as u32 + 1;
                return Some(Example {
                    place: Some((program.path.to_owned(), line)),
                    text: without_indent(program.text, found.from, found.to),
                });
            }
        }
        None
    }

    /// What the names in a file mean, and its number.
    fn checked(&self, program: Program) -> Option<(FileId, SemanticIndex)> {
        let own;
        let (project, file) = match program.file {
            Some(file) => (self.project, file),
            None => {
                let (project, file) = with_its_package(program)?;
                own = project;
                (&own, file)
            }
        };
        let only = Look {
            files: Some(&[file]),
            ..Look::default()
        };
        Some((file, look(project, &only)?.checked.index))
    }
}

/// An example program with everything that belongs to it.
fn with_its_package(program: Program) -> Option<(Project, FileId)> {
    let Some((folder, _)) = program.path.split_once("/src/") else {
        let project = Project::single(program.path, program.text);
        let file = project.find(program.path)?;
        return Some((project, file));
    };
    let source = format!("{folder}/src/");
    let mut project = Project::new();
    let package = project.add_package(folder, source.as_str());
    for (path, text) in EXAMPLES {
        if let Some(path) = path.strip_prefix(source.as_str()) {
            project.add_file(package, path, *text);
        }
    }
    let file = project.find(program.path)?;
    Some((project, file))
}

impl Pattern<'_> {
    /// Files without any of these have nothing that fits.
    fn words(&self) -> &[&str] {
        match self {
            Self::View(name) | Self::Service(name) | Self::Func(name) => std::slice::from_ref(name),
            Self::Type(name, _) | Self::Name(name) => std::slice::from_ref(name),
            Self::Member(_, name) => std::slice::from_ref(name),
            Self::Argument(names, _) => names,
        }
    }
}

/// What stands under the name of a component in the gallery.
fn in_gallery(name: &str) -> Option<String> {
    let mut lines = GALLERY
        .lines()
        .map(|line| line.get(4..).unwrap_or_default());
    lines.find(|line| {
        let names = line.strip_prefix("// ");
        names.is_some_and(|names| names.split(", ").any(|other| other == name))
    })?;
    // An empty line ends it, or the end of the block around the last one.
    let lines = lines.take_while(|line| !line.is_empty());
    Some(lines.collect::<Vec<_>>().join("\n"))
}

/// The text of a file, word by word.
#[derive(Clone, Copy)]
struct Words<'a>(&'a str, &'a [Token]);

impl<'a> Words<'a> {
    fn word(self, at: usize) -> &'a str {
        let token = self.1.get(at);
        token.map_or("", |t| &self.0[t.span.start as usize..t.span.end as usize])
    }

    fn kind(self, at: usize) -> T {
        self.1.get(at).map_or(T::Eof, |token| token.kind)
    }

    fn before(self, at: usize) -> T {
        at.checked_sub(1).map_or(T::Eof, |at| self.kind(at))
    }

    /// Whether a name gets a meaning of its own in this file: something is called like that, or it is imported.
    fn declares(self, name: &str) -> bool {
        (0..self.1.len()).any(|at| {
            self.word(at) == name
                && (is_declaring(self.before(at)) && !self.1[at].newline_before
                    || self.is_imported(at))
        })
    }

    /// Whether an import gives this name to something: `b` in `import a.b`, and `b` and `d` in `import a.{b, c as d}`.
    fn is_imported(self, at: usize) -> bool {
        let is_part = |kind| matches!(kind, T::Ident | T::Dot | T::Comma | T::LBrace | T::As);
        let start = (0..at).rev().find(|at| !is_part(self.kind(*at)));
        start.is_some_and(|start| self.kind(start) == T::Import)
            && !matches!(self.kind(at + 1), T::Dot | T::As)
    }

    /// What is called with the arguments among which a word stands: `Row` for both words in `Row(gap: 4px, on click => go())`.
    fn called(self, at: usize) -> Option<usize> {
        let mut depth = 0;
        for at in (0..at).rev() {
            match self.kind(at) {
                T::RParen | T::RBrace | T::RBracket | T::StrClose => depth += 1,
                T::LParen if depth == 0 => return at.checked_sub(1),
                T::LBrace | T::LBracket | T::StrOpen if depth == 0 => return None,
                T::LParen | T::LBrace | T::LBracket | T::StrOpen => depth -= 1,
                _ => {}
            }
        }
        None
    }

    /// From the name of a view to the end of its arguments and children, and how many there are.
    fn view(self, name: usize) -> ((usize, usize), usize) {
        let mut end = name;
        let mut count = 0;
        if self.kind(name + 1) == T::LParen {
            end = matching(self.1, name + 1);
            count = count_arguments(self.1, name + 1, end);
        }
        if self.kind(end + 1) == T::LBrace {
            end = matching(self.1, end + 1);
            count += 1;
        }
        ((name, end), count)
    }

    /// The values in this file that are written with a type: `names` in `names: List<string>`.
    fn values_of(self, ty: &str) -> Vec<&'a str> {
        let values =
            (1..self.1.len()).filter(|at| self.kind(*at) == T::Colon && self.word(at + 1) == ty);
        values.map(|at| self.word(at - 1)).collect()
    }
}

/// Collects the uses in a file.
fn find(words: Words, wanted: &Wanted, file: usize, uses: &mut Vec<Use>) {
    let Words(text, tokens) = words;
    let pattern = &wanted.pattern;
    let is_member = matches!(pattern, Pattern::Member(..) | Pattern::Argument(..));
    if wanted.is_of_library && !is_member && words.declares(pattern.words()[0]) {
        return;
    }
    let values = match (pattern, wanted.owner) {
        (Pattern::Member(None, _), Some(owner)) => words.values_of(owner),
        _ => Vec::new(),
    };
    for at in 0..tokens.len() {
        let word = words.word(at);
        if !pattern.words().contains(&word) {
            continue;
        }
        let before = words.before(at);
        let after = words.kind(at + 1);
        let mut name = at;
        let ((start, end), richness) = match pattern {
            Pattern::View(_) => {
                let is_view = matches!(after, T::LParen | T::LBrace)
                    && !is_declaring(before)
                    // The names of a rule, a property and a test.
                    && !matches!(before, T::For | T::Dot | T::Colon | T::Render | T::Explore);
                if !is_view {
                    continue;
                }
                let (place, count) = words.view(at);
                (place, count.min(4))
            }
            // An argument on a line of its own doesn't show whose it is.
            Pattern::Argument(_, views) => {
                let is_event = before == T::On;
                let is_first = matches!(before, T::LParen | T::Comma);
                let Some(view) = words.called(at) else {
                    continue;
                };
                if !views.contains(&words.word(view))
                    || !is_event && !(is_first && after == T::Colon)
                {
                    continue;
                }
                if is_event {
                    // Events are known by the view that tells them.
                    name = view;
                }
                (words.view(view).0, 1)
            }
            _ => {
                if is_declaring(before) {
                    continue;
                }
                let Some(line) = line_around(words, at) else {
                    continue;
                };
                // `color.accent` alone says nothing.
                if line.1 - line.0 < 3 {
                    continue;
                }
                let first = words.kind(line.0);
                let is_after_dot = matches!(before, T::Dot | T::QuestionDot);
                let richness = match pattern {
                    Pattern::View(_) | Pattern::Argument(..) => continue,
                    Pattern::Service(_) if after == T::Dot && !is_after_dot => {
                        usize::from(words.kind(at + 3) == T::LParen)
                    }
                    Pattern::Func(_) if matches!(after, T::LParen | T::Lt) && !is_after_dot => 1,
                    Pattern::Type(..) if matches!(after, T::LParen | T::Dot) && !is_after_dot => 1,
                    // As a type, it stands in what takes one, or keeps its promise.
                    Pattern::Type(..) if is_func(words, line.0) => 0,
                    Pattern::Type(..) if first == T::Extend && before == T::Colon => 1,
                    Pattern::Type(_, true) if matches!(first, T::State | T::Let | T::Var) => 0,
                    Pattern::Name(_) if !is_after_dot => 1,
                    // `Font(size: 18px)` shows what a field is for.
                    Pattern::Member(None, _)
                        if matches!(before, T::LParen | T::Comma)
                            && after == T::Colon
                            && (words.called(at))
                                .is_some_and(|name| wanted.owner == Some(words.word(name))) =>
                    {
                        101
                    }
                    Pattern::Member(owner, _)
                        if is_after_dot
                            && owner.is_none_or(|owner| at >= 2 && words.word(at - 2) == owner) =>
                    {
                        // The right ones first: finding out what a name means takes time.
                        let receiver = at.checked_sub(2).map_or("", |at| words.word(at));
                        let is_likely =
                            values.contains(&receiver) || wanted.owner == Some(receiver);
                        let call = after == T::LParen;
                        // `names.map(n => n.length)` says more than `names.map(change)`.
                        let end = match words.kind(at + 2) {
                            T::LParen => matching(tokens, at + 2),
                            _ => at + 2,
                        };
                        let has_function = call && words.kind(end + 1) == T::FatArrow;
                        usize::from(call)
                            + usize::from(has_function)
                            + if is_likely { 100 } else { 0 }
                    }
                    _ => continue,
                };
                (line, richness)
            }
        };
        let (from, to) = (
            tokens[start].span.start as usize,
            tokens[end].span.end as usize,
        );
        let lines = text[from..to].lines().count();
        if lines > MOST_LINES {
            continue;
        }
        let length = without_indent(text, from, to).len();
        // One of several arguments leaves open what they are for, and a case what it is a case of. `raw` says that this is an
        // exception.
        let is_poor = matches!(words.before(start), T::LParen | T::LBracket | T::Comma)
            || tokens[start].kind == T::Case
            || tokens[start..=end].iter().any(|t| t.kind == T::Raw);
        uses.push(Use {
            // Many arguments teach more, and long lines are hard to read.
            score: (richness * 40) as i64
                - length as i64
                - lines as i64 * 10
                - if is_poor { 40 } else { 0 },
            file,
            name: tokens[name].span.start,
            from,
            to,
        });
    }
}

/// Whether the word after this one is the name of something that is made there.
fn is_declaring(word: T) -> bool {
    matches!(
        word,
        T::Component
            | T::Template
            | T::Func
            | T::Struct
            | T::Enum
            | T::Trait
            | T::Service
            | T::Context
            | T::Layout
            | T::Draw
            | T::Gesture
            | T::Platform
            | T::Kernel
            | T::Theme
            | T::App
            | T::Type
            | T::Const
            | T::Let
            | T::Var
            | T::Property
            | T::State
            | T::Computed
            | T::Event
    )
}

/// Whether a function is declared from here on.
fn is_func(words: Words, first: usize) -> bool {
    let mut kinds = (first..).map(|at| words.kind(at));
    kinds.find(|kind| {
        !matches!(
            kind,
            T::Export | T::Async | T::Static | T::Mutating | T::Private
        )
    }) == Some(T::Func)
}

/// The token that closes the bracket at `open`.
fn matching(tokens: &[Token], open: usize) -> usize {
    let mut depth = 0i32;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        match token.kind {
            T::LParen | T::LBrace | T::LBracket | T::StrOpen => depth += 1,
            T::RParen | T::RBrace | T::RBracket | T::StrClose => depth -= 1,
            _ => {}
        }
        if depth <= 0 {
            return at;
        }
    }
    tokens.len().saturating_sub(1)
}

/// How many arguments there are between two brackets.
fn count_arguments(tokens: &[Token], open: usize, close: usize) -> usize {
    let mut at = open + 1;
    let mut count = usize::from(at < close);
    while at < close {
        match tokens[at].kind {
            T::LParen | T::LBrace | T::LBracket | T::StrOpen => at = matching(tokens, at),
            T::Comma if at + 1 < close => count += 1,
            _ => {}
        }
        at += 1;
    }
    count
}

/// The first and last token of the line around a token, with what is opened in it and the lines that go on from it. `None` if it
/// can't be understood alone.
fn line_around(words: Words, at: usize) -> Option<(usize, usize)> {
    let tokens = words.1;
    let first = (0..=at).rev().find(|at| tokens[*at].newline_before)?;
    // What a file imports shows nothing of how it is used.
    if words.kind(first) == T::Import || goes_on(words.kind(first)) {
        return None;
    }
    if first > 0 && awaits_more(words.kind(first - 1)) {
        return None;
    }
    let mut last = at;
    loop {
        last = (last..).find(|at| {
            let next = tokens.get(at + 1);
            next.is_none_or(|next| next.newline_before || next.kind == T::Eof)
        })?;
        let mut open = Vec::new();
        for at in first..=last {
            match words.kind(at) {
                T::LParen | T::LBrace | T::LBracket => open.push(at),
                T::RParen | T::RBrace | T::RBracket => _ = open.pop()?,
                _ => {}
            }
        }
        if let Some(open) = open.first() {
            last = matching(tokens, *open);
        } else if awaits_more(words.kind(last)) || goes_on(words.kind(last + 1)) {
            last += 1;
        } else {
            break;
        }
    }
    // It ends one of several arguments.
    if words.kind(last) == T::Comma {
        last -= 1;
    }
    Some((first, last))
}

/// Whether a line that starts with this belongs to the one before.
fn goes_on(kind: T) -> bool {
    matches!(kind, T::Dot | T::QuestionDot | T::Else) || awaits_more(kind)
}

/// Whether a line that ends with this belongs to the one after.
fn awaits_more(kind: T) -> bool {
    matches!(
        kind,
        T::Eq
            | T::FatArrow
            | T::QuestionQuestion
            | T::AmpAmp
            | T::PipePipe
            | T::EqEq
            | T::NotEq
            | T::Plus
            | T::Minus
            | T::Star
            | T::Slash
    )
}

/// A part of a text whose lines all start as far to the left as possible.
fn without_indent(text: &str, from: usize, to: usize) -> String {
    let start = text[..from].rfind('\n').map_or(0, |at| at + 1);
    let indent = text[start..].len() - text[start..].trim_start_matches(' ').len();
    let quote = &text[from..to];
    let lines = quote.lines().map(|line| {
        let spaces = line.len() - line.trim_start_matches(' ').len();
        &line[spaces.min(indent)..]
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The programs that [`Library::example`] looks at first, with their paths.
#[cfg(test)]
pub(super) fn programs() -> &'static [(&'static str, &'static str)] {
    EXAMPLES
}
