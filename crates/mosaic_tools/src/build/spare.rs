//! What a word in the program would leave out of its page. The library can't always know that something isn't needed: a `Table` whose rows come from a
//! server has what it takes to show thousands of them. Somebody who knows better says so, and `mosaic build --explain-size` tells what that is worth.

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span, obj};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{CellId, Code, CompUse, Const, Expr, ExprKind, Program, TypeTable};

use super::script::Reason;
use super::size;

/// Something that a page would be smaller without.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Spare {
    /// How many bytes smaller the script would be.
    pub size: u64,
    /// The same after compression.
    pub compressed: u64,
    /// The views that have it.
    pub by: Vec<Reason>,
}

impl Spare {
    pub(super) fn text(&self) -> String {
        let places: Vec<String> = self.by.iter().map(Reason::text).collect();
        format!(
            "Showing only the rows in sight, as soon as there are more than 200: {}, {} compressed, for {}. `lazy: false` takes it out, if there are always few.",
            size(self.size),
            size(self.compressed),
            places.join(", ")
        )
    }

    pub(super) fn json(&self) -> Json {
        obj! {
            "property" => "lazy",
            "size" => self.size as f64,
            "compressed" => self.compressed as f64,
            "by" => self.by.iter().map(Reason::json).collect::<Vec<_>>(),
        }
    }
}

/// Writes `lazy: false` into every `Table` that says nothing about it, and gives the places of those that the package has itself, or else of all. The program
/// comes from `mono`, and nothing was optimized.
pub fn without_lazy(program: &mut Program, sources: &SourceMap) -> Vec<Reason> {
    struct Put<'a> {
        /// The property of every kind of `Table`, by component, and whether a table is lazy that says nothing about it.
        lazy: Vec<Option<(CellId, bool)>>,
        sources: &'a SourceMap,
        found: Vec<Span>,
    }

    fn is_true(code: &Code) -> bool {
        matches!(code.expr.kind, ExprKind::Const(Const::Bool(true)))
    }

    impl VisitorMut for Put<'_> {
        fn comp_use(&mut self, usage: &mut CompUse) {
            write::walk_comp_use(self, usage);
            let Some((lazy, by_itself)) = self.lazy[mosaic_base::Idx::index(usage.comp)] else {
                return;
            };
            let given = usage.props.iter().position(|(cell, _)| *cell == lazy);
            if !given.map_or(by_itself, |at| is_true(&usage.props[at].1)) {
                return;
            }
            let no = ExprKind::Const(Const::Bool(false));
            let no = Code::constant(Expr::new(no, TypeTable::BOOL, usage.span));
            match given {
                Some(at) => usage.props[at].1 = no,
                None => usage.props.push((lazy, no)),
            }
            self.found.push(usage.span);
        }
    }

    let is_of_library = |span: Span| sources.locate(span).starts_with("std/");
    let lazy = program.comps.iter().map(|comp| {
        let name = comp.name.as_str();
        if name.split('<').next() != Some("Table") || !is_of_library(comp.span) {
            return None;
        }
        let mut props = comp.props.iter();
        let lazy = props.find(|prop| comp.cells[prop.cell].name.as_str() == "lazy")?;
        Some((lazy.cell, lazy.default.as_ref().is_some_and(is_true)))
    });
    let mut put = Put {
        lazy: lazy.collect(),
        sources,
        found: Vec::new(),
    };
    write::walk_program(&mut put, program);
    let mut places: Vec<String> = put.found.iter().map(|at| put.sources.locate(*at)).collect();
    if places.iter().any(|place| !place.starts_with("std/")) {
        places.retain(|place| !place.starts_with("std/"));
    }
    places.sort();
    places.dedup();
    let reasons = places.into_iter().map(|place| Reason {
        what: "`Table`".to_owned(),
        place: Some(place),
        why: String::new(),
    });
    reasons.collect()
}
