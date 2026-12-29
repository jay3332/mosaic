//! What a name can mean that nothing here has: what the other modules of the package, its dependencies and the library export under it, as
//! far as it can stand there.

use mosaic_base::{Span, Symbol};
use mosaic_syntax::ast::ItemKind;
use mosaic_syntax::token::TokenKind as T;

use crate::checker::Checker;
use crate::decl::{Def, Inside, ModuleId, TypeDef};
use crate::library::{Home, homes};
use crate::types::Wanted;

/// A module that exports what is looked for.
pub(crate) struct Exported {
    /// As it is written in an import.
    pub path: String,
    pub module: Inside,
    pub def: Def,
    pub origin: Origin,
}

/// Where a module belongs. What is nearer is meant more often.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Origin {
    Package,
    Dependency,
    Library,
}

/// What stands behind a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Next {
    /// `(` or a block
    Call,
    Dot,
    Other,
}

impl Checker<'_> {
    /// Other modules that have a name: those that export it, and one of the package that keeps it for itself.
    pub fn elsewhere(
        &self,
        name: Symbol,
        from: ModuleId,
        wanted: Wanted,
    ) -> (Vec<Exported>, Option<(String, Span)>) {
        let package = self.modules[from].package;
        let mut found = Vec::new();
        let mut hidden = None;
        for (id, module) in self.modules.iter_enumerated() {
            if id == from || module.is_std {
                continue;
            }
            let Some(entry) = module.names.get(&name) else {
                continue;
            };
            if entry.import.is_some() || !wanted.accepts(entry.def) {
                continue;
            }
            let Some(path) = self.path_from(id, from) else {
                continue;
            };
            if entry.exported {
                found.push(Exported {
                    path,
                    module: Inside::Module(id),
                    def: entry.def,
                    origin: match module.package == package {
                        true => Origin::Package,
                        false => Origin::Dependency,
                    },
                });
            } else if module.package == package {
                hidden = Some((path, entry.span));
            }
        }
        found.extend(self.in_library(name).filter(|e| wanted.accepts(e.def)));
        found.sort_by(|a, b| (a.origin, &a.path).cmp(&(b.origin, &b.path)));
        (found, hidden)
    }

    /// The public modules of the library that export a name.
    fn in_library(&self, name: Symbol) -> impl Iterator<Item = Exported> {
        // `cli.parse` and `cli.show` are written with the name of the service, so nobody means them with `parse` or `show` alone.
        let is_meant_alone =
            move |module: &str| module != "cli" || !matches!(name.as_str(), "parse" | "show");
        homes(name.as_str()).into_iter().filter_map(move |home| {
            let Home::Module(module) = home else {
                return None;
            };
            if !is_meant_alone(module) {
                return None;
            }
            let module = Inside::Public(self.public_called(module)?);
            Some(Exported {
                path: self.path_of(module),
                module,
                def: self.item_in(module, name)?.def,
                origin: Origin::Library,
            })
        })
    }

    /// Those of the modules that have something which can stand at the place of a name, and takes the labels of the call there.
    pub fn fitting(&self, found: &mut Vec<Exported>, name: Span, wanted: Wanted) {
        let next = self.next_of(name);
        let labels = match next {
            Next::Call => self.labels_of_call(name),
            _ => Vec::new(),
        };
        let place = |e: &Exported| {
            let place = self.rank_of(e.def, wanted, next)?;
            self.takes(e.def, &labels).then_some(place)
        };
        let best = found.iter().filter_map(place).min();
        found.retain(|e| place(e).is_some_and(|place| Some(place) == best));
    }

    /// How well something can stand at a place, where 0 is best. `None` if it can't.
    fn rank_of(&self, def: Def, wanted: Wanted, next: Next) -> Option<u8> {
        let kind = match def {
            Def::Other(id) => Some(&self.others[id]),
            _ => None,
        };
        let is_view = kind.is_some_and(|other| other.is_view());
        let is_theme = kind.is_some_and(|other| matches!(other.item.kind, ItemKind::Theme(_)));
        let is = |fits: bool, place: u8| fits.then_some(place);
        match wanted {
            Wanted::Type => is(matches!(def, Def::Type(_)), 0),
            Wanted::Trait => is(matches!(def, Def::Trait(_)), 0),
            Wanted::Need => is(matches!(def, Def::Service(_) | Def::Context(_)), 0),
            Wanted::View => is(is_view || matches!(def, Def::Func(_)), 0),
            Wanted::Theme => is(is_theme, 0),
            Wanted::Used => {
                let is_template = |other: &&crate::decl::Other| {
                    matches!(
                        other.item.kind,
                        ItemKind::Template(_) | ItemKind::Gesture(_)
                    )
                };
                is(kind.filter(is_template).is_some(), 0)
            }
            Wanted::Value => match (next, def) {
                (Next::Call, Def::Type(of)) => is(!matches!(of, TypeDef::Enum(_)), 0),
                (Next::Call, Def::Func(_)) => Some(0),
                (Next::Call, Def::Other(id)) if self.others[id].is_service() => Some(0),
                // It makes a view, which can stand anywhere, but seldom does.
                (Next::Call, _) => is(is_view, 1),
                (Next::Dot, Def::Type(_) | Def::Module(_) | Def::Public(_)) => Some(0),
                (Next::Dot, Def::Const(_) | Def::Service(_) | Def::Context(_)) => Some(0),
                // `Night.dark`
                (Next::Dot | Next::Other, _) if is_theme => Some(0),
                // `Button.Event`
                (Next::Dot, _) => is(is_view, 1),
                (Next::Other, Def::Const(_) | Def::Service(_) | Def::Context(_)) => Some(0),
                (Next::Other, Def::Func(_)) => Some(0),
                _ => None,
            },
        }
    }

    /// Whether `(` or a block stands behind a name.
    pub fn stands_in_call(&self, name: Span) -> bool {
        self.next_of(name) == Next::Call
    }

    fn next_of(&self, name: Span) -> Next {
        let text = &self.project.sources.file(name.file).text;
        let after = &text[name.end as usize..];
        if after.starts_with('.') {
            Next::Dot
        } else if after.starts_with(['(', '{', '<']) || after.starts_with(" {") {
            Next::Call
        } else {
            Next::Other
        }
    }

    /// The labels of the arguments behind a name: `width` in `Stroke(width: 2px)`.
    fn labels_of_call(&self, name: Span) -> Vec<Symbol> {
        let tokens = &self.project.parsed(name.file).tokens;
        let first = tokens.partition_point(|token| token.span.start < name.end);
        let mut labels = Vec::new();
        let mut depth = 0usize;
        for (i, token) in tokens.iter().enumerate().skip(first) {
            match token.kind {
                // Its type arguments stand before the parentheses.
                T::LParen | T::LBrace | T::LBracket | T::StrOpen => depth += 1,
                T::RParen | T::RBrace | T::RBracket | T::StrClose if depth <= 1 => break,
                T::RParen | T::RBrace | T::RBracket | T::StrClose => depth -= 1,
                T::Eof => break,
                T::Colon if depth == 1 => {
                    let is_first = |before: T| matches!(before, T::LParen | T::Comma);
                    let label = &tokens[i - 1];
                    let begins = tokens[i - 2].kind;
                    if label.kind.is_word() && (is_first(begins) || label.newline_before) {
                        labels.push(Symbol::new(self.text(label.span)));
                    }
                }
                _ if depth == 0 && token.newline_before => break,
                _ => {}
            }
        }
        labels
    }

    /// Whether a call of something can have all of these labels.
    fn takes(&self, def: Def, labels: &[Symbol]) -> bool {
        let has = |label: &Symbol| match def {
            Def::Type(TypeDef::Struct(id)) => {
                let fields = &self.structs[id].ast.fields;
                fields.iter().any(|field| field.name.name == *label)
            }
            Def::Func(id) => {
                let ast = self.funcs[id].source.func();
                ast.is_none_or(|ast| ast.params.iter().any(|param| param.name.name == *label))
            }
            Def::Other(id) => self.view_sig(id).is_none_or(|sig| {
                sig.prop(*label).is_some() || self.every_of(&sig).prop(*label).is_some()
            }),
            _ => true,
        };
        labels.iter().all(has)
    }
}
