//! Contrast as WCAG 2.2 defines it, for colors that are constant in each case.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Symbol;
use mosaic_solver::{Formula, Rational, Term};

use super::nodes::Which;
use crate::boxes::NodeId;
use crate::exec::Machine;
use crate::math::{Range, is_false, is_true};
use crate::scene::Foreign;
use crate::value::{List, Value};

/// How many colors one view may have before the contrast isn't known.
const MOST: usize = 48;

/// How many views may be painted before one before it isn't known what is behind it.
const MOST_PAINTED: usize = 40;

/// Red, green and blue from 0 to 255.
type Rgb = [f64; 3];

/// The colors that something can have, with their conditions. `None` where it isn't one of a few.
type Colors = Vec<(Formula, Option<Rgb>)>;

fn channels(color: i64) -> (Rgb, f64) {
    let part = |shift: u32| ((color >> shift) & 0xff) as f64;
    ([part(24), part(16), part(8)], part(0) / 255.0)
}

fn over(front: Rgb, alpha: f64, behind: Rgb) -> Rgb {
    std::array::from_fn(|i| front[i] * alpha + behind[i] * (1.0 - alpha))
}

/// The contrast of two colors, from 1 to 21.
pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |color: Rgb| {
        let light = color.map(|c| {
            if c <= 10.0 {
                c / 3294.6
            } else {
                ((c / 255.0 + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * light[0] + 0.7152 * light[1] + 0.0722 * light[2]
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Machine<'_> {
    pub(super) fn contrast_of(&mut self, id: NodeId) -> Term {
        let kind = self.g.node(id).kind;
        if self.seen(id).foreign != Foreign::No {
            return self.any_contrast("the contrast in a view from outside");
        }
        if matches!(kind, NodeKind::Text | NodeKind::Icon) {
            return self.own_contrast(id);
        }
        let inside = self.descendants_of(id, Which::All);
        let mut least = Vec::new();
        for (when, node) in inside.ones {
            if self.seen(node).foreign != Foreign::No {
                continue;
            }
            if matches!(self.g.node(node).kind, NodeKind::Text | NodeKind::Icon) {
                let own = self.own_contrast(node);
                least.push(self.g.cx.ite(&when, own, 21.into()));
            }
        }
        for group in inside.groups {
            let any = self.any_contrast("the least contrast in the items of a list");
            least.push(self.g.cx.ite(&group.some, any, 21.into()));
        }
        least.push(21.into());
        self.g.cx.min(least)
    }

    fn any_contrast(&mut self, what: &str) -> Term {
        let why = self.g.cx.note(what);
        self.g.cx.loose_real(why, Range::new(1, 21))
    }

    fn own_contrast(&mut self, id: NodeId) -> Term {
        let color = self.seen(id).inherited.color.clone();
        let color = self.num(&color);
        let front = self.g.cx.choices(&color);
        let unknown = "a contrast with colors that aren't constant";
        let Some(front) = front.filter(|c| c.len() <= MOST) else {
            return self.any_contrast(unknown);
        };
        let behind = self.behind(Some(id));
        if front.len() * behind.len() > MOST * 4 {
            return self.any_contrast(unknown);
        }
        let mut result = self.any_contrast(unknown);
        for (when, front) in front {
            let (front, alpha) = channels(front.to_i64().unwrap_or(0));
            for (this, back) in &behind {
                let Some(back) = back else { continue };
                let when = when.clone() & this;
                if is_false(&when) {
                    continue;
                }
                let value = contrast(over(front, alpha, *back), *back);
                let value = Rational::from_f64(value).expect("between 1 and 21");
                result = self.g.cx.ite(&when, value.into(), result);
            }
        }
        // What is half transparent, or painted over something that isn't around it.
        let mut unsure = vec![self.is_painted_over(id), self.is_moved_out(id)];
        let mut at = Some(id);
        while let Some(node) = at {
            let settings = self.seen(node).settings.clone();
            for prop in [PropId::Opacity, PropId::Blend] {
                let Some(own) = settings.get(prop) else {
                    continue;
                };
                let normal = if prop == PropId::Opacity {
                    let opacity = self.num(&own.value);
                    self.g.cx.eq(&opacity, &1.into())
                } else {
                    self.case_of(&own.value, 0).0
                };
                unsure.push(own.set.clone() & !normal);
            }
            at = self.g.node(node).parent;
        }
        let unsure = Formula::or(unsure);
        if is_false(&unsure) {
            return result;
        }
        let any = self.any_contrast("a contrast with something half transparent or not around it");
        self.g.cx.ite(&unsure, any, result)
    }

    /// The colors behind what a node paints itself, from its own background outwards.
    fn behind(&mut self, id: Option<NodeId>) -> Colors {
        let Some(id) = id else {
            return self.window_color();
        };
        let parent = self.g.node(id).parent;
        let settings = self.seen(id).settings.clone();
        let around = |m: &mut Self| {
            if m.g.node(id).kind == NodeKind::Layer {
                return vec![(Formula::TRUE, None)];
            }
            m.behind(parent)
        };
        let Some(own) = settings.get(PropId::Background) else {
            return around(self);
        };
        let mut all: Colors = Vec::new();
        let mut outer: Option<Colors> = None;
        for case in self.cases(&own.value).iter() {
            let when = own.set.clone() & &case.when;
            if is_false(&when) {
                continue;
            }
            let color = match (case.tag, case.parts.first()) {
                (0, Some(color)) => {
                    let color = self.num(color);
                    self.g.cx.choices(&color)
                }
                _ => None,
            };
            let Some(colors) = color else {
                all.push((when, None));
                continue;
            };
            for (this, color) in colors {
                let when = when.clone() & this;
                let (front, alpha) = channels(color.to_i64().unwrap_or(0));
                if alpha >= 1.0 {
                    all.push((when, Some(front)));
                    continue;
                }
                let outer = outer.get_or_insert_with(|| around(self));
                for (other, back) in outer.iter() {
                    let when = when.clone() & other;
                    all.push((when, back.map(|back| over(front, alpha, back))));
                }
            }
        }
        if !is_true(&own.set) {
            let outer = match outer {
                Some(outer) => outer,
                None => around(self),
            };
            all.extend(
                outer
                    .into_iter()
                    .map(|(when, color)| (!&own.set & when, color)),
            );
        }
        merged(all)
    }

    /// The window: `color.surface` over white, or over black in a dark theme.
    fn window_color(&mut self) -> Colors {
        let dark = self.dark();
        let base = [(!&dark, Some([255.0; 3])), (dark, Some([0.0; 3]))];
        let base: Colors = base.into_iter().filter(|(w, _)| !is_false(w)).collect();
        let name = Symbol::new("color.surface");
        let tokens = self.program.tokens.iter_enumerated();
        let Some((token, _)) = tokens.into_iter().find(|(_, t)| t.name == name) else {
            return base;
        };
        let surface = self.token(token);
        let surface = self.num(&surface);
        let Some(colors) = self.g.cx.choices(&surface) else {
            return vec![(Formula::TRUE, None)];
        };
        let mut all = Vec::new();
        for (when, color) in colors {
            let (front, alpha) = channels(color.to_i64().unwrap_or(0));
            for (this, back) in &base {
                let color = back.map(|back| over(front, alpha, back));
                all.push((when.clone() & this, color));
            }
        }
        merged(all)
    }

    /// Whether a node may lie beside something that is around it and has a color, because something moved it.
    fn is_moved_out(&mut self, id: NodeId) -> Formula {
        let mut any = Vec::new();
        let mut moved = Vec::new();
        let mut at = id;
        loop {
            let settings = self.seen(at).settings.clone();
            let props = [
                PropId::OffsetX,
                PropId::OffsetY,
                PropId::OffsetXPart,
                PropId::OffsetYPart,
                PropId::Scale,
                PropId::Rotate,
            ];
            let set = props.iter().filter_map(|prop| settings.get(*prop));
            moved.extend(set.map(|own| own.set.clone()));
            if self.g.node(at).kind == NodeKind::Layer {
                break;
            }
            let Some(parent) = self.g.node(at).parent else {
                break;
            };
            at = parent;
            if moved.is_empty() || self.seen(at).settings.get(PropId::Background).is_none() {
                continue;
            }
            let mut inside = Vec::new();
            for sideways in [true, false] {
                let (a, b) = (self.span(id, sideways), self.span(at, sideways));
                inside.push(self.g.cx.le(&b.0, &a.0));
                inside.push(self.g.cx.le(&a.1, &b.1));
            }
            any.push(Formula::or(moved.iter().cloned()) & !Formula::and(inside));
        }
        Formula::or(any)
    }

    /// How far a node paints out of its box, at most: its shadows. `None` if that isn't known.
    fn reach(&mut self, id: NodeId) -> Option<Term> {
        let Some(own) = self.seen(id).settings.get(PropId::Shadow).cloned() else {
            return Some(Term::zero());
        };
        let Value::Parts(shadow) = self.settle(&own.value) else {
            return None;
        };
        let Value::List(List::Known(layers)) = self.settle(shadow.first()?) else {
            return None;
        };
        let mut most = vec![Term::zero()];
        for layer in layers.iter() {
            let Value::Parts(parts) = self.settle(layer) else {
                return None;
            };
            let [x, y, blur, spread, ..] = &parts[..] else {
                return None;
            };
            let [x, y, blur, spread] = [x, y, blur, spread].map(|part| self.num(part));
            let (x, y) = (self.g.cx.abs(x), self.g.cx.abs(y));
            most.push(self.g.cx.max([x, y]) + blur + spread);
        }
        let most = self.g.cx.max(most);
        Some(self.g.cx.only_if(&own.set, most))
    }

    /// Whether something that isn't around a node is painted where it is, before it.
    fn is_painted_over(&mut self, id: NodeId) -> Formula {
        let mut around = vec![id];
        while let Some(parent) = self.g.node(around[around.len() - 1]).parent {
            around.push(parent);
        }
        let layered = (0..self.g.nodes.len() as u32)
            .any(|n| self.seen(NodeId(n)).settings.get(PropId::Z).is_some());
        let mut painted = Vec::new();
        for index in 0..self.g.nodes.len() as u32 {
            let other = NodeId(index);
            if around.contains(&other) || (index > id.0 && !layered) {
                continue;
            }
            // What is around the node may be painted later and cover it. That the node lies there is asked elsewhere.
            let mut covers = around.iter().filter(|a| a.0 > other.0 && !layered);
            if covers.any(|a| self.is_opaque(*a)) {
                continue;
            }
            if self.paints(other) && !self.is_inside_of(other, id) {
                painted.push(other);
            }
        }
        if painted.len() > MOST_PAINTED {
            return Formula::TRUE;
        }
        let mut any = Vec::new();
        for other in painted {
            let mut there = vec![self.g.there(other)];
            let Some(reach) = self.reach(other) else {
                any.push(Formula::and(there));
                continue;
            };
            for sideways in [true, false] {
                let (a, b) = (self.span(id, sideways), self.span(other, sideways));
                there.push(self.g.cx.lt(&a.0, &(&b.1 + &reach)));
                there.push(self.g.cx.lt(&(&b.0 - &reach), &a.1));
            }
            any.push(Formula::and(there));
        }
        Formula::or(any)
    }

    /// Whether a node always has a background through which nothing shows.
    fn is_opaque(&mut self, id: NodeId) -> bool {
        let Some(own) = self.seen(id).settings.get(PropId::Background).cloned() else {
            return false;
        };
        let is_solid = |color: &Rational| color.to_i64().is_some_and(|c| c & 0xff == 0xff);
        let cases = self.cases(&own.value);
        let mut cases = cases.iter().filter(|case| !is_false(&case.when));
        is_true(&own.set)
            && cases.all(|case| match (case.tag, case.parts.first()) {
                (0, Some(Value::Num(color))) => {
                    let colors = self.g.cx.choices(color);
                    colors.is_some_and(|all| all.iter().all(|(_, color)| is_solid(color)))
                }
                _ => false,
            })
    }

    fn is_inside_of(&self, id: NodeId, around: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(node) = at {
            if node == around {
                return true;
            }
            at = self.g.node(node).parent;
        }
        false
    }

    /// Whether a node may paint something in its box.
    fn paints(&mut self, id: NodeId) -> bool {
        if self.seen(id).foreign != Foreign::No {
            return true;
        }
        if matches!(
            self.g.node(id).kind,
            NodeKind::Text
                | NodeKind::TextInput
                | NodeKind::Image
                | NodeKind::Icon
                | NodeKind::Canvas
                | NodeKind::SceneView
                | NodeKind::Platform
        ) {
            return true;
        }
        let lines = [
            PropId::BorderTop,
            PropId::BorderEnd,
            PropId::BorderBottom,
            PropId::BorderStart,
            PropId::Shadow,
        ];
        let settings = self.seen(id).settings.clone();
        if lines.iter().any(|prop| settings.get(*prop).is_some()) {
            return true;
        }
        let Some(own) = settings.get(PropId::Background).cloned() else {
            return false;
        };
        let cases = self.cases(&own.value);
        let clear = cases.iter().all(|case| {
            let color = match (case.tag, case.parts.first()) {
                (0, Some(Value::Num(color))) => color.as_constant().and_then(Rational::to_i64),
                _ => None,
            };
            color.is_some_and(|c| c & 0xff == 0)
        });
        !clear
    }
}

fn merged(all: Colors) -> Colors {
    let mut kept: Colors = Vec::new();
    for (when, color) in all {
        if is_false(&when) {
            continue;
        }
        match kept.iter_mut().find(|(_, old)| *old == color) {
            Some((old, _)) => *old = old.clone() | when,
            None => kept.push((when, color)),
        }
    }
    if kept.len() > MOST {
        return vec![(Formula::TRUE, None)];
    }
    kept
}
