//! `state today = Date.at(clock.now(), …)`: right until midnight.

use mosaic_base::{Diagnostic, Edit, FixStatus, Idx, SourceMap, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{CellKind, CompId, Expr, ExprKind, FuncBody, Place, PlaceRoot, Program, Ty};

use crate::hash::Set;

/// The states that get a value later.
struct Written {
    comp: CompId,
    cells: Set<(CompId, usize)>,
}

impl Visitor for Written {
    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Cell(cell) = place.root {
            self.cells.insert((self.comp, cell.index()));
        }
        read::walk_place(self, place);
    }
}

/// The name of a function of `clock`, if this calls one.
fn asked<'p>(program: &'p Program, e: &Expr) -> Option<&'p str> {
    let ExprKind::CallService(service, method, _) = &e.kind else {
        return None;
    };
    let of = &program.services[*service];
    let func = &program.funcs[*of.methods.get(*method as usize)?];
    let name = func.name.as_str().rsplit('.').next();
    name.filter(|_| of.name == "clock")
}

/// Whether this is the date of now by the clocks of this place, as people write it.
fn is_today(program: &Program, e: &Expr, is_library: &dyn Fn(Span) -> bool) -> bool {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return false;
    };
    let is_date = match program.types.get(e.ty) {
        Ty::Struct(id, _) => program.structs[*id].name == "Date",
        _ => false,
    };
    let func = &program.funcs[*func];
    let is_at = func.name.as_str().rsplit('.').next() == Some("at") && is_library(func.span);
    let [moment, offset] = &args[..] else {
        return false;
    };
    is_date
        && is_at
        && asked(program, moment) == Some("now")
        && asked(program, offset) == Some("utc_offset")
}

pub(super) fn old_dates(
    program: &Program,
    is_library: &dyn Fn(Span) -> bool,
    sources: &SourceMap,
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        if is_library(comp.span) {
            continue;
        }
        for (cell, of) in comp.cells.iter_enumerated() {
            if let CellKind::State(code) = &of.kind
                && is_today(program, &code.expr, is_library)
            {
                found.push(((id, cell.index()), code.expr.span));
            }
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    let mut written = Written {
        comp: CompId(0),
        cells: Set::default(),
    };
    for func in &program.funcs.raw {
        if let (Some((comp, _)), FuncBody::Expr(_)) = (func.owner, &func.body) {
            written.comp = comp;
            written.func(func);
        }
    }
    found.retain(|(cell, _)| !written.cells.contains(cell));
    let found = found.into_iter();
    found.map(|(_, at)| old_date(at, sources)).collect()
}

fn old_date(at: Span, sources: &SourceMap) -> Diagnostic {
    let found = Diagnostic::warning(
        "clock.old_date",
        at,
        "this date is read once, and is wrong after midnight",
    )
    .note("`clock.today` is the date of now, and what shows it follows");
    let before = &sources.file(at.file).text[..at.start as usize];
    let start = before.rfind(['\n', ';', '{']).map_or(0, |at| at + 1);
    let line = &before[start..];
    let word = start + line.len() - line.trim_start().len();
    if !before[word..].starts_with("state ") {
        return found;
    }
    let state = Span::new(at.file, word as u32, (word + "state".len()) as u32);
    let edit = |span, text: &str| Edit {
        span,
        text: text.to_string(),
    };
    found.fix_edits(
        FixStatus::Likely,
        "follow the date",
        vec![edit(state, "computed"), edit(at, "clock.today")],
    )
}
