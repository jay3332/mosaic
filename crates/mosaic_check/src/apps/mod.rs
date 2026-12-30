//! What says how a program is used, and isn't part of its code: `test`, `explore` and `app`.
//!
//! [`Checker::apps_and_tests`] runs when all other code was checked. Routes and windows become components that are made
//! here, so the rules for components hold for them too. What is constant is evaluated by [`Checker::finish_apps`], when
//! the effects of all functions are known.

mod app;
mod constants;
mod explore;
mod exports;
mod later;
mod links;
mod opens;
mod reach;
mod reasons;
mod router;
mod routes;
mod site;
mod start;
pub(crate) mod targets;
mod windows;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CompId, ServiceId};
use mosaic_syntax::ast::{self, Ident, ItemKind};

use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::hash::{Map, Set};
use crate::index::DefinitionId;

pub use exports::{Exports, exports};
pub(crate) use later::plain_use;
pub(crate) use links::Link;
pub use reach::missing_calls;
pub use reasons::reasons;
pub(crate) use router::ROUTER;
pub(crate) use routes::Address;
pub use start::start;

/// What is known of the app while it is checked.
#[derive(Clone, Default)]
pub(crate) struct Apps<'a> {
    /// The one that is built.
    ast: Option<&'a ast::App>,
    /// `Router`, with its definition.
    pub(super) router: Option<(CompId, DefinitionId)>,
    /// Components for the content of windows.
    pub windows: Vec<CompId>,
    /// Services that the app provides something for that has a mistake.
    pub unclear: Vec<ServiceId>,
    constants: Vec<constants::Constant>,
    /// The routes, until their addresses are known.
    routes: Vec<crate::body::Found<'a>>,
    /// Links to places in the program, until these are known.
    pub links: Vec<Link>,
    /// What shows the other windows where a program has only one, once somebody has asked for it.
    covers: Option<Option<CompId>>,
    /// The windows that some code opens.
    opened: Set<usize>,
    /// Some code names `cli.show`.
    pub shows_below: bool,
}

impl<'a> Checker<'a> {
    /// Checks all tests, explorations and apps of the package that is built.
    pub fn apps_and_tests(&mut self) {
        self.finish_router();
        let root = self.project.root();
        for module in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            if self.is_stopped() {
                return;
            }
            let of = &self.modules[module];
            if self.is_for_show() || !self.is_looked_at(module) {
                continue;
            }
            // Those of others are checked where they are built, unless somebody reads them.
            if root.is_some_and(|root| of.package != root) && self.look.files.is_none() {
                let is_left_out =
                    |kind: &ItemKind| matches!(kind, ItemKind::Test(_) | ItemKind::Explore(_));
                if of.ast.items.iter().any(|item| is_left_out(&item.kind)) {
                    self.partial.insert(module);
                }
                continue;
            }
            self.tests(module);
        }
        self.app();
        self.unused_router();
    }

    fn tests(&mut self, module: ModuleId) {
        let ast = self.modules[module].ast;
        let mut names: Map<&str, Span> = Map::default();
        for item in &ast.items {
            if !self.is_code_looked_at(module, Some(item.span)) {
                continue;
            }
            match &item.kind {
                ItemKind::Test(test) => {
                    self.broken.unit(item.span);
                    let name = test.name.value.as_str();
                    if let Some(first) = names.insert(name, test.name.span) {
                        self.report(
                            Diagnostic::error(
                                "test.duplicate",
                                test.name.span,
                                format!("this module already has a test {name:?}"),
                            )
                            .label(first, "the first one is here"),
                        );
                    }
                    self.test_code(module, test, name.to_owned(), test.name.span);
                }
                ItemKind::Explore(explore) => {
                    self.broken.unit(item.span);
                    let start = item.span.start;
                    let word = Span::new(item.span.file, start, start + "explore".len() as u32);
                    self.explore(module, explore, word);
                }
                _ => {}
            }
        }
    }
}

/// Offers the known name that is most likely meant.
fn or_similar<'n>(
    diagnostic: Diagnostic,
    name: Ident,
    known: impl IntoIterator<Item = &'n str>,
) -> Diagnostic {
    match crate::text::similar(name.name.as_str(), known) {
        Some(better) => {
            let title = format!("use `{better}`");
            diagnostic.fix(FixStatus::Likely, title, name.span, better)
        }
        None => diagnostic,
    }
}

/// Notes where each name was, and says what is wrong with one that was there already.
#[derive(Default)]
struct Once(Map<Symbol, Span>);

impl Once {
    fn add(&mut self, name: Symbol, span: Span, code: &'static str) -> Option<Diagnostic> {
        let first = self.0.insert(name, span)?;
        let twice = Diagnostic::error(code, span, format!("`{name}` is there twice"));
        Some(twice.label(first, "the first one is here"))
    }
}
