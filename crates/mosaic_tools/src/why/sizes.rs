//! How the layout comes to the width or the height of a view, step by step.
//!
//! This doesn't lay anything out. It takes what the layout has found, the natural sizes and the boxes, and says which of the rules in
//! section 10 of `docs/design/language.md` leads from one to the other. A step is only named if its numbers are those of the boxes.

use mosaic_abi::{Align, Axis, Extent, NodeKind, PropId};
use mosaic_scene::{NodeId, Scene, Value};

use super::Step;
use super::value::{extent_of, number_of};
use crate::report::count;

/// Smaller differences are from rounding.
const NEAR: f32 = 0.51;

/// One side of the boxes: how wide they are, or how high.
struct Around<'a> {
    scene: &'a Scene,
    is_width: bool,
    /// What the view around it is called.
    parent: &'a str,
}

/// `max_width` and the like.
#[derive(Clone, Copy)]
struct Limit {
    prop: PropId,
    size: f32,
    /// How much of how many px it is, if it isn't a length.
    of: Option<(Extent, f32)>,
}

/// The steps that lead to the width or the height of a view.
pub(super) fn steps(scene: &Scene, node: NodeId, is_width: bool, parent: &str) -> Vec<Step> {
    let around = Around {
        scene,
        is_width,
        parent,
    };
    around.steps(node).unwrap_or_default()
}

fn px(size: f32) -> String {
    number_of(size) + "px"
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= NEAR
}

fn step(name: &'static str, size: Option<f32>, text: impl Into<String>) -> Step {
    Step {
        name,
        size,
        text: text.into(),
    }
}

/// The part of the free space that a view gets for its weight.
fn share(
    free: f32,
    text: String,
    weight: f32,
    all: impl Iterator<Item = f32>,
    why: &str,
) -> Vec<Step> {
    let weights: f32 = all.sum();
    let part = match (near(weights, weight), weights < 1.0) {
        (_, true) => format!("{} of it{why}", number_of(weight)),
        (true, _) => format!("all of it{why}"),
        _ => format!("{} of {} parts{why}", number_of(weight), number_of(weights)),
    };
    let share = free * weight / weights.max(1.0);
    vec![
        step("free", Some(free), text),
        step("share", Some(share), part),
    ]
}

impl Around<'_> {
    fn number(&self, node: NodeId, prop: PropId) -> f32 {
        match self.scene.prop(node, prop) {
            Value::F32(number) => number,
            _ => 0.0,
        }
    }

    /// What a view asks for along the side.
    fn extent(&self, node: NodeId) -> Extent {
        let prop = if self.is_width {
            PropId::Width
        } else {
            PropId::Height
        };
        match self.scene.prop(node, prop) {
            Value::Extent(extent) => extent,
            _ => Extent::Auto,
        }
    }

    fn size(&self, node: NodeId) -> f32 {
        let (_, size) = self.scene.rect(node).unwrap_or_default();
        if self.is_width {
            size.width
        } else {
            size.height
        }
    }

    fn natural(&self, node: NodeId) -> f32 {
        let (size, _) = self.scene.natural_size(node).unwrap_or_default();
        if self.is_width {
            size.width
        } else {
            size.height
        }
    }

    /// What is left for children inside of a container.
    fn room(&self, node: NodeId) -> f32 {
        use PropId as P;
        let frame = if self.is_width {
            [P::PadStart, P::PadEnd, P::BorderStart, P::BorderEnd]
        } else {
            [P::PadTop, P::PadBottom, P::BorderTop, P::BorderBottom]
        };
        let frame: f32 = frame.iter().map(|prop| self.number(node, *prop)).sum();
        (self.size(node) - frame).max(0.0)
    }

    /// The children that a container puts next to each other.
    fn children(&self, node: NodeId) -> Vec<NodeId> {
        let children = self.scene.children(node);
        children
            .filter(|child| self.scene.kind(*child) != Some(NodeKind::Layer))
            .collect()
    }

    /// Whether children stand next to each other along the side.
    fn is_main(&self, container: NodeId) -> bool {
        let is_across = match self.scene.kind(container) {
            Some(NodeKind::Row | NodeKind::Flow) => true,
            Some(NodeKind::Scroll) => {
                self.scene.prop(container, PropId::Axis) == Value::Enum(Axis::Horizontal as u8)
            }
            Some(NodeKind::Column | NodeKind::Layer) => false,
            _ => return false,
        };
        is_across == self.is_width
    }

    /// The part of the free space that a view asks for, if any. An `.auto` view asks for it, too, if something in it does.
    fn weight(&self, node: NodeId, container: NodeId) -> Option<f32> {
        let is_free = match self.scene.kind(container) {
            Some(NodeKind::Box | NodeKind::Grid) => true,
            _ => self.is_main(container),
        };
        let fill = self.number(node, PropId::Fill);
        match self.extent(node) {
            _ if fill > 0.0 && is_free => Some(fill),
            Extent::Fill(weight) => Some(weight),
            Extent::Auto if self.fills_inside(node, 0) => Some(1.0),
            _ => None,
        }
    }

    fn fills_inside(&self, node: NodeId, depth: usize) -> bool {
        // Deeper than anybody nests containers that only pass on what they are asked for.
        if depth > 32 {
            return false;
        }
        let children = self.children(node);
        let fills = |child: &NodeId| match self.extent(*child) {
            _ if self.number(*child, PropId::Fill) > 0.0
                && (self.is_main(node) || self.scene.kind(node) == Some(NodeKind::Box)) =>
            {
                true
            }
            Extent::Fill(_) => true,
            Extent::Auto => self.fills_inside(*child, depth + 1),
            _ => false,
        };
        match self.scene.kind(node) {
            Some(NodeKind::Row | NodeKind::Column | NodeKind::Layer) => children.iter().any(fills),
            Some(NodeKind::Flow) => self.is_width && children.iter().any(fills),
            Some(NodeKind::Scroll) => !self.is_main(node) && children.iter().any(fills),
            Some(NodeKind::Box) => !children.is_empty() && children.iter().all(fills),
            _ => false,
        }
    }

    fn steps(&self, node: NodeId) -> Option<Vec<Step>> {
        let size = self.size(node);
        let natural = self.natural(node);
        let parent = self.scene.parent(node)?;
        let mut steps = vec![self.first(node, natural)];
        // The rule whose size the view really has, once its limits are applied.
        let fits = |way: &Vec<Step>| {
            let last = way.last().and_then(|step| step.size);
            last.is_some_and(|last| near(self.limited(node, last), size))
        };
        let way = self.ways(node, parent, natural).into_iter().find(fits);
        let way = way.unwrap_or_else(|| self.other_way(node, parent, natural, size));
        let before = way.last().and_then(|step| step.size).unwrap_or(size);
        steps.extend(way);
        self.limits(node, before, size, &mut steps);
        steps.push(step("result", Some(size), ""));
        Some(steps)
    }

    /// The rules that a size can follow from, the most exact one first. Which one it is can be seen from what each leads to.
    fn ways(&self, node: NodeId, parent: NodeId, natural: f32) -> Vec<Vec<Step>> {
        let asked = self.extent(node);
        let of = self.parent;
        let room = self.room(parent);
        let is_main = self.is_main(parent);
        let why = match asked {
            _ if self.number(node, PropId::Fill) > 0.0 => ", because of `fill`",
            Extent::Auto => ", because something in it fills",
            _ => "",
        };
        let mut ways = Vec::new();
        match (asked, self.weight(node, parent)) {
            (_, Some(weight)) if is_main => {
                let all = self.children(parent).into_iter();
                let all = all.filter_map(|child| Some((child, self.weight(child, parent)?)));
                let all: Vec<_> = all.collect();
                let (free, text) = self.free(parent, room);
                ways.push(share(
                    free,
                    text.clone(),
                    weight,
                    all.iter().map(|(_, weight)| *weight),
                    why,
                ));
                // Those that are at one of their limits already leave the rest to the others.
                let at_limit =
                    |other: &&(NodeId, f32)| other.0 != node && self.is_at_limit(other.0);
                let limited: Vec<f32> = all
                    .iter()
                    .filter(at_limit)
                    .map(|(other, _)| self.size(*other))
                    .collect();
                if !limited.is_empty() {
                    let taken: f32 = limited.iter().sum();
                    let views = count(limited.len(), "view");
                    let text = format!("{text}, and without {} of {views} at a limit", px(taken));
                    let others = all
                        .iter()
                        .filter(|other| !at_limit(other))
                        .map(|(_, weight)| *weight);
                    ways.push(share((free - taken).max(0.0), text, weight, others, why));
                }
            }
            (_, Some(_)) => {
                ways.push(vec![step(
                    "fills",
                    Some(room),
                    format!("all that is inside {of}{why}"),
                )]);
            }
            (Extent::Px(asked), None) => {
                let text = "the length that it asks for, which neither grows nor shrinks";
                ways.push(vec![step("asked", Some(asked), text)]);
            }
            (Extent::Ratio(part), None) => {
                let text = format!("{} of the {} inside {of}", extent_of(asked), px(room));
                ways.push(vec![step("asked", Some(room * part), text)]);
            }
            _ => {}
        }
        if let Some(way) = self.by_aspect(node) {
            ways.push(vec![way]);
        }
        let fits = match natural {
            _ if self.scrolls(parent) => format!("{of} scrolls, so there is room for all of it"),
            natural if natural > room + NEAR => {
                format!(
                    "it stays like that, though there are only {} inside {of}",
                    px(room)
                )
            }
            _ if matches!(asked, Extent::Ratio(_)) => {
                format!(
                    "the size of {of} follows from what is in it, so {} says nothing",
                    extent_of(asked)
                )
            }
            _ => format!("there is room for that in the {} inside {of}", px(room)),
        };
        if asked == Extent::Auto && !is_main && self.stretches(parent, node) {
            let text = format!("to all that is inside {of}");
            ways.push(vec![step("stretched", Some(room), text)]);
        }
        ways.push(vec![step("stays", Some(natural), fits)]);
        ways
    }

    /// What can be said if no rule leads to the size by itself.
    fn other_way(&self, node: NodeId, parent: NodeId, natural: f32, size: f32) -> Vec<Step> {
        let of = self.parent;
        let room = self.room(parent);
        if size < natural - NEAR && self.is_main(parent) {
            let least = self.least(node).filter(|least| near(*least, size));
            let least = if least.is_some() {
                ", as far as it can"
            } else {
                ""
            };
            let needed = self.needed(parent);
            if needed > room + NEAR {
                let text = format!(
                    "it shrinks with the others{least}: they need {} and there are {} inside {of}",
                    px(needed),
                    px(room)
                );
                return vec![step("shrinks", Some(size), text)];
            }
        }
        let (name, text) = match size < natural {
            _ if self.scene.kind(parent) == Some(NodeKind::Custom) => {
                ("placed", format!("the code of {of} gives it that"))
            }
            _ if self.scene.kind(parent) == Some(NodeKind::Grid) => {
                ("cell", format!("what {of} gives it as a cell"))
            }
            true => (
                "shrinks",
                format!("{of} has no more for it, with {} inside", px(room)),
            ),
            false => (
                "grows",
                format!("{of} gives it that, with {} inside", px(room)),
            ),
        };
        vec![step(name, Some(size), text)]
    }

    /// The size that follows from the other side.
    fn by_aspect(&self, node: NodeId) -> Option<Step> {
        let aspect = self.number(node, PropId::Aspect);
        if aspect.is_nan() || aspect <= 0.0 {
            return None;
        }
        let (_, size) = self.scene.rect(node)?;
        let (side, from) = match self.is_width {
            true => (
                size.height * aspect,
                format!("{} times its height", number_of(aspect)),
            ),
            false => (
                size.width / aspect,
                format!("its width through {}", number_of(aspect)),
            ),
        };
        Some(step(
            "aspect",
            Some(side),
            format!("{from}, as `aspect` says"),
        ))
    }

    /// Whether what is in a container can be larger along the side than it.
    fn scrolls(&self, container: NodeId) -> bool {
        self.scene.kind(container) == Some(NodeKind::Scroll)
            && match self.scene.prop(container, PropId::Axis) {
                Value::Enum(axis) if axis == Axis::Horizontal as u8 => self.is_width,
                Value::Enum(axis) if axis == Axis::Both as u8 => true,
                _ => !self.is_width,
            }
    }

    /// `max_width` and `min_width`, or those of the height. A minimum counts more.
    fn limited(&self, node: NodeId, size: f32) -> f32 {
        let [most, least] = self.limits_of(node).map(|limit| Some(limit?.size));
        let size = most.map_or(size, |most| size.min(most));
        least.map_or(size, |least| size.max(least))
    }

    fn is_at_limit(&self, node: NodeId) -> bool {
        let size = self.size(node);
        let mut limits = self.limits_of(node).into_iter().flatten();
        limits.any(|limit| near(limit.size, size))
            || self.least(node).is_some_and(|least| near(least, size))
    }

    /// The most and the least.
    fn limits_of(&self, node: NodeId) -> [Option<Limit>; 2] {
        use PropId as P;
        // Whether a part of the height counts depends on what is around it, and nothing here knows that.
        let props = match self.is_width {
            true => [
                (P::MaxWidth, Some(P::MaxWidthSize)),
                (P::MinWidth, Some(P::MinWidthSize)),
            ],
            false => [(P::MaxHeight, None), (P::MinHeight, None)],
        };
        props.map(|(prop, part)| {
            let part = part.and_then(|part| match self.scene.prop(node, part) {
                Value::Extent(extent @ Extent::Ratio(part)) => Some((extent, part)),
                _ => None,
            });
            if let Some((extent, part)) = part {
                let room = self.room(self.scene.parent(node)?);
                return Some(Limit {
                    prop,
                    size: room * part,
                    of: Some((extent, room)),
                });
            }
            let size = self.number(node, prop);
            let counts = size.is_finite() && size > 0.0;
            counts.then_some(Limit {
                prop,
                size,
                of: None,
            })
        })
    }

    /// Whether a container is only as wide as this view needs it to be.
    fn is_made_by(&self, container: NodeId, node: NodeId) -> bool {
        let natural = self.natural(container);
        if !near(self.natural(node), self.room(container)) || !near(natural, self.size(container)) {
            return false;
        }
        let Some(parent) = self.scene.parent(container) else {
            return false;
        };
        let ways = self.ways(container, parent, natural).into_iter();
        // The first one that leads to its size is the one that counts.
        let mut ends = ways.filter_map(|way| way.into_iter().last());
        let end = ends.find(|end| end.size.is_some_and(|size| near(size, natural)));
        end.is_some_and(|end| end.name == "stays")
    }

    /// The size by what is in it.
    fn first(&self, node: NodeId, natural: f32) -> Step {
        let least = self.least(node).filter(|least| *least < natural - NEAR);
        let mut text = match self.children(node).is_empty() {
            true => "its own content with padding and border".to_owned(),
            false => "what is in it with gaps, padding and border".to_owned(),
        };
        if let Some(least) = least {
            text.push_str(&format!(", and at least {}", px(least)));
        }
        if !self.is_width {
            let (_, size) = self.scene.rect(node).unwrap_or_default();
            text.push_str(&format!(", at a width of {}", px(size.width)));
        }
        step("natural", Some(natural), text)
    }

    fn least(&self, node: NodeId) -> Option<f32> {
        if !self.is_width {
            return None;
        }
        let least = self.number(node, PropId::MinWidth);
        if least > 0.0 {
            return Some(least);
        }
        self.scene.natural_size(node).map(|(_, least)| least)
    }

    /// What is left in a container for the views that fill, and how.
    fn free(&self, container: NodeId, room: f32) -> (f32, String) {
        let children = self.children(container);
        let gap = self.number(container, PropId::Gap);
        let gaps = gap * children.len().saturating_sub(1) as f32;
        let others: Vec<f32> = children
            .iter()
            .filter(|child| self.weight(**child, container).is_none())
            .map(|child| self.size(*child))
            .collect();
        let taken: f32 = others.iter().sum();
        let mut without = Vec::new();
        if !others.is_empty() {
            let number = others.len();
            let views = if number == 1 {
                "view that doesn't"
            } else {
                "views that don't"
            };
            without.push(format!("{} of {number} {views} fill", px(taken)));
        }
        if gaps > 0.0 {
            let gaps = format!("{} for {}", px(gaps), count(children.len() - 1, "gap"));
            without.push(gaps);
        }
        let mut text = format!("{} inside {}", px(room), self.parent);
        if !without.is_empty() {
            text.push_str(&format!(", without {}", without.join(" and ")));
        }
        ((room - taken - gaps).max(0.0), text)
    }

    /// What all views in a container would need together.
    fn needed(&self, container: NodeId) -> f32 {
        let children = self.children(container);
        let gap = self.number(container, PropId::Gap);
        let sizes: f32 = children
            .iter()
            .map(|child| match self.extent(*child) {
                Extent::Px(size) => size,
                _ => self.natural(*child),
            })
            .sum();
        sizes + gap * children.len().saturating_sub(1) as f32
    }

    /// Whether a container stretches a view across its main axis, or to both sides if it has none.
    fn stretches(&self, container: NodeId, node: NodeId) -> bool {
        let said = |node, prop| {
            let mut said = self.scene.said(node, prop).into_iter();
            match said.find(|(now, value)| *now && *value != Value::Unset) {
                Some((_, Value::Enum(case))) => Align::from_u8(case),
                _ => None,
            }
        };
        let align = match self.scene.kind(container) {
            // It places what it scrolls itself.
            Some(NodeKind::Scroll) => None,
            Some(NodeKind::Row | NodeKind::Flow) => {
                said(container, PropId::Align).or(Some(Align::Center))
            }
            _ => said(container, PropId::Align),
        };
        let align = said(node, PropId::AlignSelf).or(align);
        align.is_none_or(|align| align == Align::Stretch)
    }

    /// The limits, and whether they have changed anything.
    fn limits(&self, node: NodeId, before: f32, size: f32, steps: &mut Vec<Step>) {
        for (limit, is_least) in self.limits_of(node).into_iter().zip([false, true]) {
            let Some(limit) = limit else { continue };
            let Limit { prop, size: at, of } = limit;
            let counts = near(size, at) && !near(before, at) && (before < at) == is_least;
            let word = if is_least { "at least" } else { "at most" };
            let rest = if counts {
                ""
            } else {
                ", which changes nothing"
            };
            let parent = self.parent;
            let part = of.map(|(part, room)| {
                format!(", {} of the {} inside {parent}", extent_of(part), px(room))
            });
            let name = prop.name();
            let mut text = format!("`{name}` says {word} this{}", part.unwrap_or_default());
            let container = self
                .scene
                .parent(node)
                .filter(|_| of.is_some() && !is_least);
            if counts && container.is_some_and(|container| self.is_made_by(container, node)) {
                text.push_str(&format!(
                    ". But {parent} is only as wide as this view needs, so there is always too little: give {parent} a width, or let \
                     `{name}` be one of {parent}"
                ));
            }
            text.push_str(rest);
            steps.push(step("limit", Some(at), text));
        }
    }
}
