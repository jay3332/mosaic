//! Names of clips, materials and parts that the file of a model doesn't have.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{CompId, CompUse, Const, Expr, ExprKind};

use super::Look;
use super::around::Step;
use super::called::DEEPEST;
use crate::text::list_of_names;

/// A list of more names than this says nothing.
const MOST_SHOWN: usize = 12;

/// The fields of `ModelData` with names, as the checker makes them.
#[derive(Clone, Copy)]
enum Names {
    Clips = 0,
    Materials = 1,
    Parts = 2,
}

impl Names {
    fn one(self) -> &'static str {
        match self {
            Self::Clips => "clip",
            Self::Materials => "material",
            Self::Parts => "part",
        }
    }
}

/// What the program says about a model.
struct Known {
    /// The name of its file.
    file: String,
    /// The fields of its `ModelData`.
    fields: Vec<Expr>,
}

impl Known {
    fn names(&self, of: Names) -> Vec<&'static str> {
        let text = |expr: &Expr| match &expr.kind {
            ExprKind::Const(Const::Str(text)) => Some(text.as_str()),
            _ => None,
        };
        match self.fields.get(of as usize).map(|field| &field.kind) {
            Some(ExprKind::Map(pairs)) => pairs.iter().filter_map(|(key, _)| text(key)).collect(),
            Some(ExprKind::List(items)) => items.iter().filter_map(text).collect(),
            _ => Vec::new(),
        }
    }
}

impl Look<'_> {
    /// Compares the names in a call of `Model` or `ModelPart` with the file.
    pub(super) fn names_of_model(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        if self.is_of_library(usage.comp, "Model") {
            let Some(model) = self.model(usage) else {
                return;
            };
            for (prop, of) in [
                ("clip", Names::Clips),
                ("poses", Names::Clips),
                ("colors", Names::Materials),
                ("materials", Names::Materials),
            ] {
                self.compare_names(&model, usage, prop, of);
            }
        } else if self.is_of_library(usage.comp, "ModelPart") {
            // Which model it is in, if nothing between them could have one of its own.
            let mut outer = around.iter().rev();
            let given = outer.find(|step| match step {
                Step::Node(_) => false,
                Step::Given(outer) => {
                    !(self.is_library)(outer.comp) || self.is_of_library(outer.comp, "Model")
                }
                Step::Unknown => true,
            });
            if let Some(Step::Given(outer)) = given
                && self.is_of_library(outer.comp, "Model")
                && let Some(model) = self.model(outer)
            {
                self.compare_names(&model, usage, "name", Names::Parts);
            }
        }
    }

    pub(super) fn is_of_library(&self, comp: CompId, name: &str) -> bool {
        self.program.comps[comp].name == name && (self.is_library)(comp)
    }

    pub(super) fn prop<'u>(&self, usage: &'u CompUse, name: &str) -> Option<&'u Expr> {
        let cells = &self.program.comps[usage.comp].cells;
        let mut given = usage.props.iter();
        let found = given.find(|(cell, _)| cells[*cell].name == name);
        found.map(|(_, code)| &code.expr)
    }

    /// What is known of the model of a call. Nothing if only the running program knows which one it is.
    fn model(&self, usage: &CompUse) -> Option<Known> {
        let ExprKind::Struct(fields) = &self.written_out(self.prop(usage, "data")?, 0)?.kind else {
            return None;
        };
        let ExprKind::Call(_, _, path) = &fields.last()?.kind else {
            return None;
        };
        let ExprKind::Const(Const::Str(file)) = &path.first()?.kind else {
            return None;
        };
        Some(Known {
            file: file.to_string(),
            fields: fields.clone(),
        })
    }

    /// The value itself, where constants stand for it. They aren't worked out, as that takes the files of the package.
    fn written_out<'v>(&'v self, value: &'v Expr, depth: u32) -> Option<&'v Expr> {
        match &value.kind {
            _ if depth > DEEPEST => None,
            ExprKind::Global(id) => {
                self.written_out(&self.program.globals[*id].value.expr, depth + 1)
            }
            ExprKind::Convert(_, inner) => self.written_out(inner, depth + 1),
            ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => {
                self.written_out(last, depth + 1)
            }
            _ => Some(value),
        }
    }

    fn compare_names(&mut self, model: &Known, usage: &CompUse, prop: &str, of: Names) {
        let Some(value) = self.prop(usage, prop) else {
            return;
        };
        let mut written = Vec::new();
        self.written_names(value, &mut written);
        let known = model.names(of);
        for (name, span) in written {
            if known.contains(&name) {
                continue;
            }
            let (file, one) = (&model.file, of.one());
            let message = format!("`{file}` has no {one} `{name}`");
            let mut problem = Diagnostic::error("space.name", span, message);
            if let Some(better) = crate::text::similar(name, known.iter().copied()) {
                problem = if self.sources.slice(span).starts_with('"') {
                    let title = format!("write `{better}`");
                    problem.fix(FixStatus::Likely, title, span, format!("{better:?}"))
                } else {
                    problem.note(format!("it has `{better}`"))
                };
            } else if known.is_empty() {
                problem = problem.note(format!("it has no {one} with a name"));
            } else if known.len() <= MOST_SHOWN {
                let names = list_of_names(known.iter());
                problem = problem.note(format!("it has {names}"));
            }
            self.found.push(problem);
        }
    }

    /// The names that are written out in a value: a text or the keys of a map, in each branch of an `if` or a `match`.
    fn written_names(&self, value: &Expr, out: &mut Vec<(&'static str, Span)>) {
        match &value.kind {
            ExprKind::Const(Const::Str(text)) => out.push((text.as_str(), value.span)),
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) => self.written_names(inner, out),
            ExprKind::Block(_, Some(last)) => self.written_names(last, out),
            ExprKind::If(_, then, Some(or_else)) => {
                self.written_names(then, out);
                self.written_names(or_else, out);
            }
            ExprKind::Match(_, arms) => {
                arms.iter()
                    .for_each(|arm| self.written_names(&arm.body, out));
            }
            ExprKind::Map(pairs) => {
                pairs
                    .iter()
                    .for_each(|(key, _)| self.written_names(key, out));
            }
            ExprKind::Global(_) => {
                // The place is that of the call: the constant may be right for another model.
                if let Some(found) = self.written_out(value, 0) {
                    let from = out.len();
                    self.written_names(found, out);
                    out[from..].iter_mut().for_each(|one| one.1 = value.span);
                }
            }
            _ => {}
        }
    }
}
