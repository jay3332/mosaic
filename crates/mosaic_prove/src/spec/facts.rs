//! Facts about single views.

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{Ty, TyId};
use mosaic_solver::{Formula, Rational, Term};

use super::nodes::Which;
use crate::answer::Side;
use crate::boxes::{Child, NodeId};
use crate::exec::Machine;
use crate::math::{Range, is_false, is_true};
use crate::scene::Foreign;
use crate::value::Value;

/// Like `inside`, but always so for views that aren't on a line with others. No program can say this, only `mosaic check`.
pub(crate) const IN_LINE: &str = "inside its line";

/// Whether a view is the one that [`place_name`] gave a name. No program can say this either.
pub(crate) const IS_AT: &str = "is at";

/// A name for a view: where it is written, which stays the same when the views around it change, or the path of a view that belongs to a
/// component that is used, since that may be there more than once.
pub(crate) fn place_name(path: &str, span: Span) -> String {
    if !path.contains('/') {
        return format!("{span:?}");
    }
    let steps = path.split('/');
    let steps = steps.map(|step| step.split('[').next().unwrap_or(step));
    steps.collect::<Vec<_>>().join("/")
}

impl Machine<'_> {
    /// A fact by name. `None` if views don't have it.
    pub(super) fn node_fact(&mut self, id: NodeId, name: &str, ty: TyId) -> Option<Value> {
        let g = &mut self.g;
        Some(match name {
            "left" => Value::Num(g.left(id)),
            "top" => Value::Num(g.top(id)),
            "right" => Value::Num(g.left(id) + g.width(id)),
            "bottom" => Value::Num(g.top(id) + g.height(id)),
            "width" => Value::Num(g.width(id)),
            "height" => Value::Num(g.height(id)),
            "natural_width" | "natural_height"
                if self.scene.nodes[id.0 as usize].foreign != Foreign::No =>
            {
                self.any("the natural size of something unknown", ty)
            }
            "natural_width" => Value::Num(g.natural_width(id)),
            "natural_height" => Value::Num(g.natural_height(id)),
            "index" => Value::Num(self.index_of(id)),
            "parent" => Value::Node(g.node(id).parent.unwrap_or(id)),
            "children" => {
                let nodes = self.children_of(id);
                self.node_list(nodes)
            }
            "descendants" => self.list_of(id, Which::All),
            "texts" => self.list_of(id, Which::Texts),
            "images" => self.list_of(id, Which::Images),
            "controls" => self.list_of(id, Which::Controls),
            "overflow" => {
                let settings = self.scene.nodes[id.0 as usize].settings.clone();
                let kind = self.g.node(id).kind;
                let overflow = self.overflow_of(kind, &settings);
                Value::Cases(std::rc::Rc::new(
                    overflow
                        .iter()
                        .map(|(when, overflow)| crate::value::Case {
                            when: when.clone(),
                            tag: *overflow as u32,
                            parts: Vec::new(),
                        })
                        .collect(),
                ))
            }
            "role" => {
                let role = self.role_of(id);
                if matches!(self.base(ty), Ty::Optional(_)) {
                    role
                } else {
                    let (some, parts) = self.case_of(&role, 1);
                    let role = parts.into_iter().next().unwrap_or(Value::Void);
                    self.join(&some, role, Value::case(0, Vec::new()))
                }
            }
            "label" => Value::Str(self.label_of(id)),
            "visible" => Value::Bool(self.is_visible(id)),
            "contrast" => Value::Num(self.contrast_of(id)),
            "reachable_by_keyboard" => Value::Bool(self.is_reachable(id)),
            _ => return None,
        })
    }

    fn list_of(&mut self, id: NodeId, which: Which) -> Value {
        let nodes = self.descendants_of(id, which);
        self.node_list(nodes)
    }

    /// A fact about a view and something else.
    pub(super) fn node_relation(
        &mut self,
        id: NodeId,
        name: &str,
        other: &Value,
    ) -> Option<Formula> {
        Some(match (name, other) {
            ("overlaps", Value::Node(other)) => self.overlap(id, *other),
            ("inside", Value::Node(other)) => self.is_inside(id, *other),
            (IN_LINE, Value::Node(other)) => {
                let is_layer = self.g.node(id).kind == NodeKind::Layer;
                let around = self.g.node(*other).kind;
                if is_layer || !matches!(around, NodeKind::Row | NodeKind::Column | NodeKind::Flow)
                {
                    return Some(Formula::TRUE);
                }
                self.is_inside(id, *other)
            }
            (IS_AT, Value::Str(name)) => {
                let name = name.as_const()?;
                let seen = &self.scene.nodes[id.0 as usize];
                Formula::from(place_name(&seen.path, seen.span) == *name)
            }
            ("handles", Value::Str(event)) => {
                let event = event.as_const()?;
                let seen = &self.scene.nodes[id.0 as usize];
                if seen.foreign != Foreign::No {
                    let what = "what a view from outside handles";
                    self.outside_if(Formula::TRUE, what);
                    return Some(Formula::FALSE);
                }
                let listens = seen.handlers.iter().any(|h| h.0.name() == event);
                Formula::from(listens) & !seen.is_off()
            }
            _ => return None,
        })
    }

    /// `a <= b` for edges, where the assertion gets the benefit of a tiny difference.
    fn edge_le(&mut self, a: &Term, b: &Term) -> Formula {
        let (a, b) = (Value::Num(a.clone()), Value::Num(b.clone()));
        let px = self
            .program
            .types
            .iter()
            .find(|(_, ty)| **ty == Ty::Dim(mosaic_ir::Dim::Px))
            .map(|(id, _)| id);
        let le = mosaic_ir::BinaryOp::Le;
        if let Some(px) = px
            && let Some(holds) = self.judged_comparison(le, px, &a, &b)
        {
            return holds;
        }
        let (a, b) = (self.num(&a), self.num(&b));
        self.g.cx.le(&a, &b)
    }

    /// Start and end, or top and bottom, of a box.
    pub(super) fn span(&mut self, id: NodeId, sideways: bool) -> (Term, Term) {
        if sideways {
            let from = self.g.left(id);
            let to = &from + self.g.width(id);
            (from, to)
        } else {
            let from = self.g.top(id);
            let to = &from + self.g.height(id);
            (from, to)
        }
    }

    /// The boxes share an area greater than 0.
    fn overlap(&mut self, a: NodeId, b: NodeId) -> Formula {
        let mut apart = Vec::new();
        for sideways in [true, false] {
            let (a, b) = (self.span(a, sideways), self.span(b, sideways));
            // Saying that they are apart is the other side of saying that they overlap.
            let side = self.side().map(|side| !side);
            self.on_side(side, |m| {
                apart.push(m.edge_le(&a.1, &b.0));
                apart.push(m.edge_le(&b.1, &a.0));
                apart.push(m.g.cx.le(&a.1, &a.0));
                apart.push(m.g.cx.le(&b.1, &b.0));
            });
        }
        !Formula::or(apart)
    }

    /// Each edge is within the content box of `around`, or on its edge.
    fn is_inside(&mut self, id: NodeId, around: NodeId) -> Formula {
        let mut all = Vec::new();
        for sideways in [true, false] {
            let own = self.span(id, sideways);
            let (from, to, free) = self.room_in(around, id, sideways);
            let within = self.edge_le(&from, &own.0) & self.edge_le(&own.1, &to);
            all.push(free | within);
        }
        Formula::and(all)
    }

    /// Everything that is passed to the component is inside of the view around it, up to a rounding error, and leaves the others their room.
    /// And the component is as high as it asks to be.
    pub(crate) fn is_used_well(&mut self) -> Formula {
        let mut all = Vec::new();
        for index in 0..self.scene.nodes.len() as u32 {
            let node = self.g.node(NodeId(index));
            if node.parent.is_none() && node.kind != NodeKind::Layer {
                all.push(self.g.root_has_its_height(NodeId(index)));
            }
            all.push(self.passed_leaves_width(NodeId(index)));
            all.push(self.passed_leaves_height(NodeId(index)));
        }
        for index in 0..self.scene.nodes.len() {
            let id = NodeId(index as u32);
            let around = self.g.node(id).parent;
            // Where a `layout` puts its children is up to its code, so nobody else is responsible for that.
            if let (Foreign::Passed, Some(around)) = (self.scene.nodes[index].foreign, around)
                && self.g.arranged(around).is_none()
            {
                for sideways in [true, false] {
                    let own = self.span(id, sideways);
                    let (from, to, free) = self.room_in(around, id, sideways);
                    let slack = Rational::new(1, 64);
                    let cx = &self.g.cx;
                    let within = cx.le(&(from - &slack), &own.0) & cx.le(&own.1, &(to + &slack));
                    all.push(!self.g.there(id) | free | within);
                }
            }
        }
        Formula::and(all)
    }

    /// Whether whoever uses the component is responsible for everything that this child stands for.
    fn is_passed(&self, child: &Child) -> bool {
        let node = |id: NodeId| self.scene.nodes[id.0 as usize].foreign == Foreign::Passed;
        let own = match child {
            Child::One(id) => return node(*id) && self.g.node(*id).kind != NodeKind::Platform,
            Child::Rest(rest) => &self.g.rest(*rest).like,
        };
        own.iter()
            .all(|(id, _)| node(*id) && self.g.node(*id).kind != NodeKind::Platform)
    }

    /// Where something with a height is passed into a view, everything around it fits up to the next view that scrolls. Without it, the
    /// component has to see to that by itself.
    fn passed_leaves_height(&mut self, parent: NodeId) -> Formula {
        let children = self.g.inside(parent);
        let is_beside = matches!(self.g.node(parent).kind, NodeKind::Row | NodeKind::Box);
        let mut counts = Vec::new();
        for child in children {
            if !self.is_passed(&child) {
                continue;
            }
            counts.push(match child {
                Child::One(id) if is_beside => self.g.there(id) & self.g.height(id).gt(0),
                // Elsewhere, even an empty one makes a gap or a line.
                Child::One(id) => self.g.there(id),
                Child::Rest(rest) => self.g.rest(rest).count.gt(0),
            });
        }
        let counts = Formula::or(counts) & self.g.there(parent);
        if is_false(&counts) {
            return Formula::TRUE;
        }
        let mut all = Vec::new();
        let mut at = Some(parent);
        while let Some(around) = at {
            let is_followed = self.g.arranged(around).is_some();
            for child in self.g.inside(around) {
                if let Child::One(id) = child
                    && !is_followed
                {
                    let own = self.span(id, false);
                    let (_, to, free) = self.room_in(around, id, false);
                    let within = self.g.cx.le(&own.1, &to);
                    all.push(!self.g.there(id) | free | within);
                }
            }
            if matches!(self.g.node(around).kind, NodeKind::Scroll | NodeKind::Layer) {
                break;
            }
            at = self.g.node(around).parent;
        }
        Formula::and(all.into_iter().map(|fits| !&counts | fits))
    }

    /// What is passed into a view needs no more width than the views around it have left for it, also where they would become wider for its
    /// sake. If they leave nothing, it needs none.
    fn passed_leaves_width(&mut self, parent: NodeId) -> Formula {
        let children = self.g.inside(parent);
        let own = children.iter().filter(|c| !self.is_passed(c));
        let own: Vec<Child> = own.copied().collect();
        if own.len() == children.len() {
            return Formula::TRUE;
        }
        let there = self.g.there(parent);
        let mut all = Vec::new();
        for shrunk in [true, false] {
            all.extend(self.passed_leaves(parent, &children, &own, shrunk));
        }
        Formula::and(all.into_iter().map(|fits| !&there | fits))
    }

    /// All children of a view need no more width than there is, or than its own ones need, in it and in the views around it.
    fn passed_leaves(
        &mut self,
        parent: NodeId,
        children: &[Child],
        own: &[Child],
        shrunk: bool,
    ) -> Vec<Formula> {
        let slack = Rational::new(1, 64);
        let mut all = Vec::new();
        // The needs with and without what is passed, and what the views around add to both.
        let (mut whole, mut least) = (Term::zero(), Term::zero());
        let (mut inner, mut at) = (None, Some(parent));
        while let Some(around) = at {
            let style = self.g.style(around);
            let kind = self.g.node(around).kind;
            let scrolls = kind == NodeKind::Scroll && style.axis.only() != Some(&Axis::Vertical);
            if scrolls || matches!(kind, NodeKind::Grid | NodeKind::Custom) {
                break;
            }
            if let Some(inner) = inner {
                let others = self.g.need_beside(inner, shrunk);
                (whole, least) = (whole + &others, least + others);
            } else {
                whole = self.g.need_inside(around, children, shrunk);
                least = self.g.need_inside(around, own, shrunk);
            }
            let room = self.g.room_x(around);
            let most = self.g.cx.max([room, least.clone()]);
            all.push(self.g.cx.le(&whole, &(most + &slack)));
            if kind == NodeKind::Layer {
                break;
            }
            let frame = style.inset_x();
            (whole, least) = (whole + &frame, least + frame);
            (inner, at) = (Some(around), self.g.node(around).parent);
        }
        all
    }

    /// Where the content box of `around` starts and ends for a view, and whether it scrolls that way, so that nothing is outside.
    fn room_in(&mut self, around: NodeId, id: NodeId, sideways: bool) -> (Term, Term, Formula) {
        if self.g.node(id).kind == NodeKind::Layer {
            let window = &self.g.window;
            let to = if sideways { &window.0 } else { &window.1 };
            return (Term::zero(), to.clone(), Formula::FALSE);
        }
        let (from, to) = self.span(around, sideways);
        let style = self.g.style(around);
        let (before, both) = if sideways {
            let (lead, both) = (style.lead_x(), style.inset_x());
            // Its padding is on the side where it starts itself.
            let turned = self.g.turned(around);
            (self.g.cx.ite(&turned, &both - &lead, lead), both)
        } else {
            (style.lead_y(), style.inset_y())
        };
        let free = if self.g.node(around).kind == NodeKind::Scroll {
            style.axis.is(|axis| match axis {
                Axis::Both => true,
                Axis::Horizontal => sideways,
                Axis::Vertical => !sideways,
            })
        } else {
            Formula::FALSE
        };
        let to = to - (both - &before);
        (from + before, to, free)
    }

    /// Where a view of an example sticks out of another one most, and by how many px. `None` if it doesn't.
    pub(crate) fn sticks_out(&mut self, id: NodeId, around: NodeId) -> Option<(Side, f64)> {
        let mut most: Option<(Side, f64)> = None;
        for sideways in [true, false] {
            let own = self.span(id, sideways);
            let (from, to, free) = self.room_in(around, id, sideways);
            if is_true(&free) {
                continue;
            }
            let [before, after] = if sideways {
                [Side::Start, Side::End]
            } else {
                [Side::Top, Side::Bottom]
            };
            for (side, by) in [(after, own.1 - to), (before, from - own.0)] {
                let by = by.as_constant()?.to_f64();
                if by > most.map_or(0.0, |(_, most)| most) {
                    most = Some((side, by));
                }
            }
        }
        most
    }

    /// Where a stretch of a view is painted: `scale` moves it away from the middle, or closer.
    fn painted(&mut self, id: NodeId, sideways: bool, stretch: (Term, Term)) -> (Term, Term) {
        let settings = self.scene.nodes[id.0 as usize].settings.clone();
        let mut set = Vec::new();
        let mut result = stretch.clone();
        if let Some(own) = settings.get(PropId::Scale) {
            let scale = self.num(&own.value);
            let (from, to) = self.span(id, sideways);
            let middle = (&from + &to) / 2;
            let mut at = |edge: &Term| {
                let away = self.g.cx.mul(&(edge - &middle), &scale);
                self.g.cx.ite(&own.set, &middle + away, edge.clone())
            };
            result = (at(&stretch.0), at(&stretch.1));
            // Another point stays where it is.
            set.extend(
                settings
                    .get(PropId::TransformOrigin)
                    .map(|own| own.set.clone()),
            );
        }
        set.extend(settings.get(PropId::Rotate).map(|own| own.set.clone()));
        let set = Formula::or(set);
        if is_false(&set) {
            return result;
        }
        let why = self.g.cx.note("where something turned is painted");
        let mut either = |edge: Term| {
            let any = self.g.cx.loose_real(why, Range::ANY);
            self.g.cx.ite(&set, any, edge)
        };
        (either(result.0), either(result.1))
    }

    /// It is painted: its box isn't empty, nothing around it hides or clips it completely, and it isn't transparent.
    fn is_visible(&mut self, id: NodeId) -> Formula {
        let mut all = Vec::new();
        let (mut from_x, mut to_x) = self.span(id, true);
        let (mut from_y, mut to_y) = self.span(id, false);
        let mut at = Some(id);
        while let Some(node) = at {
            let settings = self.scene.nodes[node.0 as usize].settings.clone();
            for prop in [PropId::Opacity, PropId::Scale] {
                let value = self.number_of(&settings, prop, 1.into());
                all.push(self.g.cx.lt(&Term::zero(), &value));
            }
            let kind = self.g.node(node).kind;
            let clips = if kind == NodeKind::Scroll {
                Formula::TRUE
            } else {
                self.flag(&settings, PropId::Clip)
            };
            if node != id && !is_false(&clips) {
                let (x, y) = (self.span(node, true), self.span(node, false));
                for (own, theirs, greater) in [
                    (&mut from_x, x.0, true),
                    (&mut to_x, x.1, false),
                    (&mut from_y, y.0, true),
                    (&mut to_y, y.1, false),
                ] {
                    let limited = if greater {
                        self.g.cx.max([own.clone(), theirs])
                    } else {
                        self.g.cx.min([own.clone(), theirs])
                    };
                    *own = self.g.cx.ite(&clips, limited, own.clone());
                }
                let round = [
                    PropId::RadiusTopStart,
                    PropId::RadiusTopEnd,
                    PropId::RadiusBottomStart,
                    PropId::RadiusBottomEnd,
                ]
                .iter()
                .any(|p| settings.get(*p).is_some());
                if round {
                    let why = self.g.cx.note("what round corners cut off");
                    let shows = self.g.cx.loose_truth(why);
                    all.push(!&clips | shows);
                }
            }
            (from_x, to_x) = self.painted(node, true, (from_x, to_x));
            (from_y, to_y) = self.painted(node, false, (from_y, to_y));
            if kind == NodeKind::Layer {
                // What is around a layer doesn't clip it.
                break;
            }
            at = self.g.node(node).parent;
        }
        all.push(self.g.cx.lt(&from_x, &to_x));
        all.push(self.g.cx.lt(&from_y, &to_y));
        Formula::and(all)
    }
}
