//! Random views.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::builder::*;
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, Code, CompUse, Const, Conversion, Expr, ExprKind, Handler,
    HandlerEvent, Node, Pattern, Provided, Rule, StyleCond, TypeTable as T, View, ViewArm,
};

use crate::make::{Comp, DATA, Make, Of, Scope};

/// How deep views may be nested.
const DEEPEST: usize = 4;

impl Make<'_> {
    /// The views of a component.
    pub fn root(&mut self, s: &mut Scope) {
        let views = match self.c.below(4) {
            // The root view can be another one each time.
            3 => {
                let cond = self.view_code(Of::Bool, s);
                let mut branch = || {
                    let block = self.b.block(s.comp, s.block);
                    let mut inner = s.inside(block, &[]);
                    let mut root = self.column(&mut inner, 2);
                    root.is_root = true;
                    self.b.view(s.comp, block, View::Node(Box::new(root)));
                    block
                };
                vec![View::If {
                    cond,
                    then: branch(),
                    or_else: Some(branch()),
                    span: Span::default(),
                }]
            }
            _ => {
                let mut root = self.column(s, 1);
                root.is_root = true;
                vec![View::Node(Box::new(root))]
            }
        };
        self.b.program.comps[s.comp].blocks[BlockId(0)].views = views;
    }

    /// The views of the outermost component that has state. The first one shows all of it.
    pub fn main(&mut self, s: &mut Scope, all: Expr) {
        let id = Attr::constant(PropId::Id, string("state"));
        let text = Attr::constant(PropId::Text, all);
        let first = View::Node(Box::new(self.node(NodeKind::Text, vec![id, text], vec![])));
        let root = |make: &mut Self, s: &mut Scope| {
            let mut children = vec![first.clone()];
            for _ in 0..2 + make.c.below(3) {
                children.push(make.button(s));
            }
            for _ in 0..2 + make.c.below(4) {
                children.extend(make.view(s, 1));
            }
            let mut root = make.node(NodeKind::Column, make.fill().to_vec(), children);
            root.is_root = true;
            View::Node(Box::new(root))
        };
        let view = if self.c.once_in(4) {
            let cond = self.view_code(Of::Bool, s);
            let mut branch = || {
                let block = self.b.block(s.comp, s.block);
                let view = root(self, &mut s.inside(block, &[]));
                self.b.view(s.comp, block, view);
                block
            };
            View::If {
                cond,
                then: branch(),
                or_else: Some(branch()),
                span: Span::default(),
            }
        } else {
            root(self, s)
        };
        self.b.program.comps[s.comp].blocks[BlockId(0)].views = vec![view];
    }

    fn node(&self, kind: NodeKind, attrs: Vec<Attr>, children: Vec<View>) -> Node {
        Node {
            kind,
            comp: None,
            attrs,
            rules: Vec::new(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            is_root: false,
            children,
            span: Span::default(),
        }
    }

    /// As wide as what is around it, so that no size depends on what is inside.
    fn fill(&self) -> [Attr; 2] {
        let share = make(ExprKind::Const(Const::Float(1.0)), T::FR);
        let fill = make(ExprKind::Variant(2, vec![share]), self.t.extent);
        [
            Attr::constant(PropId::Width, fill),
            Attr::constant(PropId::MinWidth, px(0.0)),
        ]
    }

    fn view_code(&mut self, of: Of, s: &Scope) -> Code {
        self.code(|make| make.expr(of, s, 2))
    }

    /// Something with views in it.
    fn column(&mut self, s: &mut Scope, depth: usize) -> Node {
        let mut attrs = self.fill().to_vec();
        attrs.extend(self.attrs(s));
        let mut rules = Vec::new();
        while self.c.once_in(4) {
            rules.push(self.rule(s));
        }
        let count = 1 + self.c.below(3);
        let mut children = Vec::new();
        for _ in 0..count {
            children.extend(self.view(s, depth));
        }
        let kind = [NodeKind::Column, NodeKind::Row][usize::from(self.c.once_in(3))];
        let mut node = self.node(kind, attrs, children);
        node.rules = rules;
        node
    }

    fn attrs(&mut self, s: &Scope) -> Vec<Attr> {
        let mut attrs = Vec::new();
        for prop in [PropId::Label, PropId::Opacity, PropId::Background] {
            if self.c.once_in(3) {
                attrs.push(self.attr(prop, s));
            }
        }
        attrs
    }

    fn attr(&mut self, prop: PropId, s: &Scope) -> Attr {
        let maybe = self.t.maybe_str;
        let paint = self.t.paint;
        let value = self.code(|build| match prop {
            PropId::Label if build.c.once_in(3) => {
                let cond = build.expr(Of::Bool, s, 1);
                let text = build.expr(Of::Str, s, 1);
                let some = make(ExprKind::Some(Box::new(text)), maybe);
                if_else(cond, some, make(ExprKind::None, maybe))
            }
            PropId::Label => build.expr(Of::Str, s, 2),
            PropId::Opacity => {
                let cond = build.expr(Of::Bool, s, 2);
                if_else(cond, float(0.5), float(1.0))
            }
            _ => {
                let n = build.expr(Of::Int, s, 2);
                let local = build.local(T::INT, false);
                let start = stmt(mosaic_ir::StmtKind::Let(local, n));
                let is_less = |at| lt(make(ExprKind::Local(local), T::INT), int(at));
                let last = if_else(is_less(6), color(0x00ff_00ff), color(0x0000_ffff));
                let color = if_else(is_less(3), color(0xff00_00ff), last);
                block(vec![start], make(ExprKind::Variant(0, vec![color]), paint))
            }
        });
        Attr { prop, value }
    }

    fn rule(&mut self, s: &Scope) -> Rule {
        let cond = match self.c.below(5) {
            0 | 1 => StyleCond::Code(self.view_code(Of::Bool, s)),
            2 => StyleCond::Not(Box::new(StyleCond::Code(self.view_code(Of::Bool, s)))),
            3 => StyleCond::WindowWidth(None, Some(350.0)),
            _ => StyleCond::SelfWidth(Some(220.0), None),
        };
        let prop = [PropId::Label, PropId::Opacity, PropId::Background][self.c.below(3)];
        Rule {
            cond,
            attrs: vec![self.attr(prop, s)],
        }
    }

    /// Something small to click.
    fn button(&mut self, s: &Scope) -> View {
        let pointer = self.t.pointer;
        let func = self.func(s, &[], &[pointer], T::VOID, |make, s, _| make.acts(s, 2));
        let size = [PropId::MinWidth, PropId::MinHeight].map(|prop| Attr::constant(prop, px(10.0)));
        let mut node = self.node(NodeKind::Box, size.to_vec(), vec![]);
        node.handlers.push(Handler {
            event: HandlerEvent::Scene(EventId::Click),
            func,
            span: Span::default(),
        });
        View::Node(Box::new(node))
    }

    fn text(&mut self, s: &Scope) -> View {
        let text = Attr {
            prop: PropId::Text,
            value: self.view_code(Of::Str, s),
        };
        View::Node(Box::new(self.node(NodeKind::Text, vec![text], vec![])))
    }

    /// A block with views in it.
    fn inside(&mut self, s: &Scope, block: BlockId, bound: &[(Of, CellId)], depth: usize) {
        let mut inner = s.inside(block, bound);
        for _ in 0..1 + self.c.below(2) {
            if let Some(view) = self.view(&mut inner, depth + 1) {
                self.b.view(s.comp, block, view);
            }
        }
    }

    /// Nothing if it only adds a name.
    fn view(&mut self, s: &mut Scope, depth: usize) -> Option<View> {
        if self.fuel == 0 || depth > DEEPEST {
            return Some(self.text(s));
        }
        self.fuel -= 1;
        let span = Span::default();
        Some(match self.c.below(18) {
            0 => self.text(s),
            1 => self.button(s),
            2 => View::Node(Box::new(self.column(s, depth + 1))),
            3 => {
                let cond = self.view_code(Of::Bool, s);
                let then = self.b.block(s.comp, s.block);
                self.inside(s, then, &[], depth);
                let or_else = self.c.once_in(2).then(|| {
                    let block = self.b.block(s.comp, s.block);
                    self.inside(s, block, &[], depth);
                    block
                });
                View::If {
                    cond,
                    then,
                    or_else,
                    span,
                }
            }
            4 => {
                let then = self.b.block(s.comp, s.block);
                let (pattern, x) = self.bind(Of::Int, s, then, CellKind::Bound);
                let pattern = Pattern::Some(Box::new(pattern));
                let mut cond = self.view_code(Of::Maybe, s);
                let kind = ExprKind::Is(Box::new(cond.expr), Box::new(pattern));
                cond.expr = make(kind, T::BOOL);
                self.inside(s, then, &[(Of::Int, x)], depth);
                View::If {
                    cond,
                    then,
                    or_else: None,
                    span,
                }
            }
            5 | 6 => self.matching(s, depth),
            7..=9 => self.each(s, depth),
            10..=12 => self.comp(s, depth),
            13 => {
                let value = self.code(|make| make.view_value(s, depth));
                View::Slot { value, span }
            }
            14 => {
                let of = match self.c.below(DATA.len() + 2) {
                    at if at < DATA.len() => DATA[at],
                    at if at == DATA.len() => Of::Map,
                    _ => Of::View,
                };
                let value = match of {
                    Of::View => self.code(|make| make.view_value(s, depth)),
                    _ => self.view_code(of, s),
                };
                let name = self.name("let");
                let ty = self.ty(of);
                let kind = CellKind::Let(value);
                let cell = self.b.block_cell(s.comp, s.block, &name, ty, kind);
                s.cells.push((of, cell));
                return None;
            }
            15 => {
                let (of, context) = self.contexts[self.c.below(self.contexts.len())];
                let value = self.view_code(of, s);
                let body = self.b.block(s.comp, s.block);
                self.inside(s, body, &[], depth);
                if self.c.once_in(3) {
                    // An implementation of the service that uses it.
                    let within = s.inside(body, &[]);
                    let inner = self.b.block(s.comp, body);
                    self.user(&within, inner, depth, |comp| comp.has_service);
                    let (comp, prop) = self.others[0];
                    let provide = View::ProvideService {
                        service: self.shared,
                        value: Provided {
                            comp,
                            props: vec![(prop, self.view_code(Of::Int, &within))],
                        },
                        body: inner,
                    };
                    self.b.view(s.comp, body, provide);
                }
                self.user(s, body, depth, |comp| comp.contexts.contains(&context));
                View::ProvideContext {
                    context,
                    value,
                    body,
                }
            }
            16 => {
                let (comp, prop) = self.others[self.c.below(self.others.len())];
                let props = vec![(prop, self.view_code(Of::Int, s))];
                let body = self.b.block(s.comp, s.block);
                self.inside(s, body, &[], depth);
                self.user(s, body, depth, |comp| comp.has_service);
                View::ProvideService {
                    service: self.shared,
                    value: Provided { comp, props },
                    body,
                }
            }
            _ => self.load_view(s, depth),
        })
    }

    fn matching(&mut self, s: &Scope, depth: usize) -> View {
        let is_shape = self.c.once_in(2);
        let value = self.view_code(if is_shape { Of::Shape } else { Of::Int }, s);
        let mut arms = Vec::new();
        for at in 0..3 {
            let body = self.b.block(s.comp, s.block);
            let mut bound = Vec::new();
            let mut bind = |make: &mut Self, of| {
                let (pattern, cell) = make.bind(of, s, body, CellKind::Bound);
                bound.push((of, cell));
                pattern
            };
            let pattern = match (at, is_shape) {
                (2, _) => Pattern::Any,
                (0, true) => Pattern::Variant(1, vec![bind(self, Of::Int)]),
                (_, true) => {
                    let first = bind(self, Of::Int);
                    Pattern::Variant(2, vec![first, bind(self, Of::Str)])
                }
                (0, false) => Pattern::Const(Const::Int(self.c.below(6) as i128)),
                (_, false) => bind(self, Of::Int),
            };
            let guard = match (at, is_shape) {
                (1, false) => true,
                (0 | 1, _) => self.c.once_in(3),
                _ => false,
            };
            let guard = guard.then(|| {
                let inner = s.inside(body, &bound);
                self.view_code(Of::Bool, &inner)
            });
            self.inside(s, body, &bound, depth);
            arms.push(ViewArm {
                pattern,
                guard,
                body,
            });
        }
        View::Match {
            value,
            arms,
            span: Span::default(),
        }
    }

    fn load_view(&mut self, s: &Scope, depth: usize) -> View {
        let load = s.cells.iter().rev().find(|(of, _)| *of == Of::Load);
        let Some((_, load)) = load.copied() else {
            return self.text(s);
        };
        let ready = self.b.block(s.comp, s.block);
        let (pattern, x) = self.bind(Of::Int, s, ready, CellKind::Bound);
        self.inside(s, ready, &[(Of::Int, x)], depth);
        let other = self.b.block(s.comp, s.block);
        self.inside(s, other, &[], depth);
        let arm = |pattern, body| ViewArm {
            pattern,
            guard: None,
            body,
        };
        View::Match {
            value: Code::constant(cell(load, self.t.load)),
            arms: vec![
                arm(Pattern::Variant(2, vec![pattern]), ready),
                arm(Pattern::Any, other),
            ],
            span: Span::default(),
        }
    }

    fn each(&mut self, s: &Scope, depth: usize) -> View {
        let body = self.b.block(s.comp, s.block);
        let (pattern, x) = self.bind(Of::Int, s, body, CellKind::Item);
        let is_range = self.c.once_in(4);
        let iter = if is_range {
            let ends = self.b.tuple(&[T::INT, T::INT]);
            self.code(|build| {
                let parts = vec![int(0), build.expr(Of::Int, s, 2)];
                make(ExprKind::Tuple(parts), ends)
            })
        } else {
            self.view_code(Of::Ints, s)
        };
        let key = match self.c.below(4) {
            0 => None,
            1 | 2 => Some(Code::constant(cell(x, T::INT))),
            _ => {
                let inner = s.inside(body, &[(Of::Int, x)]);
                Some(self.view_code(Of::Int, &inner))
            }
        };
        self.inside(s, body, &[(Of::Int, x)], depth);
        View::For {
            iter,
            range: is_range.then_some(true),
            pattern,
            key,
            body,
            span: Span::default(),
        }
    }

    /// An instance of one of the components made before.
    fn comp(&mut self, s: &Scope, depth: usize) -> View {
        let Some(at) = self.c.below(self.comps.len() + 1).checked_sub(1) else {
            return self.text(s);
        };
        self.instance(at, s, depth)
    }

    /// Something that uses what is provided for a block, if there is such a component.
    fn user(&mut self, s: &Scope, block: BlockId, depth: usize, uses: impl Fn(&Comp) -> bool) {
        let comps = self.comps.iter().enumerate();
        let fitting: Vec<usize> = comps
            .filter(|(_, comp)| uses(comp))
            .map(|(at, _)| at)
            .collect();
        if let Some(at) = self.c.pick(&fitting).copied() {
            let view = self.instance(at, &s.inside(block, &[]), depth + 1);
            self.b.view(s.comp, block, view);
        }
    }

    fn instance(&mut self, at: usize, s: &Scope, depth: usize) -> View {
        let (comp, tells) = (self.comps[at].id, self.comps[at].tells);
        let props = self.comps[at].props.clone();
        let mut usage: CompUse = instance(comp, vec![]);
        for (of, cell) in props {
            let value = match of {
                Of::View => self.code(|make| make.view_value(s, depth)),
                Of::Shown if self.c.once_in(2) => {
                    let block = self.b.block(s.comp, s.block);
                    let (_, x) = self.bind(Of::Int, s, block, CellKind::SlotParam);
                    self.inside(s, block, &[(Of::Int, x)], depth);
                    Code::constant(make(ExprKind::ViewBlock(block), self.t.shown))
                }
                _ => self.view_code(of, s),
            };
            usage.props.push((cell, value));
        }
        if tells && self.c.once_in(2) {
            let func = self.func(s, &[], &[T::INT], T::VOID, |make, s, _| make.acts(s, 1));
            usage.handlers.push(Handler {
                event: HandlerEvent::Comp(0),
                func,
                span: Span::default(),
            });
        }
        if self.c.once_in(3) {
            usage.outer = self.attrs(s);
        }
        if self.c.once_in(5) {
            usage.outer_rules.push(self.rule(s));
        }
        View::Comp(Box::new(usage))
    }

    /// A value of type `View` in the views of a component.
    fn view_value(&mut self, s: &Scope, depth: usize) -> Expr {
        match self.c.below(4) {
            0 => {
                let text = self.expr(Of::Str, s, 1);
                convert(Conversion::TextView, text, T::VIEW)
            }
            1 => {
                let block = self.b.block(s.comp, s.block);
                // The block has code of its own.
                self.code(|make| {
                    make.inside(s, block, &[], depth);
                    string("")
                });
                make(ExprKind::ViewBlock(block), T::VIEW)
            }
            2 if depth < DEEPEST => {
                let cond = self.expr(Of::Bool, s, 1);
                let then = self.view_value(s, depth + 1);
                if_else(cond, then, self.view_value(s, depth + 1))
            }
            _ => self.expr(Of::View, s, 2),
        }
    }
}
