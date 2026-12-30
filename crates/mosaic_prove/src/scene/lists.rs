//! Views that are there more than once.

use mosaic_ir::{Ty, TyId};
use mosaic_solver::{Formula, Rational, Term};

use super::{At, Foreign, Layer, Seen, Settings};
use crate::boxes::{Cases, Child, Content, Ext, Limit, NodeId, Style};
use crate::exec::{Ask, Issue, IssueKind, Leaf, Machine, Origin};
use crate::math::{Cx, LooseId, Range, is_false};
use crate::value::Value;
use mosaic_abi::{Align, NodeKind, Sticky};

/// The most items that are written out one by one.
const MOST_WRITTEN: i64 = 32;

/// The most items that are written out if it isn't known how many there are.
const MOST_UNSURE: i64 = 4;

/// What a `for` goes through.
pub(crate) enum Items {
    /// A list or set, with the type of its items.
    List(Value, TyId),
    /// Entries of a map.
    Entries(Vec<Value>),
    /// Numbers from this one on.
    Numbers(Term, Term),
    /// Nothing is known about the items.
    Any(TyId),
}

impl Machine<'_> {
    pub(super) fn items_of(&mut self, value: Value, ty: TyId, range: Option<bool>) -> Items {
        if let Some(exclusive) = range {
            let int = mosaic_ir::TypeTable::INT;
            let (start, end) = (self.part(&value, 0, int), self.part(&value, 1, int));
            let (start, end) = (self.num(&start), self.num(&end));
            let end = if exclusive { end } else { end + 1 };
            return Items::Numbers(start, end);
        }
        match self.base(ty) {
            Ty::List(item) | Ty::Set(item) => Items::List(value, *item),
            _ => match self.settle(&value) {
                Value::Map(entries) => Items::Entries(
                    entries
                        .iter()
                        .map(|(key, value)| Value::parts(vec![key.clone(), value.clone()]))
                        .collect(),
                ),
                _ => Items::Any(mosaic_ir::TypeTable::ERROR),
            },
        }
    }

    fn item(&mut self, items: &Items, at: &Term) -> Value {
        match items {
            Items::List(list, ty) => self.item_at(list, at, *ty),
            Items::Entries(entries) => {
                let list = Value::list(entries.clone());
                self.item_at(&list, at, mosaic_ir::TypeTable::ERROR)
            }
            Items::Numbers(start, _) => Value::Num(start + at),
            Items::Any(ty) => self.any("an entry of a map", *ty),
        }
    }

    /// Shows something for every item.
    ///
    /// With a known number of items it is made that many times. Otherwise the items that a spec can talk about at the same time are singled
    /// out, as many as [`super::Scene::singled_out`] says. They can be any items of the list, in order. What is between them are groups of
    /// which only sums and extremes are known. So whatever holds for the ones that are singled out, whichever they are, holds for all.
    pub(super) fn repeat(
        &mut self,
        items: &Items,
        at: &At,
        mut show: impl FnMut(&mut Self, Value, &At),
    ) {
        let count = match items {
            Items::List(list, _) => self.count(list),
            Items::Entries(entries) => (entries.len() as i64).into(),
            Items::Numbers(start, end) => self.g.cx.positive(end - start),
            Items::Any(_) => {
                let why = self.g.cx.note("how many entries a map has");
                self.g.cx.loose_int(why, Range::from(0))
            }
        };
        let range = self.g.cx.range(&count);
        let limit = if count.as_constant().is_some() {
            MOST_WRITTEN
        } else {
            MOST_UNSURE
        };
        // An example has all of its items.
        let example = matches!(self.origin, Origin::Example(_));
        if let Some(most) = range.hi.as_ref().and_then(Rational::to_i64)
            && (most <= limit || example && count.as_constant().is_some())
        {
            for i in 0..most {
                let there = self.g.cx.lt(&i.into(), &count);
                let item = self.item(items, &i.into());
                let at = self.in_loop(&at.only(&there), &i.into());
                show(self, item, &at);
            }
            return;
        }
        let Some(parent) = at.parent else {
            self.not_followed(at, "a list that isn't inside of a view");
            return;
        };
        let singled = self.scene.singled_out.max(1) as i64;
        let mut groups = Vec::new();
        for _ in 0..=singled {
            groups.push(self.g.cx.int("items in between", Range::from(0)));
        }
        let others = self.g.cx.positive(&count - singled);
        let all: Term = groups.iter().cloned().sum();
        self.g.cx.fact(all.eq(others));
        let mut before = Term::zero();
        for (i, group) in groups.iter().enumerate() {
            // One item of the group, which stands for each of them.
            let some = self.g.cx.le(&1.into(), group);
            let inside = self.g.cx.int("an item in between", Range::from(0));
            self.g.cx.fact(some.clone().implies(inside.lt(group)));
            let position = &before + &inside;
            let item = self.item(items, &position);
            let first = self.g.node(parent).children.len();
            let like_at = At {
                when: Formula::TRUE,
                there: at.there.clone() & &some,
                ..self.in_loop(at, &position)
            };
            show(self, item, &like_at);
            self.group(parent, first, group, &(at.when.clone() & some), at);
            before += group;
            if i < singled as usize {
                let there = self.g.cx.lt(&(i as i64).into(), &count);
                let item = self.item(items, &before);
                let at = self.in_loop(&at.only(&there), &before);
                show(self, item, &at);
                before += Term::from(1);
            }
        }
    }

    fn in_loop(&mut self, at: &At, position: &Term) -> At {
        At {
            loops: format!("{}{}", at.loops, self.position(position)).into(),
            ..at.clone()
        }
    }

    /// Turns the last children of a node into a group of this many items like them.
    fn group(&mut self, parent: NodeId, first: usize, count: &Term, some: &Formula, at: &At) {
        let children = self.g.node_mut(parent).children.split_off(first);
        let mut like = Vec::new();
        let mut nested = false;
        for child in children {
            match child {
                Child::One(id) => {
                    let node = self.g.node_mut(id);
                    like.push((id, node.when.clone()));
                    node.when = some.clone() & &node.when;
                }
                Child::Rest(_) => nested = true,
            }
        }
        let mut count = self.g.cx.only_if(&at.when, count.clone());
        if nested {
            // Lists directly inside of items: any number of anything.
            let why = self.g.cx.note("a list directly inside of a list");
            let any = self.g.cx.loose_int(why, Range::from(0));
            self.g.cx.fact(count.eq(0).implies(any.eq(0)));
            count = any;
            let some = self.g.cx.le(&1.into(), &count);
            let id = self.foreign(some, parent, why, at);
            self.g.node_mut(parent).children.pop();
            like = vec![(id, Formula::TRUE)];
        }
        if !like.is_empty() {
            self.g.add_rest(parent, count, like);
        }
    }

    /// Any number of nodes of any size, given by whoever uses the component.
    pub(super) fn slot(&mut self, path: &str, at: &At) {
        let Some(parent) = at.parent else {
            self.not_followed(at, "a slot that isn't inside of a view");
            return;
        };
        let ty = mosaic_ir::TypeTable::ERROR;
        let known = self.settle_slot(path);
        let items = Items::List(known, ty);
        let why = self.g.cx.note(format!("what is passed as `{path}`"));
        self.repeat(&items, at, |m, _, at| {
            m.foreign(at.when.clone(), parent, why, at);
        });
    }

    /// The nodes that a slot has, as a list of nothing in particular.
    fn settle_slot(&mut self, path: &str) -> Value {
        if let Some(leaf) = self.leaf(path, None, Ask::Count) {
            let count = match leaf {
                Some(Leaf::Count(count)) => count,
                _ => 0,
            };
            return Value::list(vec![Value::Void; count.clamp(0, 1000) as usize]);
        }
        let ty = mosaic_ir::TypeTable::ERROR;
        self.unknown_list(path, ty, Formula::TRUE, None, None)
    }

    /// A node with any style and content.
    fn foreign(&mut self, when: Formula, parent: NodeId, why: LooseId, at: &At) -> NodeId {
        let path = format!("{}view{}", at.prefix, at.loops);
        let (style, content) = match &self.origin {
            Origin::Example(_) => {
                let [width, height] = ["width", "height"].map(|name| {
                    let ask = Ask::Number {
                        whole: false,
                        range: Range::from(0),
                    };
                    match self.leaf(&format!("{path}.{name}"), None, ask) {
                        Some(Some(Leaf::Number(size))) => size.into(),
                        _ => Term::zero(),
                    }
                });
                (box_of_size(width, height), Content::Nothing)
            }
            Origin::Unknown => {
                let mut style = any_style(&mut self.g.cx, why);
                if self.scene.passed_is_plain {
                    if !self.g.is_beside_others(parent) {
                        style.fill = Term::zero();
                    }
                    style.height = Cases::one(Ext::Px(self.g.cx.loose_real(why, Range::from(0))));
                    style.aspect = Term::zero();
                    style.sticky = Cases::one(Sticky::Off);
                    style.align_self = Cases::one(None);
                    (style.offset_x, style.offset_y) = (Term::zero(), Term::zero());
                    (style.offset_x_part, style.offset_y_part) = (Term::zero(), Term::zero());
                }
                (style, Content::Unknown)
            }
        };
        let seen = Seen {
            span: self.g.cx.at,
            scope: None,
            settings: Settings::default(),
            inherited: at.inherited.clone(),
            disabled: at.disabled.clone(),
            inert: at.inert.clone(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            interactions: Vec::new(),
            path: path.into(),
            foreign: Foreign::Passed,
            text: None,
        };
        let at = At {
            parent: Some(parent),
            when,
            ..at.clone()
        };
        self.add_node(NodeKind::Box, style, content, seen, &at)
    }

    /// A component that isn't looked into.
    pub(super) fn box_of_any_size(
        &mut self,
        at: &At,
        what: &str,
        path: &str,
        layers: &[Layer<'_>],
    ) {
        self.scene.hidden.push(Issue {
            when: at.there.clone(),
            span: self.g.cx.at,
            kind: IssueKind::Outside(what.into()),
        });
        let why = self.g.cx.note(what);
        let mut style = any_style(&mut self.g.cx, why);
        // What is written at the call counts, whatever the component does itself.
        let look = self.look(layers, path, at);
        let given = self.on_screen(at, |m| m.layout_style(NodeKind::Box, &look.settings));
        let set = |p| look.settings.is_always_set(p);
        use mosaic_abi::PropId as P;
        if set(P::Width) {
            style.width = given.width;
        }
        if set(P::Height) {
            style.height = given.height;
        }
        for (prop, own, given) in [
            (P::MinWidth, &mut style.min_width, given.min_width),
            (P::MaxWidth, &mut style.max_width, given.max_width),
            (P::MinHeight, &mut style.min_height, given.min_height),
            (P::MaxHeight, &mut style.max_height, given.max_height),
        ] {
            if set(prop) || set(super::style::size_of(prop)) {
                *own = given;
            }
        }
        if set(P::Fill) {
            style.fill = given.fill;
        }
        let seen = Seen {
            span: self.g.cx.at,
            scope: None,
            settings: look.settings,
            inherited: at.inherited.clone(),
            disabled: at.disabled.clone(),
            inert: at.inert.clone(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            interactions: look.interactions,
            path: path.into(),
            foreign: Foreign::NotFollowed,
            text: None,
        };
        self.add_node(NodeKind::Box, style, Content::Unknown, seen, at);
    }
}

/// Everything that a style can ask for.
pub fn any_style(cx: &mut Cx, why: LooseId) -> Style {
    let mut size = |cx: &mut Cx| cx.loose_real(why, Range::from(0));
    let extent = |cx: &mut Cx, size: &mut dyn FnMut(&mut Cx) -> Term| {
        let all = vec![
            Ext::Auto,
            Ext::Hug,
            Ext::Fill(size(cx)),
            Ext::Px(size(cx)),
            Ext::Part(size(cx)),
        ];
        one_of(cx, why, all)
    };
    let limit = |cx: &mut Cx, size: &mut dyn FnMut(&mut Cx) -> Term| {
        Limit::length(cx.loose_truth(why), size(cx))
    };
    let aligns = || {
        let all = (0u8..).map_while(Align::from_u8).map(Some);
        all.chain([None]).collect::<Vec<_>>()
    };
    let stickies = (0u8..).map_while(Sticky::from_u8).collect();
    Style {
        width: extent(cx, &mut size),
        height: extent(cx, &mut size),
        min_width: limit(cx, &mut size),
        max_width: limit(cx, &mut size),
        min_height: limit(cx, &mut size),
        max_height: limit(cx, &mut size),
        fill: size(cx),
        aspect: size(cx),
        // Padding only matters together with content, and that can have any size.
        align_self: one_of(cx, why, aligns()),
        column_span: one_of(cx, why, vec![1, 2, 1000]),
        row_span: one_of(cx, why, vec![1, 2, 1000]),
        sticky: one_of(cx, why, stickies),
        offset_x: cx.loose_real(why, Range::ANY),
        offset_y: cx.loose_real(why, Range::ANY),
        ..Style::default()
    }
}

/// A box that has this size wherever it is.
fn box_of_size(width: Term, height: Term) -> Style {
    Style {
        width: Cases::one(Ext::Px(width.clone())),
        min_width: Limit::always(width),
        height: Cases::one(Ext::Px(height.clone())),
        min_height: Limit::always(height),
        ..Style::default()
    }
}

/// Any one of some values.
fn one_of<T>(cx: &mut Cx, why: LooseId, all: Vec<T>) -> Cases<T> {
    let mut left = Formula::TRUE;
    let last = all.len() - 1;
    let mut cases = Vec::new();
    for (i, value) in all.into_iter().enumerate() {
        let this = if i == last {
            Formula::TRUE
        } else {
            cx.loose_truth(why)
        };
        let when = left.clone() & &this;
        left = left & !this;
        if !is_false(&when) {
            cases.push((when, value));
        }
    }
    Cases::new(cases)
}
