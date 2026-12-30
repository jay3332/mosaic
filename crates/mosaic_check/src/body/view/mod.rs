//! Lowering of views.
//!
//! The views of a component stand in [`mosaic_ir::Block`]s. Every value in them becomes a [`Code`] of its own, so it is
//! checked in a [`super::Frame`] of its own, and names that views introduce are cells instead of locals.
//!
//! Views can also stand inside of other code: `row: track => TrackRow(track: track)`, or the result of a function. Then
//! [`Body::view_value`] makes a block for them, or a component of their own outside of components. Variables of the code
//! around arrive there as cells, which [`Shown`] keeps track of.

mod answer;
mod app;
mod args;
mod bind;
mod block;
mod call;
mod carry;
mod command;
mod conditions;
mod dead;
mod fit;
mod gap;
mod gesture;
mod guard;
mod handler;
mod limits;
mod literal;
mod native;
mod page;
mod part;
mod pass_on;
mod provide;
mod render;
mod root;
mod routes;
mod sheet;
mod sized;
mod space;
mod style;
mod template;
mod text;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    Block, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Expr, ExprKind, Prop,
    Ty, TyId, View, ViewKind,
};
use mosaic_syntax::ast::{self, Ident};

pub(super) use app::InRoute;
pub(super) use dead::Written;
pub(crate) use guard::goes_on;
pub(crate) use handler::Handling;
pub(crate) use part::{TEXT_PART, is_part};
pub(crate) use routes::{Found, Shows};
pub(crate) use sheet::Styling;
pub(super) use sheet::moved;
pub(crate) use sized::AllSized;
pub(super) use space::Holds;
pub(crate) use style::ALL_COLUMNS;

use super::{Body, Ret, VarId, Want};
use crate::checker::Checker;
use crate::comps::{CellInfo, CodeRole, Consumed, Sort};

/// Views inside of code, whose variables they show as cells.
pub(super) struct Shown {
    /// How many functions are around the views.
    pub(in crate::body) frame: usize,
    /// The block whose parameters hold the values.
    block: BlockId,
    captured: Vec<(VarId, CellId)>,
}

impl Checker<'_> {
    /// Makes an empty block.
    pub fn new_block(&mut self, comp: CompId, parent: Option<BlockId>) -> BlockId {
        self.program.comps[comp].blocks.push(Block {
            parent,
            params: Vec::new(),
            lets: Vec::new(),
            views: Vec::new(),
        })
    }
}

impl<'a> Body<'_, 'a> {
    /// The component and the block that views are made for.
    pub(super) fn here(&self) -> (CompId, BlockId) {
        self.inside.expect("views belong to a component")
    }

    /// Makes a block inside of the one that is being filled.
    fn inner_block(&mut self) -> BlockId {
        let (comp, block) = self.here();
        self.c.new_block(comp, Some(block))
    }

    /// Fills a block with views.
    fn fill(&mut self, block: BlockId, views: impl FnOnce(&mut Self, &mut Vec<View>)) {
        let (comp, outer) = self.here();
        self.inside = Some((comp, block));
        let mut out = Vec::new();
        views(self, &mut out);
        self.c.program.comps[comp].blocks[block].views = out;
        self.inside = Some((comp, outer));
    }

    /// Checks something for which nothing counts that the expressions around it expect.
    pub(super) fn apart<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let implied = self.implied.take();
        let quiet = std::mem::take(&mut self.quiet_implied);
        let passing = self.passing.take();
        let task_ok = std::mem::take(&mut self.task_ok);
        let growing = self.growing.take();
        let assigning = self.assigning.take();
        let binding = self.binding.take();
        let chain = std::mem::take(&mut self.chain);
        let result = f(self);
        self.implied = implied;
        self.quiet_implied = quiet;
        self.passing = passing;
        self.task_ok = task_ok;
        self.growing = growing;
        self.assigning = assigning;
        self.binding = binding;
        self.chain = chain;
        result
    }

    /// Checks one value of a view.
    pub(super) fn code(&mut self, f: impl FnOnce(&mut Self) -> Expr) -> Code {
        self.enter(Ret::Nothing, false);
        let value = self.apart(f);
        self.end_code(value)
    }

    /// Ends a value of a view that was begun with [`Body::enter`].
    fn end_code(&mut self, value: Expr) -> Code {
        let role = self.role.unwrap_or(CodeRole::View);
        self.leave_code(value, role)
    }

    /// A cell for a name in the pattern of a view.
    pub(super) fn new_bound(&mut self, block: BlockId, name: Ident, ty: TyId) -> CellId {
        self.block_cell(block, name, ty, CellKind::Bound)
    }

    /// A cell that exists while its block is shown.
    fn block_cell(&mut self, block: BlockId, name: Ident, ty: TyId, kind: CellKind) -> CellId {
        let (comp, _) = self.here();
        let is_let = matches!(kind, CellKind::Let(_));
        let cell = Cell {
            name: name.name,
            ty,
            kind,
            block: Some(block),
            span: name.span,
        };
        let info = CellInfo::done(self.env.module);
        let id = self.c.new_cell(comp, cell, info);
        let block = &mut self.c.program.comps[comp].blocks[block];
        if is_let {
            block.lets.push(id);
        } else {
            block.params.push(id);
        }
        id
    }

    /// The cell by which views see a variable of the code around them.
    pub(super) fn captured_cell(
        &mut self,
        around: usize,
        var: VarId,
        span: Span,
    ) -> (CellId, TyId) {
        let variable = &mut self.vars[var];
        if variable.kind.is_mutable() {
            // What views show is there until they are removed.
            variable.mentions.push((span, vec![None]));
        }
        let ty = variable.ty;
        let name = Ident {
            name: variable.name,
            span: variable.span,
        };
        let shown = &self.shown[around];
        if let Some((_, cell)) = shown.captured.iter().find(|(v, _)| *v == var) {
            let cell = *cell;
            self.track_shown(var, cell);
            return (cell, ty);
        }
        let block = shown.block;
        let (comp, _) = self.here();
        let cell = if self.c.comps[comp].sort == Sort::Made && block == BlockId(0) {
            let cell = Cell {
                name: name.name,
                ty,
                kind: CellKind::Prop,
                block: None,
                span: name.span,
            };
            let cell = self.c.new_cell(comp, cell, CellInfo::done(self.env.module));
            let props = &mut self.c.program.comps[comp].props;
            props.push(Prop {
                cell,
                default: None,
            });
            cell
        } else {
            self.block_cell(block, name, ty, CellKind::SlotParam)
        };
        self.shown[around].captured.push((var, cell));
        self.track_shown(var, cell);
        (cell, ty)
    }

    /// `actions: { … }`: views, if that is what the argument is for.
    pub(in crate::body) fn braces_as_argument(
        &mut self,
        block: &'a ast::Block,
        want: Want,
    ) -> Expr {
        let span = block.span;
        let fits = want.is_none_or(|want| {
            let below = self.c.below_optionals(want);
            matches!(
                self.c.kind(below),
                Ty::View | Ty::ScenePart | Ty::Infer(_) | Ty::Error
            )
        });
        if !fits {
            let text = &self.c.project.sources.file(span.file).text;
            let diagnostic = mosaic_syntax::block_as_argument(text, block);
            self.report(diagnostic);
            return self.error(span);
        }
        let kind = want.and_then(|want| ViewKind::of(self.c.below_optionals(want)));
        let holds = Holds::of(kind.unwrap_or_default());
        self.c.index.types.push((span, holds.kind.ty()));
        let is_part = self.part_places.contains(&span);
        self.view_value(span, holds, |b, out| {
            b.in_text = is_part;
            b.views(block, out);
        })
    }

    /// Views where a value of the type `View` is needed, or one of the type of another kind.
    pub(super) fn view_value(
        &mut self,
        span: Span,
        holds: Holds<'a>,
        views: impl FnOnce(&mut Self, &mut Vec<View>),
    ) -> Expr {
        let around = std::mem::replace(&mut self.holds, holds);
        let value = self.view_value_here(span, views);
        self.holds = around;
        value
    }

    fn view_value_here(
        &mut self,
        span: Span,
        views: impl FnOnce(&mut Self, &mut Vec<View>),
    ) -> Expr {
        let shown = self.holds.kind.ty();
        let outer = self.inside;
        let (comp, block) = match outer {
            Some((comp, block)) => (comp, self.c.new_block(comp, Some(block))),
            None => (self.made_comp(span), BlockId(0)),
        };
        self.inside = Some((comp, block));
        self.shown.push(Shown {
            frame: self.frames.len(),
            block,
            captured: Vec::new(),
        });
        let role = self.role;
        if role != Some(CodeRole::Default) {
            self.role = Some(CodeRole::View);
        }
        let in_text = std::mem::take(&mut self.in_text);
        self.apart(|b| b.fill(block, views));
        self.in_text = in_text;
        self.role = role;
        self.inside = outer;
        let captured = self.shown.pop().map(|s| s.captured).unwrap_or_default();
        if outer.is_none() {
            return self.make_view(comp, captured, span);
        }
        let block = |ty| Expr::new(ExprKind::ViewBlock(block), ty, span);
        if captured.is_empty() {
            return block(shown);
        }
        let values: Vec<Expr> = captured.iter().map(|(v, _)| self.read(*v, span)).collect();
        let ty = self.c.ty(Ty::Func {
            is_async: false,
            params: values.iter().map(|v| v.ty).collect(),
            ret: shown,
        });
        let kind = ExprKind::CallValue(Box::new(block(ty)), values);
        Expr::new(kind, shown, span)
    }

    /// A component for the views of a function, which gets the variables as properties.
    fn made_comp(&mut self, span: Span) -> CompId {
        let name = match self.func {
            Some(func) => self.c.program.funcs[func].name,
            None => Symbol::new("view"),
        };
        let name = Ident { name, span };
        let module = self.env.module;
        let names = self.scope.names.clone();
        let env = self.env.clone();
        let comp = self
            .c
            .new_comp(name, module, Sort::Made, CompKind::View, env, names);
        self.c.program.comps[comp].shows = self.holds.kind;
        self.c.new_block(comp, None);
        let consumed = self.needs.iter().map(|need| Consumed {
            name: need.name,
            what: need.what,
            used: false,
            cell: None,
            is_everywhere: true,
        });
        self.c.comps[comp].consumed = consumed.collect();
        self.c.comps[comp].made_for = self.func;
        comp
    }

    fn make_view(&mut self, comp: CompId, captured: Vec<(VarId, CellId)>, span: Span) -> Expr {
        let props = captured
            .into_iter()
            .map(|(var, cell)| (cell, Code::constant(self.read(var, span))));
        let props = props.collect();
        let generics = self.c.program.comps[comp].generics.clone();
        let type_args = crate::types::params_of(&generics);
        let use_ = CompUse {
            comp,
            type_args: type_args.into_iter().map(|t| self.c.ty(t)).collect(),
            props,
            handlers: Vec::new(),
            outer: Vec::new(),
            outer_rules: Vec::new(),
            outer_handlers: Vec::new(),
            outer_gestures: Vec::new(),
            span,
        };
        Expr::new(
            ExprKind::MakeView(Box::new(use_)),
            self.holds.kind.ty(),
            span,
        )
    }
}
