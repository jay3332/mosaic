//! The list of texts that translators get, and warnings about those that they can't translate well.

use mosaic_base::{Diagnostic, FileId, FixStatus, Span};
use mosaic_locale::files::{Message, Number, Part, Texts, Used};
use mosaic_syntax::ast::{self, ItemKind, TypeKind};

use super::NAME;
use super::flow::{Flow, Found, Hole, Piece, Role};
use crate::checker::Checker;
use crate::decl::{ModuleId, Source};
use crate::hash::Map;

/// As many places are shown in one message.
const PLACES: usize = 3;

impl<'c, 'a> Flow<'c, 'a> {
    /// All texts, in the order of the program.
    pub fn texts(&self) -> Texts {
        let modules = self.c.modules.iter_enumerated();
        let files: Map<FileId, ModuleId> = modules.map(|(id, m)| (m.file, id)).collect();
        let root = self.c.project.root();
        let mut found: Vec<(ModuleId, Span, &Found)> = Vec::with_capacity(self.found.len());
        for (at, text) in &self.found {
            if let Some(module) = files.get(&at.file) {
                found.push((*module, *at, text));
            }
        }
        found.sort_unstable_by_key(|(module, at, _)| (*module, at.start, at.end));
        let mut list = Vec::with_capacity(found.len());
        for (module, at, found) in found {
            let text = self.message(&found.parts);
            if !text.has_letters() {
                continue;
            }
            let module = &self.c.modules[module];
            let numbers = found.parts.iter().filter_map(|part| match part {
                Piece::Hole {
                    at,
                    kind: Hole::Number(shown),
                    ..
                } => Some(Number {
                    hole: self.hole_at(*at),
                    shown: *shown,
                }),
                _ => None,
            });
            let mut numbers: Vec<Number> = numbers.collect();
            // One number can stand in a text twice.
            let mut seen = Vec::new();
            numbers.retain(|number| {
                let is_new = !seen.contains(&number.hole);
                seen.push(number.hole.clone());
                is_new
            });
            list.push(Used {
                numbers,
                scope: scope(module.ast, at),
                at,
                cases: found.cases.as_deref().unwrap_or_default().to_vec(),
                role: self.role(found),
                is_own: Some(module.package) == root,
                text,
            });
        }
        Texts::new(list)
    }

    fn hole_at(&self, at: Span) -> mosaic_locale::files::Hole {
        mosaic_locale::files::Hole::new(self.c.text(at))
    }

    fn message(&self, parts: &[Piece]) -> Message {
        Message::new(parts.iter().map(|part| match *part {
            Piece::Text(text) => Part::Text(text.to_owned()),
            Piece::Hole { at, .. } => Part::Hole(self.hole_at(at)),
            Piece::Open(mark) => Part::Open(mark),
            Piece::Close(mark) => Part::Close(mark),
        }))
    }

    /// What a text is for, as translators read it: `title of Card`.
    fn role(&self, found: &Found) -> String {
        let of = |what: &str| match found.inside.last() {
            Some(name) if what == "text" => name.to_string(),
            Some(name) => format!("{what} of {name}"),
            None => what.to_owned(),
        };
        match &found.role {
            Role::Nothing | Role::Hole(_) => found
                .inside
                .last()
                .map_or_else(String::new, ToString::to_string),
            Role::Property(comp, cell) => {
                let comp = &self.program.comps[*comp];
                format!("{} of {}", comp.cells[*cell].name, comp.name)
            }
            Role::Attr(prop) => of(prop.name()),
            Role::Title(what) => (*what).to_owned(),
        }
    }

    /// Warnings about the texts of the program itself.
    pub fn warnings(&self) -> Vec<Diagnostic> {
        let own: Vec<FileId> = {
            let root = self.c.project.root();
            let modules = self.c.modules.iter();
            let own = modules.filter(|m| Some(m.package) == root);
            own.map(|m| m.file).collect()
        };
        let mut warnings = Vec::new();
        self.plain(&own, &mut warnings);
        self.in_pieces(&own, &mut warnings);
        for (at, found) in &self.found {
            if own.contains(&at.file) {
                self.numbers(*at, found, &mut warnings);
            }
        }
        warnings.sort_by_key(|warning| (warning.span.file, warning.span.start, warning.code));
        warnings
    }

    /// Texts that are shown, but go through a `string` on their way.
    fn plain(&self, own: &[FileId], warnings: &mut Vec<Diagnostic>) {
        let shown = self.shown();
        for (place, literals) in &self.plain {
            if !own.contains(&place.file) || !shown.contains(place) {
                continue;
            }
            let mut literals = literals.clone();
            literals.sort_unstable_by_key(|at| (at.file, at.start));
            let name = self.c.text(*place);
            let mut warning = Diagnostic::warning(
                "language.plain",
                literals[0],
                "this text is shown, but it isn't translated",
            );
            for other in literals[1..].iter().take(PLACES - 1) {
                warning = warning.label(*other, "this one too");
            }
            let result = self.result_at(*place);
            let has = if result.is_some() { "gives" } else { "is" };
            if let Some((old, at, new)) = self.with_words(*place, result) {
                warning = warning.label(*place, format!("`{name}` {has} a `{old}`"));
                let better = old.replace("string", NAME);
                let title = match result {
                    Some(_) => format!("let `{name}` give a `{better}`"),
                    None => format!("make `{name}` a `{better}`"),
                };
                warning = warning.fix(FixStatus::Likely, title, at, new);
            } else {
                warning = warning.label(*place, format!("it goes through `{name}`"));
            }
            warnings
                .push(warning.note("write `raw` before a text that is the same in every language"));
        }
    }

    /// The type of the result of the function with this name.
    fn result_at(&self, name: Span) -> Option<&'a ast::Type> {
        let mut funcs = self.c.funcs.iter();
        funcs.find_map(|f| match f.source {
            Source::Func(ast) if ast.name.span == name => ast.ret.as_ref(),
            _ => None,
        })
    }

    /// The type of a name, if it has only one `string`, with the edit that makes it `Words`.
    fn with_words(&self, name: Span, result: Option<&ast::Type>) -> Option<(String, Span, String)> {
        if let Some(ty) = result.or_else(|| self.type_of_name(name)) {
            let mut found = Vec::new();
            strings(ty, &mut found);
            let [at] = found[..] else {
                return None;
            };
            return Some((self.c.text(ty.span).to_owned(), at, NAME.to_owned()));
        }
        let ty = self.c.show(*self.types.get(&name)?);
        let is_one = ty.matches("string").count() == 1;
        let new = format!(": {}", ty.replace("string", NAME));
        is_one.then(|| (ty, name.at_end(), new))
    }

    fn in_pieces(&self, own: &[FileId], warnings: &mut Vec<Diagnostic>) {
        let mut all: Map<Span, Vec<Span>> = Map::default();
        for (at, literals) in self.pieces.iter().chain(&self.changing) {
            all.insert(*at, literals.clone());
        }
        for (at, found) in &self.found {
            if let Role::Hole(of) = found.role
                && self.message(&found.parts).has_letters()
                && let Some(outer) = self.found.get(&of)
                && outer.is_sentence
            {
                all.entry(of).or_default().push(*at);
            }
        }
        for (at, mut literals) in all {
            if !own.contains(&at.file) {
                continue;
            }
            literals.sort_unstable_by_key(|at| at.start);
            let mut warning = Diagnostic::warning(
                "language.pieces",
                at,
                "this text is made of pieces, and other languages order them differently",
            );
            for literal in literals.iter().take(PLACES) {
                warning = warning.label(*literal, "a piece");
            }
            let note = if self.pieces.contains_key(&at) {
                let one = with_holes(self.c.text(at));
                let one = one.unwrap_or_else(|| "\"Delete $name\"".to_owned());
                format!("write one text with holes: `{one}`")
            } else if self.changing.contains_key(&at) {
                "write a whole `Text` for each case, whose parts are always there".to_owned()
            } else {
                "write each text in one piece, and choose between them outside of it".to_owned()
            };
            warnings.push(warning.note(note));
        }
    }

    /// Numbers and dates as machines write them.
    fn numbers(&self, at: Span, found: &Found, warnings: &mut Vec<Diagnostic>) {
        for part in &found.parts {
            let Piece::Hole {
                code: Some(e),
                kind: Hole::Plain,
                ..
            } = part
            else {
                continue;
            };
            let code = self.c.text(e.span);
            let mut warning = Diagnostic::warning(
                "language.number",
                e.span,
                format!("`{code}` is the same in every language here"),
            )
            .label(at, "this text is translated");
            // `$name` needs braces then.
            let file = &self.c.project.sources.file(e.span.file).text;
            let before = &file[..e.span.start as usize];
            let is_simple = matches!(
                e.kind,
                ast::ExprKind::Name(_)
                    | ast::ExprKind::Member { .. }
                    | ast::ExprKind::Call(..)
                    | ast::ExprKind::Paren(_)
            );
            let code = if is_simple {
                format!("{code}.text()")
            } else {
                format!("({code}).text()")
            };
            let new = if before.ends_with('$') {
                format!("{{{code}}}")
            } else {
                code.clone()
            };
            warning = warning.fix(
                FixStatus::Likely,
                format!("write it as people do, with `{code}`"),
                e.span,
                new,
            );
            warnings.push(warning);
        }
    }
}

/// The places of `string` in a type.
fn strings(ty: &ast::Type, found: &mut Vec<Span>) {
    match &ty.kind {
        TypeKind::Error => {}
        TypeKind::Optional(inner) => strings(inner, found),
        TypeKind::Fixed(of) => strings(&of.item, found),
        TypeKind::Tuple(parts) => parts.iter().for_each(|part| strings(part, found)),
        TypeKind::Func { params, ret, .. } => {
            params.iter().for_each(|part| strings(part, found));
            strings(ret, found);
        }
        TypeKind::Given(_, ty) => strings(ty, found),
        TypeKind::Asked(_, bounds) => bounds.iter().for_each(|part| strings(part, found)),
        TypeKind::Named(path, args) => {
            if let [name] = path.parts[..]
                && name.name == "string"
            {
                found.push(name.span);
            }
            args.iter().for_each(|part| strings(part, found));
        }
    }
}

/// The declaration that a place is in, by which translations can tell texts apart.
fn scope(module: &ast::Module, at: Span) -> Option<String> {
    let after = module
        .items
        .partition_point(|item| item.span.start <= at.start);
    let item = module.items[..after].last()?;
    if at.end > item.span.end {
        return None;
    }
    let name = match &item.kind {
        ItemKind::Const(ast) => ast.name,
        ItemKind::Func(ast) => ast.name,
        ItemKind::Struct(ast) => ast.name,
        ItemKind::Enum(ast) => ast.name,
        ItemKind::Alias(ast) => ast.name,
        ItemKind::Trait(ast) => ast.name,
        ItemKind::Extend(ast) => match &ast.ty.kind {
            TypeKind::Named(path, _) => *path.parts.last()?,
            _ => return None,
        },
        ItemKind::Component(ast) => ast.name,
        ItemKind::Template(ast) => ast.name,
        ItemKind::Theme(ast) => ast.name,
        ItemKind::Context(ast) => ast.name,
        ItemKind::Service(ast) => ast.name,
        ItemKind::Layout(ast) | ItemKind::Draw(ast) => ast.name,
        ItemKind::Gesture(ast) => ast.name,
        ItemKind::Platform(ast) => ast.name,
        ItemKind::App(ast) => ast.name,
        ItemKind::Import(_)
        | ItemKind::IntrinsicType(..)
        | ItemKind::Extern(_)
        | ItemKind::Kernel(_)
        | ItemKind::Test(_)
        | ItemKind::Explore(_) => return None,
    };
    Some(name.name.to_string())
}

impl Checker<'_> {
    /// Finds everything in the program that people read.
    pub(super) fn find_texts(&self) -> (Texts, Vec<Diagnostic>) {
        let no_locals = mosaic_base::IndexVec::new();
        let flow = Flow::of(self, &no_locals);
        (flow.texts(), flow.warnings())
    }
}

/// `"Delete " + name` as one text, `"Delete $name"`, if it is as simple as that.
fn with_holes(code: &str) -> Option<String> {
    let mut one = String::from("\"");
    let mut after_name = false;
    for piece in code.split(" + ") {
        let piece = piece.trim();
        let is_name = piece.starts_with(|c: char| c.is_ascii_alphabetic())
            && (piece.chars()).all(|c| c.is_ascii_alphanumeric() || c == '_');
        if let Some(text) = piece.strip_prefix('"').and_then(|p| p.strip_suffix('"')) {
            // A quote in it can belong to code in a hole, in which the ` + ` stood.
            if text.contains('"') {
                return None;
            }
            // It would go on with the name, or ask for a member of it.
            if after_name && text.starts_with(|c: char| c.is_alphanumeric() || "_.([".contains(c)) {
                return None;
            }
            one += text;
        } else if is_name {
            one += &format!("${piece}");
        } else {
            return None;
        }
        after_name = is_name;
    }
    Some(one + "\"")
}
