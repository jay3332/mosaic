//! Which diagnostics are shown in the end, and in which order.

use mosaic_base::diagnostic::{Edit, Fix, Label};
use mosaic_base::{Diagnostic, FileId, FixStatus, Span};
use mosaic_syntax::ast;
use mosaic_syntax::token::TokenKind;

use crate::checker::Checker;
use crate::hash::{Map, Set};
use crate::text::{is_inside, list_of_names};

/// How many places one diagnostic points to, besides its own.
const MOST_PLACES: usize = 5;

/// Files with mistakes in how they are written, and what is known about those places.
#[derive(Clone, Default)]
pub(crate) struct Broken {
    /// The places of the mistakes.
    places: Map<FileId, Vec<Span>>,
    /// Where the word before each mistake ends, if it is in the same line. In `expect a.count  1`, what is wrong with
    /// `a.count` is what is missing after it.
    before: Vec<Span>,
    /// Items and statements of these files.
    units: Vec<Span>,
    /// Files in which an `import` has a mistake, so that names may be missing.
    imports: Set<FileId>,
    /// The first line of `extend` items, and the fields and cases of types. After a mistake there, nobody knows what has
    /// which members.
    heads: Vec<Span>,
    /// Services with their members. After a mistake between those, one may be missing.
    services: Vec<(Span, Vec<Span>)>,
    /// Where a name stands that is declared in one of these files, after the place of the declaration.
    uses: Vec<(Span, Span)>,
    /// Mistakes whose meaning is clear, with the texts that their fixes change.
    understood: Vec<Span>,
}

/// Whether the parser knew what was meant, so that the tree has everything that is written.
fn is_understood(mistake: &Diagnostic) -> bool {
    let mut status = mistake.fixes.iter().map(|fix| fix.status);
    status.any(|status| status == FixStatus::Certain)
}

impl Broken {
    /// Remembers mistakes that the parser found.
    pub fn note(&mut self, file: FileId, text: &str, diagnostics: &[Diagnostic]) {
        let errors = diagnostics.iter().filter(|d| d.is_error());
        let (understood, errors): (Vec<_>, Vec<_>) = errors.partition(|d| is_understood(d));
        for mistake in understood {
            let edits = mistake.fixes.iter().flat_map(|fix| &fix.edits);
            self.understood.push(mistake.span);
            self.understood.extend(edits.map(|edit| edit.span));
        }
        let places: Vec<Span> = errors.into_iter().map(|d| d.span).collect();
        self.before.extend(places.iter().filter_map(|place| {
            let before = &text[..place.start as usize];
            let end = before.trim_end_matches([' ', '\t']);
            let end_of_word = end.len() as u32;
            let is_word = end.len() < before.len() && !end.ends_with('\n');
            is_word.then(|| Span::new(file, end_of_word, end_of_word))
        }));
        if !places.is_empty() {
            self.places.insert(file, places);
        }
    }

    /// Remembers a statement or item, which is all that a mistake inside of it can confuse.
    pub fn unit(&mut self, span: Span) {
        if !self.places.is_empty() && self.places.contains_key(&span.file) {
            self.units.push(span);
        }
    }

    /// Remembers a call. If what it calls is confused, nobody knows what is wrong with the call.
    pub fn used(&mut self, declared: Span, at: Span) {
        if !self.places.is_empty() && self.places.contains_key(&declared.file) {
            self.uses.push((declared, at));
        }
    }

    /// Whether the parser found a mistake in a piece of code.
    pub fn is_inside(&self, code: Span) -> bool {
        let places = self.places.get(&code.file).into_iter().flatten();
        places
            .into_iter()
            .any(|p| code.start <= p.start && p.end <= code.end)
    }

    fn import(&mut self, span: Span) {
        let places = self.places.get(&span.file).into_iter().flatten();
        if places
            .into_iter()
            .any(|p| span.start <= p.start && p.start <= span.end)
        {
            self.imports.insert(span.file);
        }
    }

    /// Files in which a mistake hides a whole item, what it extends, or members.
    fn lost(&self) -> Set<FileId> {
        let around = |place: &Span, unit: &Span| {
            unit.file == place.file && unit.start <= place.start && place.start <= unit.end
        };
        let lost = self.places.iter().filter(|(_, places)| {
            places.iter().any(|place| {
                let is_between = |(service, members): &(Span, Vec<Span>)| {
                    around(place, service) && !members.iter().any(|m| around(place, m))
                };
                !self.units.iter().any(|unit| around(place, unit))
                    || self.heads.iter().any(|h| around(place, h))
                    || self.services.iter().any(is_between)
            })
        });
        lost.map(|(file, _)| *file).collect()
    }

    /// The innermost statement or item around each mistake.
    fn confused(&self) -> Vec<Span> {
        let places = self.places.values().flatten().chain(&self.before);
        // A mistake where one ends and the next one starts can belong to either of them.
        let around = places.flat_map(|place| {
            let innermost = |is_around: fn(u32, &Span) -> bool| {
                let units = self.units.iter();
                units
                    .filter(|unit| unit.file == place.file && is_around(place.start, unit))
                    .min_by_key(|unit| unit.len())
                    .copied()
            };
            let before = innermost(|at, unit| unit.start < at && at <= unit.end);
            let after = innermost(|at, unit| unit.start <= at && at < unit.end);
            before.into_iter().chain(after)
        });
        let mut confused: Vec<Span> = around.collect();
        let is_in = |declared: Span| confused.iter().any(|unit| is_inside(declared, *unit));
        let calls = self.uses.iter().filter(|(declared, _)| is_in(*declared));
        let calls: Vec<Span> = calls.map(|(_, at)| *at).collect();
        confused.extend(calls);
        confused
    }
}

impl<'a> Checker<'a> {
    /// Takes what the parser found.
    pub fn take_syntax(&mut self, files: &[FileId]) {
        for file in files.iter().copied() {
            let parsed = self.parsed(file);
            let text = &self.project.sources().file(file).text;
            self.broken.note(file, text, &parsed.diagnostics);
            for item in &parsed.module.items {
                self.broken.unit(item.span);
                self.broken_members(item);
                if let ast::ItemKind::Import(_) = &item.kind {
                    self.broken.import(item.span);
                }
            }
        }
    }

    /// Functions in a block of an item are apart from each other too.
    fn broken_members(&mut self, item: &'a ast::Item) {
        let members = match &item.kind {
            ast::ItemKind::Extend(of) => &of.members,
            ast::ItemKind::Struct(of) => &of.members,
            ast::ItemKind::Enum(of) => &of.members,
            ast::ItemKind::Trait(declared) => {
                for func in declared.funcs() {
                    self.broken.unit(func.span);
                }
                return;
            }
            ast::ItemKind::Service(of) => {
                let members = of.members.iter().map(|member| member.span).collect();
                self.broken.services.push((item.span, members));
                return;
            }
            _ => return,
        };
        if self.broken.places.contains_key(&item.span.file) {
            let end = members.first().map_or(item.span.end, |m| match m {
                ast::TypeMember::Func(func) => func.span.start,
                ast::TypeMember::Const { decl: of, .. } => of.name.span.start,
                ast::TypeMember::Computed { name, .. } | ast::TypeMember::Type { name, .. } => {
                    name.span.start
                }
            });
            self.broken
                .heads
                .push(Span::new(item.span.file, item.span.start, end));
        }
        for member in members {
            if let ast::TypeMember::Func(func) = member {
                self.broken.unit(func.span);
            }
        }
    }

    /// Files that may miss an item because of a mistake in how it is written, and files that import from them.
    fn without_items(&self) -> Set<FileId> {
        let mut lost = self.broken.lost();
        let paths = self.modules.iter().filter(|m| lost.contains(&m.file));
        let paths: Vec<&str> = paths.map(|m| m.path.as_str()).collect();
        if paths.is_empty() {
            return lost;
        }
        for module in &self.modules {
            let mut imports = module.ast.items.iter().filter_map(|item| match &item.kind {
                ast::ItemKind::Import(_) => {
                    self.text(item.span).trim_start().strip_prefix("import")
                }
                _ => None,
            });
            if imports.any(|i| paths.iter().any(|path| i.trim_start().starts_with(path))) {
                lost.insert(module.file);
            }
        }
        lost
    }

    /// Files with code that isn't checked, or can't be read. A name may well be used there.
    pub fn partly_checked(&self) -> Set<FileId> {
        let modules = self.partial.iter();
        modules.map(|m| self.modules[*m].file).collect()
    }

    /// Leaves out what only follows from something else, adds what the parser found, and sorts by place.
    pub fn finish_diagnostics(&mut self) {
        let changes = self.changes_in_local_functions();
        let confused = self.broken.confused();
        let partial = self.partly_checked();
        let lost = self.without_items();
        // What is wrong itself, or what a mistake is about, isn't unused as well.
        let wrong: Set<(FileId, u32)> = self
            .diagnostics
            .iter()
            .filter(|d| d.is_error())
            .flat_map(|d| d.labels.iter().map(|label| label.span).chain([d.span]))
            .map(|at| (at.file, at.start))
            .collect();
        // Nor is what stands in code that nothing gets to.
        let dead = self
            .diagnostics
            .iter()
            .filter(|d| d.code == "match.unreachable");
        let dead = dead.flat_map(|d| d.fixes.iter().flat_map(|fix| &fix.edits));
        let dead: Vec<Span> = dead.map(|edit| edit.span).collect();
        self.diagnostics.retain(|d| {
            let at = d.span;
            let follows = confused
                .iter()
                .any(|c| c.file == at.file && c.start <= at.start && at.end <= c.end);
            // The text next to a fix is read in another way when the fix is there.
            let follows = follows
                || self
                    .broken
                    .understood
                    .iter()
                    .any(|of| of.file == at.file && of.start <= at.end && at.start <= of.end);
            let in_broken = self.broken.places.contains_key(&at.file);
            let may_be_lost = matches!(
                d.code,
                "name.unknown" | "type.unknown_member" | "import.unknown_item" | "component.root"
            ) && lost.contains(&at.file);
            let missing_import = d.code == "name.unknown" && self.broken.imports.contains(&at.file);
            let is_moot = is_unused(d)
                && (partial.contains(&at.file)
                    || wrong.contains(&(at.file, at.start))
                    || dead.iter().any(|dead| is_inside(at, *dead)));
            !(follows || missing_import || may_be_lost || in_broken && !d.is_error() || is_moot)
        });
        let sources = &self.project.sources;
        for diagnostic in &mut self.diagnostics {
            with_articles(diagnostic);
            for fix in &mut diagnostic.fixes {
                in_braces(fix, |file| &sources.file(file).text);
            }
        }
        for file in self.project.files() {
            let parsed = self.parsed(file);
            for diagnostic in &parsed.diagnostics {
                let own = changes.iter().filter(|(func, _)| {
                    diagnostic.code == "syntax.local_function"
                        && (func.file, func.start) == (diagnostic.span.file, diagnostic.span.start)
                });
                let own: Vec<&Label> = own.map(|(_, variable)| variable).collect();
                self.diagnostics.push(match &own[..] {
                    [] => diagnostic.clone(),
                    own => local_function_with(diagnostic.span, own),
                });
            }
        }
        self.allow_warnings();
        // What is allowed with a reason isn't raised to an error.
        self.raise_for_standards();
        self.diagnostics
            .sort_by_key(|d| (d.span.file, d.span.start, d.span.end, d.code));
        self.diagnostics
            .dedup_by(|a, b| a.code == b.code && a.span == b.span && a.message == b.message);
        self.once_for_each_fix();
        self.rename_uses();
    }

    /// The variables that functions inside of functions try to change, each with the place of the function: a label at the
    /// declaration, with the name. The parser has reported these functions, so nothing else is said.
    fn changes_in_local_functions(&mut self) -> Vec<(Span, Label)> {
        let mut found: Vec<(Span, Label)> = Vec::new();
        self.diagnostics.retain_mut(|d| {
            if d.code != "lambda.captured" || d.labels.len() < 2 {
                return true;
            }
            let func = d.labels.remove(1);
            let variable = Label {
                span: d.labels[0].span,
                message: func.message,
            };
            let entry = (func.span, variable);
            if !found.contains(&entry) {
                found.push(entry);
            }
            false
        });
        self.diagnostics.retain(|d| {
            d.code != "lambda.stale" || !found.iter().any(|(func, _)| is_inside(d.span, *func))
        });
        found
    }

    /// Two errors that the same change repairs are one mistake, such as a `let` that is assigned twice. The first one shows
    /// the places of the others. Those in other files stay, because whoever reads a file wants to see what is wrong with it.
    fn once_for_each_fix(&mut self) {
        let mut firsts: Map<(FileId, Span, String), usize> = Map::default();
        let mut kept: Vec<Diagnostic> = Vec::with_capacity(self.diagnostics.len());
        for diagnostic in self.diagnostics.drain(..) {
            let edit = match diagnostic.fixes.first().map(|fix| &fix.edits[..]) {
                Some([edit]) if diagnostic.is_error() => {
                    (diagnostic.span.file, edit.span, edit.text.clone())
                }
                _ => {
                    kept.push(diagnostic);
                    continue;
                }
            };
            let Some(first) = firsts.get(&edit) else {
                firsts.insert(edit, kept.len());
                kept.push(diagnostic);
                continue;
            };
            let first = &mut kept[*first];
            if first.labels.len() >= MOST_PLACES || first.span == diagnostic.span {
                continue;
            }
            first.labels.push(Label {
                span: diagnostic.span,
                message: match first.message == diagnostic.message {
                    true => "the same here".to_owned(),
                    false => diagnostic.message,
                },
            });
        }
        self.diagnostics = kept;
    }

    /// Another name for a definition is written at all of its uses too.
    fn rename_uses(&mut self) {
        for diagnostic in &mut self.diagnostics {
            if !matches!(diagnostic.code, "name.reserved" | "name.not_a_value") {
                continue;
            }
            for fix in &mut diagnostic.fixes {
                let Some((at, new)) = fix.edits.first().map(|e| (e.span, e.text.clone())) else {
                    continue;
                };
                let mut definitions = self.index.definitions.iter_enumerated();
                let Some((def, _)) = definitions.find(|(_, d)| d.span == at) else {
                    continue;
                };
                let uses = self
                    .index
                    .references
                    .iter()
                    .filter(|(span, to)| *to == def && *span != at);
                fix.edits.extend(uses.map(|(span, _)| Edit {
                    span: *span,
                    text: new.clone(),
                }));
            }
        }
    }
}

/// Whether something only says that nothing uses a name.
pub(crate) fn is_unused(d: &Diagnostic) -> bool {
    matches!(d.code, "import.unused" | "name.unused" | "needs.unused")
}

/// What is said about a function inside of a function that changes these variables: as a value, it can't.
fn local_function_with(span: Span, variables: &[&Label]) -> Diagnostic {
    let names = list_of_names(variables.iter().map(|variable| &variable.message));
    let first = &variables[0].message;
    let them = if variables.len() == 1 { "it" } else { "them" };
    let how = match first.as_str() {
        "self" => "a `mutating func` beside this one can change it".to_owned(),
        _ => format!(
            "a function outside can change {them}: with a parameter `mutating {first}: …` and `&{first}` in the call, or as a `mutating func` of a struct that has {them} as {}",
            if variables.len() == 1 {
                "a field"
            } else {
                "fields"
            }
        ),
    };
    let mut diagnostic = Diagnostic::error(
        "syntax.local_function",
        span,
        format!("a function inside a function is a value with its own copy of {names}, so it can't change {them}"),
    )
    .note(how);
    for variable in variables {
        let what = match variable.message.as_str() {
            "self" => "`self` belongs to this function",
            _ => "the variable is outside of the function",
        };
        diagnostic = diagnostic.label(variable.span, what);
    }
    diagnostic
}

/// Directly behind the `$` of a text only one name counts: `$self.name` is `$self`, and then `.name`. So what a fix makes of
/// such a name stands in `{ }`, as in `${self.name}`.
fn in_braces<'t>(fix: &mut Fix, text_of: impl Fn(FileId) -> &'t str) {
    let mut names: Vec<Span> = Vec::new();
    for edit in &fix.edits {
        if let Some(name) = name_in_text(text_of(edit.span.file), edit)
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    for name in names {
        let text = text_of(name.file);
        let is_own = |edit: &Edit| name_in_text(text_of(edit.span.file), edit) == Some(name);
        let (mut own, others): (Vec<Edit>, Vec<Edit>) =
            std::mem::take(&mut fix.edits).into_iter().partition(is_own);
        fix.edits = others;
        own.sort_by_key(|edit| edit.span.start);
        let mut new = String::new();
        let mut at = name.start;
        for edit in &own {
            new += &text[at as usize..edit.span.start as usize];
            new += &edit.text;
            at = edit.span.end;
        }
        new += &text[at as usize..name.end as usize];
        if new.is_empty() || new.starts_with('{') || is_plain_name(&new) {
            fix.edits.append(&mut own);
        } else {
            let text = format!("{{{new}}}");
            fix.edits.push(Edit { span: name, text });
        }
    }
}

fn is_in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether a text is a name that can stand behind a `$` without `{ }`.
fn is_plain_name(text: &str) -> bool {
    text.chars().all(is_in_name)
        && !text.starts_with(char::is_numeric)
        && TokenKind::of_word(text).is_name()
}

/// The name directly behind the `$` of a text that an edit changes, or adds something to.
fn name_in_text(text: &str, edit: &Edit) -> Option<Span> {
    let (start, end) = (edit.span.start as usize, edit.span.end as usize);
    let before = text.get(..start)?.trim_end_matches(is_in_name);
    if !before.ends_with('$') {
        return None;
    }
    let after = text.get(end..)?.trim_start_matches(is_in_name);
    let (start, end) = (before.len(), text.len() - after.len());
    let name = Span::new(edit.span.file, start as u32, end as u32);
    let is_name = start < end && text[start..end].chars().all(is_in_name);
    // What is added after the name belongs to it only if it goes on there.
    let is_more = edit.text.starts_with(['.', '(', ')', '[', '?', ' ']);
    (is_name && (edit.span.start < name.end || is_more)).then_some(name)
}

/// Writes "an" before types and names that need it, which are put into messages in many places.
fn with_articles(diagnostic: &mut Diagnostic) {
    let vowel = |text: &str| text.starts_with(['a', 'e', 'i', 'o', 'A', 'E', 'I', 'O']);
    let correct = |text: &mut String| {
        let mut from = 0;
        while let Some(at) = text[from..].find("a `") {
            let at = from + at;
            from = at + 3;
            let starts_word = text[..at]
                .chars()
                .next_back()
                .is_none_or(|c| c == ' ' || c == '(');
            if starts_word && vowel(&text[from..]) {
                text.insert(at + 1, 'n');
                from += 1;
            }
        }
    };
    correct(&mut diagnostic.message);
    diagnostic
        .labels
        .iter_mut()
        .for_each(|label| correct(&mut label.message));
    diagnostic.notes.iter_mut().for_each(correct);
    diagnostic
        .fixes
        .iter_mut()
        .for_each(|fix| correct(&mut fix.title));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text after a fix with these edits, each from the first byte to the second one.
    fn after(text: &str, edits: &[(usize, usize, &str)]) -> String {
        let edit = |(start, end, text): &(usize, usize, &str)| Edit {
            span: Span::new(FileId(0), *start as u32, *end as u32),
            text: (*text).to_owned(),
        };
        let mut fix = Fix {
            title: String::new(),
            edits: edits.iter().map(edit).collect(),
            status: FixStatus::Certain,
        };
        in_braces(&mut fix, |_| text);
        fix.edits
            .sort_by_key(|edit| std::cmp::Reverse(edit.span.start));
        let mut text = text.to_owned();
        for edit in fix.edits {
            text.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
        }
        text
    }

    #[test]
    fn more_than_a_name_stands_in_braces() {
        assert_eq!(
            after("\"half: $half\"", &[(8, 8, "self.")]),
            "\"half: ${self.half}\""
        );
        assert_eq!(
            after("\"$width px\"", &[(2, 7, "self.width")]),
            "\"${self.width} px\""
        );
        assert_eq!(after("\"$a$b\"", &[(3, 3, ".name")]), "\"${a.name}$b\"");
        assert_eq!(after("\"$a\"", &[(2, 2, "f("), (3, 3, ")")]), "\"${f(a)}\"");
        assert_eq!(after("\"$yes\"", &[(2, 5, "true")]), "\"${true}\"");
        assert_eq!(after("\"$zero\"", &[(2, 6, "0")]), "\"${0}\"");
        assert_eq!(after("\"$a\"", &[(2, 3, "{a.name}")]), "\"${a.name}\"");
    }

    #[test]
    fn a_name_stays_without_braces() {
        assert_eq!(after("\"$dya\"", &[(2, 5, "day")]), "\"$day\"");
        assert_eq!(after("\"${half}\"", &[(3, 3, "self.")]), "\"${self.half}\"");
        assert_eq!(after("\"$a$HOME\"", &[(3, 3, "\\")]), "\"$a\\$HOME\"");
        assert_eq!(after("a + half", &[(4, 4, "self.")]), "a + self.half");
    }

    #[test]
    fn articles_fit_the_word_after_them() {
        let span = Span::new(FileId(0), 0, 0);
        let mut diagnostic =
            Diagnostic::error("type.mismatch", span, "a `int`, a `px` and data `is`")
                .note("this is a `uint8` or a `Any`");
        with_articles(&mut diagnostic);
        assert_eq!(diagnostic.message, "an `int`, a `px` and data `is`");
        assert_eq!(diagnostic.notes, ["this is a `uint8` or an `Any`"]);
    }
}
