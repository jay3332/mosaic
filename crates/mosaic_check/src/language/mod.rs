//! Which texts of a program people read, and what is said about them.
//!
//! `Words` is a second name of `string`, so checking a program needs to know nothing about it. Only if the program has translations or says in
//! which language it is written, three things are kept meanwhile ([`Notes`]): where types are written, the parts of strings, and what stands
//! after `raw`. When everything has its type, [`flow`] follows each value to the place where it goes. A string whose place is a `Words` is
//! one that people read. [`texts`] lists them and finds the ones that are shown without being a `Words`, and [`files`] compares them with
//! the translations. At last [`speak`] puts the translations into the program: each text becomes a `match` over the language.

mod by;
mod calls;
mod choice;
mod files;
mod flow;
mod mark;
mod marked;
mod numbers;
mod reached;
mod speak;
mod stmts;
mod strings;
mod tag;
mod texts;
mod titles;
mod views;

use mosaic_base::{Ask, Span};
use mosaic_ir::Code;
use mosaic_syntax::ast::{self, StrPart};

use crate::decl::{ModuleId, TypeParams};
use crate::hash::Map;
use crate::project::Project;
use mark::{WrittenType, beginning};
use titles::Title;

/// What a text belongs to that systems show before the program runs.
#[derive(Clone, Copy)]
pub(crate) enum Titled {
    App,
    /// By its number.
    Window(usize),
    Reason(&'static Ask),
}

/// The name of the type.
pub(crate) const NAME: &str = "Words";

/// What is kept about a program while it is checked.
#[derive(Clone, Default)]
pub(crate) struct Notes<'a> {
    /// Otherwise nothing is kept, and nothing costs time.
    pub is_on: bool,
    /// Written types by where they begin.
    types: Map<(u32, u32), WrittenType<'a>>,
    /// Strings by their places.
    strings: Map<Span, &'a [StrPart]>,
    /// What is the same in every language.
    raw: Vec<Span>,
    /// Titles of the program and its windows, and its reasons, which are evaluated while compiling.
    titles: Vec<Title>,
}

impl<'a> Notes<'a> {
    pub fn are_needed(project: &Project) -> bool {
        let root = project.root().map(|root| &project.packages[root]);
        root.is_some_and(|p| p.language.is_some() || !p.languages.is_empty())
    }

    pub fn string(&mut self, span: Span, parts: &'a [StrPart]) {
        if self.is_on {
            self.strings.insert(span, parts);
        }
    }

    pub fn raw(&mut self, value: &ast::Expr) {
        if self.is_on {
            self.raw.push(value.span);
        }
    }

    /// Keeps the title of the program or of a window, or a reason.
    pub fn title(&mut self, code: &Code, of: Titled) {
        if self.is_on {
            self.titles.push(Title {
                code: code.clone(),
                what: match of {
                    Titled::App => "title of the program",
                    Titled::Window(_) => "title of a window",
                    Titled::Reason(_) => "reason that the system shows when it asks the person",
                },
                of,
            });
        }
    }

    /// Keeps a type. What begins at the same place is a part of it, which was kept before.
    pub fn written(&mut self, ast: &'a ast::Type, module: ModuleId, names: &TypeParams) {
        if self.is_on {
            let names = names.clone();
            let ty = WrittenType { ast, module, names };
            self.types.insert(beginning(ast.span), ty);
        }
    }
}
