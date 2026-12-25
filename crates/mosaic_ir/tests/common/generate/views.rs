//! Random views.

use mosaic_abi::{Interaction, PropId};

use super::*;

impl Gen {
    /// Gives the component views, some of which are instances of another component.
    pub(super) fn views_of_all(&mut self) {
        let page = self.comp;
        let child = self.b.component("Child");
        self.b.program.comps[child].exported = false;
        // Functions of the page can't be used there.
        let of_page = self.funcs.clone();
        self.funcs.retain(|c| !c.owned);
        let cells = std::mem::take(&mut self.cells);
        self.comp = child;
        for i in 0..2 + self.rng.below(3) {
            let ty = self.data_type();
            let default = self.rng.chance(50).then(|| self.view_code(ty, 2));
            let cell = self.b.prop(child, &format!("p{i}"), ty, None);
            self.b.program.comps[child].props[i].default = default;
            self.cells.push((cell, ty, false));
        }
        let ty = *self.rng.pick(&[T::INT, T::BOOL, self.t.maybe]);
        let value = self.view_code(ty, 2);
        let state = self.b.cell(child, "local", ty, CellKind::State(value));
        self.cells.push((state, ty, false));
        self.views(BlockId(0), 2, None);
        self.comp = page;
        self.funcs = of_page;
        self.cells = cells;
        self.views(BlockId(0), 3, Some(child));
    }

    /// Code of a view, which has no effects.
    fn view_code(&mut self, ty: TyId, depth: u32) -> Code {
        self.budget = 12;
        let mut scope = Scope {
            locals: IndexVec::new(),
            visible: vec![],
            loops: 0,
            ret: None,
            owned: true,
            effects: false,
        };
        let expr = if self.rng.chance(40) {
            self.leaf(ty, &scope)
        } else {
            self.expr(ty, depth, &mut scope)
        };
        Code {
            locals: scope.locals,
            expr,
            deps: BitSet::new(),
            needs_size: false,
        }
    }

    fn views(&mut self, block: BlockId, depth: u32, child: Option<CompId>) {
        let known = self.cells.len();
        let outer = std::mem::replace(&mut self.block, block);
        for _ in 0..1 + self.rng.below(3) {
            if let Some(view) = self.view(block, depth, child) {
                let comp = self.comp;
                self.b.view(comp, block, view);
            }
        }
        // Cells of the block are gone outside of it.
        self.cells.truncate(known);
        self.block = outer;
    }

    /// A block whose pattern gives names to parts of `ty`.
    fn arm(
        &mut self,
        outer: BlockId,
        ty: TyId,
        depth: u32,
        child: Option<CompId>,
    ) -> (Pattern, BlockId) {
        let comp = self.comp;
        let body = self.b.block(comp, outer);
        let known = self.cells.len();
        let bind = |g: &mut Self, ty| {
            if g.rng.chance(30) {
                return Pattern::Any;
            }
            let cell = g.b.block_cell(comp, body, "bound", ty, CellKind::Bound);
            g.cells.push((cell, ty, false));
            Pattern::Bind(PatternVar::Cell(cell))
        };
        let maybe = self.t.maybe;
        let pattern = if ty == maybe {
            Pattern::Some(Box::new(bind(self, T::INT)))
        } else {
            match self.rng.below(3) {
                0 => Pattern::Variant(0, vec![]),
                1 => Pattern::Variant(1, vec![bind(self, T::INT)]),
                _ => Pattern::Variant(2, vec![bind(self, T::BOOL), bind(self, maybe)]),
            }
        };
        self.views(body, depth, child);
        self.cells.truncate(known);
        (pattern, body)
    }

    fn view(&mut self, block: BlockId, depth: u32, child: Option<CompId>) -> Option<View> {
        let (comp, span) = (self.comp, Span::default());
        let d = depth.checked_sub(1);
        Some(match (self.rng.below(9), d, child) {
            (0 | 1, Some(d), _) => {
                let (cond, then) = if self.rng.chance(40) {
                    let maybe = self.t.maybe;
                    let (pattern, then) = self.arm(block, maybe, d, child);
                    let mut cond = self.view_code(maybe, 1);
                    if cond.expr.ty == T::NEVER {
                        return None;
                    }
                    cond.expr = make(
                        ExprKind::Is(Box::new(cond.expr), Box::new(pattern)),
                        T::BOOL,
                    );
                    (cond, then)
                } else {
                    let cond = self.view_code(T::BOOL, 1);
                    let then = self.b.block(comp, block);
                    self.views(then, d, child);
                    (cond, then)
                };
                let or_else = self.rng.chance(60).then(|| {
                    let or_else = self.b.block(comp, block);
                    self.views(or_else, d, child);
                    or_else
                });
                View::If {
                    cond,
                    then,
                    or_else,
                    span,
                }
            }
            (2, Some(d), _) => {
                let choice = self.t.choice;
                let value = self.view_code(choice, 1);
                let mut arms = Vec::new();
                for _ in 0..self.rng.below(3) {
                    let (pattern, body) = self.arm(block, choice, d, child);
                    arms.push(ViewArm {
                        pattern,
                        guard: None,
                        body,
                    });
                }
                let body = self.b.block(comp, block);
                self.views(body, d, child);
                arms.push(ViewArm {
                    pattern: Pattern::Any,
                    guard: None,
                    body,
                });
                View::Match { value, arms, span }
            }
            (3, Some(d), _) => {
                let ints = self.t.ints;
                let iter = self.view_code(ints, 1);
                let body = self.b.block(comp, block);
                let item = self
                    .b
                    .block_cell(comp, body, "item", T::INT, CellKind::Item);
                let known = self.cells.len();
                self.cells.push((item, T::INT, false));
                self.views(body, d, child);
                self.cells.truncate(known);
                let pattern = Pattern::Bind(PatternVar::Cell(item));
                View::For {
                    iter,
                    range: None,
                    pattern,
                    key: None,
                    body,
                    span,
                }
            }
            (4, _, _) => {
                let ty = self.data_type();
                let value = self.view_code(ty, 2);
                let cell = self
                    .b
                    .block_cell(comp, block, "let", ty, CellKind::Let(value));
                self.cells.push((cell, ty, false));
                return None;
            }
            (5 | 6, _, Some(child)) => {
                let mut usage = instance(child, vec![]);
                for prop in self.b.program.comps[child].props.clone() {
                    if prop.default.is_none() || self.rng.chance(50) {
                        let ty = self.b.program.comps[child].cells[prop.cell].ty;
                        let value = self.view_code(ty, 1);
                        usage.props.push((prop.cell, value));
                    }
                }
                (usage.outer, usage.outer_rules) = self.style();
                View::Comp(Box::new(usage))
            }
            (7, Some(d), _) => {
                let (attrs, rules) = self.style();
                let children = (0..2).filter_map(|_| self.view(block, d, child)).collect();
                View::Node(Box::new(Node {
                    attrs,
                    rules,
                    ..super::super::column(children)
                }))
            }
            _ => {
                let text = self.view_code(T::STR, 2);
                let mut node = super::super::text_node(text);
                let (attrs, rules) = self.style();
                node.attrs.extend(attrs);
                node.rules = rules;
                View::Node(Box::new(node))
            }
        })
    }

    fn style(&mut self) -> (Vec<Attr>, Vec<Rule>) {
        let mut attrs = Vec::new();
        for prop in [PropId::Opacity, PropId::Scale] {
            if self.rng.chance(30) {
                attrs.push(Attr {
                    prop,
                    value: self.view_code(T::FLOAT, 1),
                });
            }
        }
        let rules = (0..self.rng.below(4)).map(|_| {
            let prop = *self.rng.pick(&[PropId::Opacity, PropId::Scale]);
            let value = self.view_code(T::FLOAT, 1);
            Rule {
                cond: self.style_cond(2),
                attrs: vec![Attr { prop, value }],
            }
        });
        (attrs, rules.collect())
    }

    fn style_cond(&mut self, depth: u32) -> StyleCond {
        match self.rng.below(if depth == 0 { 2 } else { 5 }) {
            0 => StyleCond::Interaction(Interaction::Hovered),
            1 => StyleCond::Code(self.view_code(T::BOOL, 1)),
            2 => StyleCond::Not(Box::new(self.style_cond(depth - 1))),
            3 => StyleCond::All((0..2).map(|_| self.style_cond(depth - 1)).collect()),
            _ => StyleCond::Any((0..2).map(|_| self.style_cond(depth - 1)).collect()),
        }
    }
}
