//! Translations of a `Text` with `Span`s, whose styled parts have marks: `"Read the <1>terms</1>"`.
//!
//! If the parts are in the same order in all languages, each chooses its own words. Otherwise there is a whole `Text` for each order, and
//! the view chooses between them.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{BitSet, IndexVec};
use mosaic_ir::builder::{block, int};
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::{
    Attr, Block, BlockId, Code, Const, Expr, Local, LocalId, Node, Pattern, View, ViewArm,
};
use mosaic_locale::files::{Message, Part};

use super::choice::Choice;
use super::speak::{At, Plan, Speak, concat, values};
use super::strings::{Marked, spans_of};

/// What stands in a hole, with the variables that it uses.
struct Moved {
    value: Expr,
    locals: IndexVec<LocalId, Local>,
}

impl Speak<'_> {
    pub(super) fn marked(&mut self, at: BlockId, view: &mut View, plan: &Plan) {
        let View::Node(node) = view else {
            return;
        };
        let Some(spans) = spans_of(node) else {
            return;
        };
        let mut holes = Vec::new();
        for Marked { text, .. } in &spans {
            let moved = |value: Expr| Moved {
                value,
                locals: text.locals.clone(),
            };
            match self.written.get(&text.expr.span) {
                Some(written) => holes.extend(values(text.expr.clone(), written).map(moved)),
                None => holes.push(moved(text.expr.clone())),
            }
        }
        let mut orders: Vec<Vec<u32>> = Vec::new();
        plan.choice.each(&mut |message| {
            let order = order(message);
            if !orders.contains(&order) {
                orders.push(order);
            }
        });
        if let [order] = &orders[..] {
            let children = self.children(node, &spans, order, plan, &holes);
            node.children = children;
            return;
        }
        let which = plan.choice.map(&mut |message| {
            let own = order(message);
            orders.iter().position(|order| *order == own)
        });
        let Some(which) = which else {
            return;
        };
        let value = self.part(node, &which, plan, &holes, &mut |order, _| {
            int(*order as i32)
        });
        let mut arms = Vec::with_capacity(orders.len());
        for (i, order) in orders.iter().enumerate() {
            let children = self.children(node, &spans, order, plan, &holes);
            let node = Node {
                children,
                ..(**node).clone()
            };
            let body = BlockId((self.blocks + self.new_blocks.len()) as u32);
            self.new_blocks.push(Block {
                parent: Some(at),
                params: Vec::new(),
                lets: Vec::new(),
                views: vec![View::Node(Box::new(node))],
            });
            let is_last = i + 1 == orders.len();
            arms.push(ViewArm {
                pattern: match is_last {
                    true => Pattern::Any,
                    false => Pattern::Const(Const::Int(i as i128)),
                },
                guard: None,
                body,
            });
        }
        let span = node.span;
        *view = View::Match { value, arms, span };
    }

    /// The parts of a `Text` in this order, with what stands before, between and after them.
    fn children(
        &mut self,
        node: &Node,
        spans: &[Marked],
        order: &[u32],
        plan: &Plan,
        holes: &[Moved],
    ) -> Vec<View> {
        let mut children = Vec::with_capacity(order.len() * 2 + 1);
        for i in 0..=order.len() * 2 {
            let words = plan.choice.map(&mut |message| {
                let own = pieces(message);
                let is_it = own.order == order;
                is_it.then(|| own.pieces.into_iter().nth(i).unwrap_or_default())
            });
            let Some(words) = words else {
                continue;
            };
            let mark = (i % 2 == 1).then(|| order[i / 2]);
            if mark.is_none() && words == Choice::Is(Vec::new()) {
                continue;
            }
            let own = spans.iter().find(|span| span.mark == mark);
            let value = self.part(node, &words, plan, holes, &mut |parts, holes| {
                concat(&plan.parts(parts), holes)
            });
            let mut child = match own {
                Some(own) => own.node.clone(),
                None => Node {
                    kind: NodeKind::Span,
                    comp: None,
                    attrs: vec![Attr {
                        prop: PropId::Text,
                        value: value.clone(),
                    }],
                    rules: Vec::new(),
                    handlers: Vec::new(),
                    gestures: Vec::new(),
                    is_root: false,
                    children: Vec::new(),
                    span: node.span,
                },
            };
            for attr in &mut child.attrs {
                if attr.prop == PropId::Text {
                    attr.value = value.clone();
                }
            }
            children.push(View::Node(Box::new(child)));
        }
        children
    }

    /// Code of its own that chooses between things. It gets only those holes that it needs.
    fn part<T: Clone + PartialEq + Holes>(
        &mut self,
        node: &Node,
        choice: &Choice<T>,
        plan: &Plan,
        holes: &[Moved],
        leaf: &mut dyn FnMut(&T, &[Option<super::speak::Filled>]) -> Expr,
    ) -> Code {
        let numbers = Plan::numbers(choice);
        let mut needed = numbers.clone();
        choice.each(&mut |value| needed.extend(value.holes(plan)));
        let outer = std::mem::take(&mut self.locals);
        let copies = holes.iter().enumerate().map(|(i, hole)| {
            needed.contains(&i).then(|| {
                let mut value = hole.value.clone();
                Shift(self.locals.len() as u32).expr(&mut value);
                self.locals.raw.extend(hole.locals.iter().cloned());
                value
            })
        });
        let copies: Vec<Option<Expr>> = copies.collect();
        let is_calm = copies.iter().flatten().all(|value| self.is_calm(value));
        let mut lets = Vec::new();
        let filled = self.fill(copies, &numbers, is_calm, &mut lets);
        let mut expr = self.choose(choice, &filled, None, &mut |value| leaf(value, &filled));
        if !lets.is_empty() {
            expr = block(lets, expr);
        }
        At(node.span).expr(&mut expr);
        Code {
            locals: std::mem::replace(&mut self.locals, outer),
            expr,
            deps: BitSet::new(),
            needs_size: false,
        }
    }
}

/// Something that shows holes of a text.
trait Holes {
    fn holes(&self, plan: &Plan) -> Vec<usize>;
}

impl Holes for usize {
    fn holes(&self, _: &Plan) -> Vec<usize> {
        Vec::new()
    }
}

impl Holes for Vec<Part> {
    fn holes(&self, plan: &Plan) -> Vec<usize> {
        let parts = plan.parts(self).into_iter();
        parts.filter_map(Result::err).collect()
    }
}

/// Makes room for other variables in front.
struct Shift(u32);

impl VisitorMut for Shift {
    fn local(&mut self, id: &mut LocalId) {
        id.0 += self.0;
    }
}

/// A text in pieces: what stands before the first mark, in it, between it and the second, and so on.
struct Pieces {
    order: Vec<u32>,
    pieces: Vec<Vec<Part>>,
}

fn pieces(message: &Message) -> Pieces {
    let mut found = Pieces {
        order: Vec::new(),
        pieces: vec![Vec::new()],
    };
    for part in message.parts() {
        match part {
            Part::Open(mark) => {
                found.order.push(*mark);
                found.pieces.push(Vec::new());
            }
            Part::Close(_) => found.pieces.push(Vec::new()),
            _ => found
                .pieces
                .last_mut()
                .into_iter()
                .for_each(|last| last.push(part.clone())),
        }
    }
    found
}

fn order(message: &Message) -> Vec<u32> {
    pieces(message).order
}
