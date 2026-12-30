//! Styles mean the same as the attributes and rules that they are made from.

mod common;

use common::{ROOT, generate::Rng, text_node};
use mosaic_abi::{EventId, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::{Idx, IndexVec, Span};
use mosaic_ir::{
    builder::*,
    style::{Cond, Layer, Source, Style, StyleValue, Styles, TooManySlots},
    *,
};

type T = TypeTable;

fn attr(prop: PropId, value: Expr) -> Attr {
    Attr::constant(prop, value)
}

fn when(cond: StyleCond, attrs: Vec<Attr>) -> Rule {
    Rule { cond, attrs }
}

fn code(e: Expr) -> StyleCond {
    StyleCond::Code(Code::constant(e))
}

const HOVERED: StyleCond = StyleCond::Interaction(Interaction::Hovered);

/// The styles of a program that didn't go through `mono`. The nodes here aren't in the program, so nothing is known about what is around them.
/// `passed.rs` is about that.
fn styles_of(program: &Program) -> Styles {
    let mut program = program.clone();
    text::record(&mut program);
    Styles::for_queries(&program)
}

/// A program with a component `Card`, its cells, and a component `Page` that uses it.
struct Fixture {
    b: Builder,
    card: CompId,
    open: Expr,
    size: Expr,
    /// Of type `px?`.
    limit: Expr,
    maybe_px: TyId,
    accent: Expr,
}

fn fixture() -> Fixture {
    let mut b = Builder::new();
    let card = b.component("Card");
    let maybe_px = b.optional(T::PX);
    let open = b.prop(card, "open", T::BOOL, None);
    let size = b.prop(card, "size", T::PX, None);
    let limit = b.prop(card, "limit", maybe_px, None);
    let accent = b.program.tokens.push(Token {
        name: "color.accent".into(),
        ty: T::COLOR,
        derived: None,
    });
    Fixture {
        b,
        card,
        open: cell(open, T::BOOL),
        size: cell(size, T::PX),
        limit: cell(limit, maybe_px),
        maybe_px,
        accent: make(ExprKind::Token(accent), T::COLOR),
    }
}

fn bare(attrs: Vec<Attr>, rules: Vec<Rule>) -> Node {
    Node {
        kind: NodeKind::Box,
        attrs,
        rules,
        ..text_node(Code::constant(string("")))
    }
}

/// Text of the style of a node, and of the same attributes and rules given in a call.
#[track_caller]
fn shows(f: &Fixture, node: &Node, own: &str, outer: &str) {
    let program = &f.b.program;
    let mut styles = styles_of(program);
    let layer = styles.node(program, node).unwrap();
    assert_eq!(
        styles.show(program, Some(f.card), &layer).trim(),
        own.trim()
    );
    let usage = CompUse {
        outer: node.attrs.clone(),
        outer_rules: node.rules.clone(),
        outer_handlers: node.handlers.clone(),
        ..instance(f.card, vec![])
    };
    let layer = styles.outer(program, &usage).unwrap().unwrap();
    assert_eq!(
        styles.show(program, Some(f.card), &layer).trim(),
        outer.trim()
    );
}

#[test]
fn constants_tokens_and_slots() {
    let f = fixture();
    let node = bare(
        vec![
            attr(PropId::PadTop, px(8.0)),
            attr(PropId::Color, f.accent.clone()),
            attr(PropId::MaxWidth, f.size.clone()),
        ],
        vec![
            when(HOVERED, vec![attr(PropId::PadTop, px(9.0))]),
            when(
                StyleCond::All(vec![
                    StyleCond::Not(Box::new(code(f.open.clone()))),
                    StyleCond::Any(vec![StyleCond::Dark, HOVERED]),
                    StyleCond::WindowWidth(Some(600.0), None),
                ]),
                vec![
                    attr(PropId::Opacity, float(0.5)),
                    attr(PropId::Clip, f.open.clone()),
                ],
            ),
        ],
    );
    let same = "\
max_width: $0
pad_top: 8.0px
color: color.accent
when hovered { pad_top: 9.0px }
when !$1 && (dark || hovered) && window.width in 600..<inf { opacity: 0.5  clip: $1 }
$0 as F32 = @size
$1 as Bool = @open";
    shows(&f, &node, same, same);
}

/// A scene has one value for each token, by its type, and any type can give numbers.
#[test]
fn a_token_for_numbers_has_a_slot() {
    let f = fixture();
    let node = bare(
        vec![
            attr(PropId::Color, f.accent.clone()),
            attr(PropId::Material, f.accent.clone()),
        ],
        vec![],
    );
    let same = "\
color: color.accent
material: $0
$0 as Numbers = color.accent";
    shows(&f, &node, same, same);
}

/// `enter` and `exit` have different motions when the transition says none, so the same code has a slot for each.
#[test]
fn coming_and_leaving_are_different() {
    let f = fixture();
    let node = bare(
        vec![
            attr(PropId::Enter, f.size.clone()),
            attr(PropId::Exit, f.size.clone()),
            attr(PropId::PadTop, f.size.clone()),
            attr(PropId::PadEnd, f.size.clone()),
        ],
        vec![],
    );
    let same = "\
pad_top: $2
pad_end: $2
enter: $0
exit: $1
$0 as Transition = @size
$1 as Transition = @size
$2 as F32 = @size";
    shows(&f, &node, same, same);
}

#[test]
fn optionals() {
    let mut f = fixture();
    let some = f.b.optional(T::PX);
    let some = make(ExprKind::Some(Box::new(px(3.0))), some);
    let none = make(ExprKind::None, f.maybe_px);
    let wrapped = convert(Conversion::Wrap, f.size.clone(), f.maybe_px);
    let node = bare(
        vec![
            attr(PropId::PadTop, some),
            attr(PropId::PadEnd, none.clone()),
            attr(PropId::PadStart, wrapped),
            attr(PropId::MaxWidth, f.limit.clone()),
        ],
        vec![when(
            HOVERED,
            vec![
                attr(PropId::PadTop, none),
                attr(PropId::PadStart, px(1.0)),
                attr(PropId::MaxWidth, f.limit.clone()),
            ],
        )],
    );
    shows(
        &f,
        &node,
        // Below is only the default, which is what an unset slot means.
        "\
max_width: $1
pad_top: 3.0px
pad_start: $0
when hovered { pad_start: 1.0px }
when hovered && $3 { max_width: $2 }
$0 as F32 = @size
$1 as F32 = @limit
$2 as F32, some $3 = @limit",
        "\
pad_top: 3.0px
pad_start: $0
when $2 { max_width: $1 }
when hovered { pad_start: 1.0px }
when hovered && $2 { max_width: $1 }
$0 as F32 = @size
$1 as F32, some $2 = @limit",
    );
}

#[test]
fn constant_conditions() {
    let f = fixture();
    let node = bare(
        vec![attr(PropId::PadTop, px(1.0))],
        vec![
            when(
                code(boolean(true)),
                vec![attr(PropId::PadTop, px(2.0)), attr(PropId::PadEnd, px(3.0))],
            ),
            // Its value is still evaluated.
            when(
                StyleCond::All(vec![HOVERED, code(boolean(false))]),
                vec![attr(PropId::PadTop, f.size.clone())],
            ),
            when(HOVERED, vec![attr(PropId::PadTop, px(4.0))]),
            when(
                StyleCond::Any(vec![
                    HOVERED,
                    StyleCond::Not(Box::new(code(boolean(false)))),
                ]),
                vec![attr(PropId::PadTop, px(5.0))],
            ),
        ],
    );
    let same = "\
pad_top: 2.0px
pad_end: 3.0px
when hovered { pad_top: 4.0px }
when true { pad_top: 5.0px }
$0 as F32 = @size";
    shows(&f, &node, same, same);
}

#[test]
fn width_of_the_caller() {
    let mut f = fixture();
    let rule = when(
        StyleCond::SelfWidth(None, Some(600.0)),
        vec![attr(PropId::PadTop, px(4.0))],
    );
    let node = bare(vec![], vec![rule]);
    let native = "when self.width in -inf..<600 { pad_top: 4.0px }";
    shows(&f, &node, native, native);
    // The scene watches the size of the card, so it would take that one.
    let card = f.card;
    f.b.cell(card, "width", T::PX, CellKind::SelfWidth);
    let slot = "when $0 { pad_top: 4.0px }\n$0 as Bool = self.width in -inf..<600";
    shows(&f, &node, native, slot);
    // Also if it is the root view of what is called.
    let page = f.b.component("Page");
    let inner = View::Comp(Box::new(instance(card, vec![])));
    f.b.view(page, ROOT, inner);
    f.card = page;
    shows(&f, &node, native, slot);
    let styles = styles_of(&f.b.program);
    assert!(styles.uses_size(card) && !styles.uses_size(page));
    assert!(styles.uses_width(card) && !styles.uses_height(card));
}

#[test]
fn events_of_the_view_and_its_gestures() {
    let mut f = fixture();
    let func =
        f.b.method(f.card, ROOT, "nothing", &[], T::VOID, |_| steps(vec![]));
    let handler = |event| Handler {
        event,
        func,
        span: Span::default(),
    };
    let swipe = f.b.component("Swipe");
    let phase = f.b.cell(swipe, "phase", T::INT, CellKind::Item);
    let down = handler(HandlerEvent::Scene(EventId::PointerDown));
    let moved = handler(HandlerEvent::Scene(EventId::PointerMove));
    f.b.program.comps[swipe].kind = CompKind::Gesture {
        phase,
        phases: vec![vec![down], vec![moved]],
    };
    let mut node = bare(vec![], vec![]);
    node.handlers = vec![
        handler(HandlerEvent::Scene(EventId::Click)),
        handler(HandlerEvent::Comp(3)),
    ];
    shows(&f, &node, "on click", "on click");
    node.gestures = vec![instance(swipe, vec![])];
    let mut styles = styles_of(&f.b.program);
    let layer = styles.node(&f.b.program, &node).unwrap();
    let events: Vec<EventId> = layer.events.iter().collect();
    assert_eq!(
        events,
        [EventId::Click, EventId::PointerDown, EventId::PointerMove]
    );
}

#[test]
fn equal_styles_are_shared() {
    let f = fixture();
    let program = &f.b.program;
    let mut styles = styles_of(program);
    let mut id = |attrs: Vec<Attr>| {
        let node = bare(attrs, vec![]);
        let id = styles.node(program, &node).unwrap().style;
        (id, styles.list().len())
    };
    let top = |v: f64| attr(PropId::PadTop, px(v));
    let end = |v: Expr| attr(PropId::PadEnd, v);
    let (first, _) = id(vec![top(0.0), end(f.size.clone())]);
    // Neither the order nor what a slot is computed from makes a difference.
    let computed = mul(f.size.clone(), float(2.0));
    assert_eq!(id(vec![end(computed), top(0.0)]), (first, 1));
    assert_eq!(id(vec![top(-0.0), end(f.size.clone())]).1, 2);
    assert_eq!(id(vec![top(f64::NAN)]).1, 3);
    assert_eq!(id(vec![top(f64::NAN)]).1, 3);
    assert_eq!(id(vec![]).1, 4);
}

#[test]
fn too_many_slots() {
    let f = fixture();
    let program = &f.b.program;
    let with = |count: usize| {
        let rule = |i: usize| {
            let value = add(f.size.clone(), px(i as f64));
            when(HOVERED, vec![attr(PropId::PadTop, value)])
        };
        let node = bare(vec![], (0..count).map(rule).collect());
        let mut styles = styles_of(program);
        styles.node(program, &node).map(|layer| {
            assert_eq!(styles[layer.style].slots(), count);
        })
    };
    assert_eq!(with(256), Ok(()));
    let span = Span::default();
    assert_eq!(with(257), Err(TooManySlots { span }));
}

// Random styles

#[derive(Clone, Debug)]
enum V {
    Bool(bool),
    Int(i128),
    /// As bits.
    Float(u64),
    Color(u32),
    None,
    Some(Box<V>),
}

impl PartialEq for V {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Color(a), Self::Color(b)) => a == b,
            (Self::None, Self::None) => true,
            (Self::Some(a), Self::Some(b)) => a == b,
            _ => false,
        }
    }
}

/// What a node is in.
struct World {
    cells: Vec<V>,
    tokens: Vec<V>,
    interactions: Vec<Interaction>,
    dark: bool,
    reduced: bool,
    can_hover: bool,
    window: f32,
    /// Width of the instance that a layer belongs to, by layer.
    widths: Vec<f32>,
    /// Width that the scene takes for the node.
    scene_width: f32,
}

impl World {
    fn eval(&self, e: &Expr) -> V {
        match &e.kind {
            ExprKind::Const(Const::Bool(b)) => V::Bool(*b),
            ExprKind::Const(Const::Int(i)) => V::Int(*i),
            ExprKind::Const(Const::Float(f)) => V::Float(f.to_bits()),
            ExprKind::Const(Const::Color(c)) => V::Color(*c),
            ExprKind::Cell(id) => self.cells[id.index()].clone(),
            ExprKind::Token(id) => self.tokens[id.index()].clone(),
            ExprKind::None => V::None,
            ExprKind::Some(v) | ExprKind::Convert(Conversion::Wrap, v) => {
                V::Some(Box::new(self.eval(v)))
            }
            ExprKind::Unary(UnaryOp::Not, v) => V::Bool(self.eval(v) == V::Bool(false)),
            ExprKind::If(cond, then, or_else) => {
                let chosen = if self.eval(cond) == V::Bool(true) {
                    then
                } else {
                    or_else.as_ref().unwrap()
                };
                self.eval(chosen)
            }
            other => panic!("not made here: {other:?}"),
        }
    }

    fn within(width: f32, from: Option<f64>, below: Option<f64>) -> bool {
        let width = f64::from(width);
        from.is_none_or(|from| width >= from) && below.is_none_or(|below| width < below)
    }

    /// As the specification has it.
    fn directly(&self, cond: &StyleCond, layer: usize) -> bool {
        match cond {
            StyleCond::Interaction(what) => self.interactions.contains(what),
            StyleCond::Dark => self.dark,
            StyleCond::ReducedMotion => self.reduced,
            StyleCond::CanHover => self.can_hover,
            StyleCond::SelfWidth(from, below) => Self::within(self.widths[layer], *from, *below),
            StyleCond::WindowWidth(from, below) => Self::within(self.window, *from, *below),
            StyleCond::Code(code) => self.eval(&code.expr) == V::Bool(true),
            StyleCond::Not(c) => !self.directly(c, layer),
            StyleCond::All(cs) => cs.iter().all(|c| self.directly(c, layer)),
            StyleCond::Any(cs) => cs.iter().any(|c| self.directly(c, layer)),
        }
    }

    /// The value of a property in a list of attributes, if it has one there.
    fn given(&self, attrs: &[Attr], prop: PropId) -> Option<V> {
        let attr = attrs.iter().find(|a| a.prop == prop)?;
        match self.eval(&attr.value.expr) {
            V::None => None,
            V::Some(v) => Some(*v),
            v => Some(v),
        }
    }

    fn expected(&self, layers: &[(Vec<Attr>, Vec<Rule>)], prop: PropId) -> Option<V> {
        layers
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, (attrs, rules))| {
                (rules.iter().rev())
                    .filter(|rule| self.directly(&rule.cond, i))
                    .find_map(|rule| self.given(&rule.attrs, prop))
                    .or_else(|| self.given(attrs, prop))
            })
    }

    /// Values of the slots of a layer. `None` is unset.
    fn slots(&self, layer: &Layer<'_>, index: usize) -> Vec<Option<V>> {
        let mut values = vec![None; 256];
        for slot in &layer.slots {
            let value = match slot.source {
                Source::Code { expr, .. } => self.eval(expr),
                Source::SelfWidth(range) => V::Bool(range.contains(self.widths[index])),
            };
            let value = match value {
                V::None => None,
                V::Some(v) => Some(*v),
                v => Some(v),
            };
            if let Some(some) = slot.some {
                values[usize::from(some)] = Some(V::Bool(value.is_some()));
            }
            values[usize::from(slot.index)] = value;
        }
        values
    }

    /// As the scene does it.
    fn holds(&self, cond: &Cond, slots: &[Option<V>]) -> bool {
        match cond {
            Cond::Interaction(what) => self.interactions.contains(what),
            Cond::Dark => self.dark,
            Cond::ReducedMotion => self.reduced,
            Cond::CanHover => self.can_hover,
            Cond::SelfWidth(range) => range.contains(self.scene_width),
            Cond::WindowWidth(range) => range.contains(self.window),
            Cond::Slot(i) => slots[usize::from(*i)] == Some(V::Bool(true)),
            Cond::Not(c) => !self.holds(c, slots),
            Cond::All(cs) => cs.iter().all(|c| self.holds(c, slots)),
            Cond::Any(cs) => cs.iter().any(|c| self.holds(c, slots)),
        }
    }

    fn found(&self, layers: &[(&Style, Vec<Option<V>>)], prop: PropId) -> Option<V> {
        let entries = layers.iter().flat_map(|(style, slots)| {
            let base = style.base.iter();
            let holding = style.rules.iter().filter(|r| self.holds(&r.cond, slots));
            base.chain(holding.flat_map(|r| &r.values))
                .map(move |e| (e, slots))
        });
        let mut entries = entries.filter(|((p, _), _)| *p == prop);
        let ((_, value), slots) = entries.next_back()?;
        let value = match value {
            StyleValue::Const(c) => self.eval(c.expr()),
            StyleValue::Token(id) => self.tokens[id.index()].clone(),
            StyleValue::Slot(i) => return slots[usize::from(*i)].clone(),
        };
        match value {
            V::None => None,
            V::Some(v) => Some(*v),
            v => Some(v),
        }
    }
}

const PROPS: [(PropId, usize); 6] = [
    (PropId::PadTop, 0),
    (PropId::Opacity, 0),
    (PropId::Color, 1),
    (PropId::BorderTopColor, 1),
    (PropId::Clip, 2),
    (PropId::MaxLines, 3),
];

/// Makes expressions, attributes and rules.
struct Maker {
    rng: Rng,
    /// The type of each class of properties, and of an optional of it.
    types: Vec<(TyId, TyId)>,
    cells: IndexVec<CellId, TyId>,
    tokens: Vec<TyId>,
}

impl Maker {
    fn constant(&mut self, ty: TyId) -> Expr {
        let n = self.rng.below(4);
        match ty {
            T::FLOAT => float(n as f64),
            T::COLOR => color(n as u32),
            T::BOOL => boolean(n > 1),
            _ => int(n as i32),
        }
    }

    fn value(&mut self, ty: TyId, depth: usize) -> Expr {
        let cells: Vec<CellId> = self
            .cells
            .indices()
            .filter(|c| self.cells[*c] == ty)
            .collect();
        let tokens: Vec<usize> = (0..self.tokens.len())
            .filter(|t| self.tokens[*t] == ty)
            .collect();
        match self.rng.below(5) {
            0 | 1 if !cells.is_empty() => cell(cells[self.rng.below(cells.len())], ty),
            2 if !tokens.is_empty() => {
                let id = TokenId::new(tokens[self.rng.below(tokens.len())]);
                make(ExprKind::Token(id), ty)
            }
            3 if depth > 0 => {
                let cond = self.value(T::BOOL, depth - 1);
                if_else(cond, self.any(ty, depth - 1), self.any(ty, depth - 1))
            }
            4 if ty == T::BOOL && depth > 0 => {
                let inner = self.value(ty, depth - 1);
                unary(UnaryOp::Not, inner)
            }
            _ => self.plain(ty, depth),
        }
    }

    /// Something of a type that can be optional, without looking at anything.
    fn plain(&mut self, ty: TyId, depth: usize) -> Expr {
        let Some((inner, _)) = self
            .types
            .iter()
            .find(|(_, optional)| *optional == ty)
            .copied()
        else {
            return self.constant(ty);
        };
        match self.rng.below(3) {
            0 => make(ExprKind::None, ty),
            1 => {
                let inner = self.value(inner, depth);
                make(ExprKind::Some(Box::new(inner)), ty)
            }
            _ => {
                let inner = self.value(inner, depth);
                convert(Conversion::Wrap, inner, ty)
            }
        }
    }

    fn any(&mut self, ty: TyId, depth: usize) -> Expr {
        if self.rng.below(2) == 0 {
            self.plain(ty, depth)
        } else {
            self.value(ty, depth)
        }
    }

    fn attrs(&mut self) -> Vec<Attr> {
        let mut attrs = Vec::new();
        let start = self.rng.below(PROPS.len());
        for i in 0..self.rng.below(PROPS.len()) {
            let (prop, class) = PROPS[(start + i * 5) % PROPS.len()];
            let (plain, optional) = self.types[class];
            let ty = if self.rng.below(2) == 0 {
                plain
            } else {
                optional
            };
            attrs.push(attr(prop, self.any(ty, 2)));
        }
        attrs
    }

    fn width(&mut self) -> Option<f64> {
        (self.rng.below(3) > 0).then(|| self.rng.below(5) as f64 * 100.0)
    }

    fn cond(&mut self, depth: usize) -> StyleCond {
        let (from, below) = (self.width(), self.width());
        match self.rng.below(if depth == 0 { 7 } else { 10 }) {
            0 => HOVERED,
            1 => StyleCond::Interaction(Interaction::Pressed),
            2 => StyleCond::Dark,
            3 => StyleCond::ReducedMotion,
            4 => StyleCond::SelfWidth(from, below),
            5 => StyleCond::WindowWidth(from, below),
            6 => code(self.value(T::BOOL, 2)),
            7 => StyleCond::Not(Box::new(self.cond(depth - 1))),
            n => {
                let parts = (0..self.rng.below(4))
                    .map(|_| self.cond(depth - 1))
                    .collect();
                if n == 8 {
                    StyleCond::All(parts)
                } else {
                    StyleCond::Any(parts)
                }
            }
        }
    }

    fn layer(&mut self) -> (Vec<Attr>, Vec<Rule>) {
        let attrs = self.attrs();
        let rules = (0..self.rng.below(5))
            .map(|_| when(self.cond(2), self.attrs()))
            .collect();
        (attrs, rules)
    }

    fn world(&mut self, card_uses_size: bool) -> World {
        let types: Vec<TyId> = self.cells.raw.clone();
        let cells = types.into_iter().map(|ty| self.known(ty)).collect();
        let types = self.tokens.clone();
        let tokens = types.into_iter().map(|ty| self.known(ty)).collect();
        let interactions = [Interaction::Hovered, Interaction::Pressed];
        let widths: Vec<f32> = (0..3).map(|_| self.rng.below(5) as f32 * 100.0).collect();
        World {
            cells,
            tokens,
            interactions: interactions
                .into_iter()
                .filter(|_| self.rng.below(2) == 0)
                .collect(),
            dark: self.rng.below(2) == 0,
            reduced: self.rng.below(2) == 0,
            can_hover: self.rng.below(2) == 0,
            window: self.rng.below(5) as f32 * 100.0,
            // The nearest component outward that uses its size.
            scene_width: widths[usize::from(!card_uses_size)],
            widths,
        }
    }

    fn known(&mut self, ty: TyId) -> V {
        let optional = self
            .types
            .iter()
            .find(|(_, optional)| *optional == ty)
            .copied();
        let e = match optional {
            Some(_) if self.rng.below(2) == 0 => return V::None,
            Some((inner, _)) => {
                let inner = self.constant(inner);
                make(ExprKind::Some(Box::new(inner)), ty)
            }
            None => self.constant(ty),
        };
        let nothing = World {
            cells: vec![],
            tokens: vec![],
            interactions: vec![],
            dark: false,
            reduced: false,
            can_hover: false,
            window: 0.0,
            widths: vec![],
            scene_width: 0.0,
        };
        nothing.eval(&e)
    }
}

/// A node with a call around it and another call around that one, each with attributes and rules.
#[test]
fn random_styles_mean_the_same() {
    let mut slots = 0;
    let mut maybe = 0;
    for seed in 0..3000 {
        let mut b = Builder::new();
        let types: Vec<(TyId, TyId)> = [T::FLOAT, T::COLOR, T::BOOL, T::INT]
            .into_iter()
            .map(|ty| (ty, b.optional(ty)))
            .collect();
        // `Page` calls `Section`, whose root view is a `Card`. All three have the same cells here, so that codes can be made without thinking of it.
        let comps = ["Card", "Section", "Page"].map(|name| b.component(name));
        let mut all = IndexVec::new();
        for (plain, optional) in &types {
            for ty in [plain, optional] {
                all.push(*ty);
            }
        }
        let mut maker = Maker {
            rng: Rng::new(seed),
            types,
            tokens: all.raw.clone(),
            cells: all,
        };
        for ty in &maker.tokens {
            b.program.tokens.push(Token {
                name: "token".into(),
                ty: *ty,
                derived: None,
            });
        }
        for comp in comps {
            for ty in &maker.cells {
                b.prop(comp, "cell", *ty, None);
            }
        }
        let card_uses_size = maker.rng.below(2) == 0;
        if card_uses_size {
            b.cell(comps[0], "height", T::PX, CellKind::SelfHeight);
        }
        let layers: Vec<_> = (0..3).map(|_| maker.layer()).collect();
        let card = Node {
            attrs: layers[0].0.clone(),
            rules: layers[0].1.clone(),
            is_root: true,
            ..bare(vec![], vec![])
        };
        let usage = |comp, layer: &(Vec<Attr>, Vec<Rule>)| CompUse {
            outer: layer.0.clone(),
            outer_rules: layer.1.clone(),
            ..instance(comp, vec![])
        };
        let calls = [usage(comps[0], &layers[1]), usage(comps[1], &layers[2])];
        b.view(comps[0], ROOT, View::Node(Box::new(card.clone())));
        b.view(comps[1], ROOT, View::Comp(Box::new(calls[0].clone())));
        b.view(comps[2], ROOT, View::Comp(Box::new(calls[1].clone())));
        let program = b.program;

        let mut styles = styles_of(&program);
        // Whichever of these instances uses its size, its root node is the same, and so is the width.
        let watched = comps.map(|comp| styles.uses_size(comp));
        assert!(watched[0] || !card_uses_size);
        let mut split = vec![styles.node(&program, &card).unwrap()];
        for call in &calls {
            split.extend(styles.outer(&program, call).unwrap());
        }
        let given: Vec<usize> = std::iter::once(0)
            .chain((1..3).filter(|i| !layers[*i].0.is_empty() || !layers[*i].1.is_empty()))
            .collect();
        assert_eq!(given.len(), split.len());
        for (i, layer) in split.iter().enumerate() {
            let style = &styles[layer.style];
            assert!(style.base.is_sorted_by(|a, b| a.0 < b.0));
            for rule in &style.rules {
                assert!(!rule.values.is_empty() && rule.values.is_sorted_by(|a, b| a.0 < b.0));
            }
            assert!(style.slots() <= layer.slots.len() * 2);
            slots += layer.slots.len();
            maybe += layer.slots.iter().filter(|s| s.some.is_some()).count();
            assert!(i > 0 || layer.slots.iter().all(|s| s.kind != ValueKind::Str));
        }
        for _ in 0..40 {
            let mut world = maker.world(true);
            // One node, one width; the page around the section has another one only if the section isn't its root view, which the next test has.
            world.widths = vec![world.widths[0]; 3];
            world.scene_width = world.widths[0];
            check(&world, &styles, &split, &given, &layers, seed);
        }
    }
    assert!(
        slots > 10_000 && maybe > 1000,
        "{slots} slots, {maybe} of optionals"
    );
}

#[track_caller]
fn check(
    world: &World,
    styles: &Styles,
    split: &[Layer<'_>],
    given: &[usize],
    layers: &[(Vec<Attr>, Vec<Rule>)],
    seed: u64,
) {
    let applied: Vec<(&Style, Vec<Option<V>>)> = split
        .iter()
        .zip(given)
        .map(|(layer, i)| (&styles[layer.style], world.slots(layer, *i)))
        .collect();
    for (prop, _) in PROPS {
        let (found, expected) = (world.found(&applied, prop), world.expected(layers, prop));
        assert_eq!(found, expected, "{prop:?} in the program of seed {seed}");
    }
}

/// A call somewhere inside a component that uses its size, of one that may do so too.
#[test]
fn random_widths_mean_the_same() {
    for seed in 0..1000 {
        let mut b = Builder::new();
        let types: Vec<(TyId, TyId)> = [T::FLOAT, T::COLOR, T::BOOL, T::INT]
            .into_iter()
            .map(|ty| (ty, b.optional(ty)))
            .collect();
        let comps = ["Card", "Page"].map(|name| b.component(name));
        let mut maker = Maker {
            rng: Rng::new(seed),
            types,
            tokens: vec![],
            cells: IndexVec::new(),
        };
        if maker.rng.below(2) == 0 {
            b.cell(comps[0], "height", T::PX, CellKind::SelfHeight);
        }
        let layers = [maker.layer(), maker.layer()];
        let card = bare(layers[0].0.clone(), layers[0].1.clone());
        let call = CompUse {
            outer: layers[1].0.clone(),
            outer_rules: layers[1].1.clone(),
            ..instance(comps[0], vec![])
        };
        b.view(comps[0], ROOT, View::Node(Box::new(card.clone())));
        let around = common::column(vec![View::Comp(Box::new(call.clone()))]);
        b.view(comps[1], ROOT, View::Node(Box::new(around)));
        let program = b.program;
        let mut styles = styles_of(&program);
        let mut split = vec![styles.node(&program, &card).unwrap()];
        split.extend(styles.outer(&program, &call).unwrap());
        let given = &[0, 1][..split.len()];
        for _ in 0..40 {
            let world = maker.world(styles.uses_size(comps[0]));
            check(&world, &styles, &split, given, &layers, seed);
        }
    }
}
