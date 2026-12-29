//! How high things are.

use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_solver::{Formula, Term};

use super::{
    Child, Content, Geometry, Metric, NodeId,
    rest::What,
    wants::{Model, Place, Tall},
    widths::SCENE_SIZE,
};
use crate::math::{Range, is_false, is_true};

/// The only line of a row.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    /// Height of the highest view, or of the text lined up in it.
    pub height: Term,
    /// Longest distance from the top of a view to its baseline, among the views that line up baselines.
    pub ascent: Term,
}

impl Geometry<'_> {
    /// Height of the content of a node at its width, before its limits.
    pub(crate) fn content_height(&mut self, id: NodeId) -> Term {
        let wants = self.wants(id);
        let inset = self.style(id).inset_y();
        let by_width = wants.by_width();
        if is_true(&by_width) {
            let width = self.width(id);
            return self.height_for(id, width);
        }
        let mut height = if self.node(id).uses_height {
            self.frame_y(id)
        } else {
            self.natural_height(id)
        };
        if !is_false(&wants.covers) {
            height = self.cx.ite(&wants.covers, inset, height);
        }
        if !is_false(&by_width) {
            let width = self.width(id);
            let other = self.height_for(id, width);
            height = self.cx.ite(&by_width, other, height);
        }
        height
    }

    /// Height of a node when nothing around it has a say.
    pub(crate) fn own_height(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::OwnHeight, |g| {
            if g.is_unknown(id) && !g.sets_its_height(id) {
                let why = g.cx.note("the height of something unknown");
                return g.cx.loose_real(why, Range::from(0));
            }
            let wants = g.wants(id);
            let height = g.pick(&wants.y, |g, y| match y {
                Tall::Px(v) => v.clone(),
                _ => g.content_height(id),
            });
            g.limit_height(id, height)
        })
    }

    /// What a node adds to the height of the `Box` that it is in. If it fills that, and something else doesn't, the box is as high as the
    /// others make it.
    pub(crate) fn height_in_box(&mut self, id: NodeId) -> Term {
        let own = self.own_height(id);
        let fills = self.fills_beside_others(id, false);
        if is_false(&fills) {
            return own;
        }
        let least = self.limit_height(id, Term::zero());
        self.cx.ite(&fills, least, own)
    }

    pub(crate) fn find_natural_height(&mut self, id: NodeId) -> Term {
        let node = self.node(id);
        let (content, style) = (node.content.clone(), node.style.clone());
        if self.is_unknown(id) {
            let why = self.cx.note("the height of something unknown");
            return self.cx.loose_real(why, Range::from(0));
        }
        let inside = match &content {
            Content::Text(text) | Content::Field(text, _) => {
                let width = self.room_x(id);
                text.height(&mut self.cx, &width)
            }
            Content::Image {
                loaded,
                width,
                height,
            } => {
                let picture = self.has_picture_ratio(id);
                let own = self.cx.only_if(loaded, height.clone());
                if is_false(&picture) {
                    own
                } else {
                    // Its own ratio, whatever `aspect` says about the box.
                    let ratio = self.cx.div(width, height);
                    let space = self.room_x(id);
                    let scaled = self.cx.div(&space, &ratio);
                    self.cx.ite(&picture, scaled, own)
                }
            }
            Content::Icon(size) => size.clone(),
            Content::Scene => SCENE_SIZE.1.into(),
            Content::Nothing | Content::Unknown => {
                let children = self.inside(id);
                match self.model(id) {
                    Model::Leaf => Term::zero(),
                    Model::Row | Model::ScrollX => self.line(id).height.clone(),
                    Model::Flow => self.flow_height(id),
                    Model::Column | Model::ScrollY | Model::ScrollBoth => {
                        self.sum_of(&children, What::OwnHeight) + self.gaps(&children, &style.gap)
                    }
                    Model::Layer => self.sum_of(&children, What::OwnHeight),
                    Model::Box => self.most_of(&children, What::HeightInBox),
                    Model::Grid => self.grid_height(id),
                    Model::Free => {
                        if let Some(height) = self.arranged_height(id) {
                            return height + style.inset_y();
                        }
                        let why = self.cx.note("how a `layout` places its children");
                        self.cx.loose_real(why, Range::from(0))
                    }
                }
            }
        };
        inside + style.inset_y()
    }

    /// The height of the line of a row as its content makes it, and its baseline.
    pub(crate) fn line(&mut self, id: NodeId) -> Rc<Line> {
        if let Some(line) = self.lines.get(&id) {
            return line.clone();
        }
        let mut heights = vec![Term::zero()];
        let mut lined_up = Vec::new();
        for child in self.inside(id) {
            match child {
                Child::One(child) => {
                    let when = self.node(child).when.clone();
                    let baseline = self.place_y(child).is(|p| *p == Place::Baseline);
                    let own = self.own_height(child);
                    heights.push(self.cx.only_if(&(when.clone() & !&baseline), own));
                    if !is_false(&baseline) {
                        lined_up.push((child, when & baseline));
                    }
                }
                Child::Rest(rest) => {
                    let like = self.like(rest);
                    let any = self.cx.le(&1.into(), &self.rest(rest).count.clone());
                    let mut lines_up = false;
                    for (child, when) in like {
                        let baseline = self.place_y(child).is(|p| *p == Place::Baseline);
                        if !is_false(&baseline) {
                            lines_up = true;
                            lined_up.push((child, any.clone() & when & baseline));
                        }
                    }
                    if lines_up {
                        // The others of the group may be higher, and reach further above and below the line.
                        let why = self.cx.note("the baselines of a list of items");
                        let reach = self.cx.loose_real(why, Range::from(0));
                        heights.push(self.cx.only_if(&any, reach));
                    } else {
                        heights.push(self.most_of(&[Child::Rest(rest)], What::OwnHeight));
                    }
                }
            }
        }
        let mut ascent = Term::zero();
        if !lined_up.is_empty() {
            let mut distances = Vec::new();
            for (child, when) in &lined_up {
                let baseline = self.baseline(*child);
                let height = self.own_height(*child);
                distances.push((when.clone(), baseline.clone(), height - baseline));
            }
            let any = Formula::or(distances.iter().map(|(when, ..)| when.clone()));
            let most = |g: &mut Self, descent: bool| {
                let mut all = distances.iter().map(|(when, above, below)| {
                    (when.clone(), if descent { below } else { above }.clone())
                });
                let (_, mut most) = all.next().expect("at least one");
                let mut known = distances[0].0.clone();
                for (when, distance) in all {
                    // `most` means nothing until something was there.
                    let larger = g.cx.max([most.clone(), distance.clone()]);
                    let with = g.cx.ite(&known, larger, distance);
                    most = g.cx.ite(&when, with, most);
                    known = known.clone() | when;
                }
                most
            };
            ascent = most(self, false);
            let mut some = Vec::new();
            for child in self.inside(id) {
                if let Child::Rest(rest) = child {
                    some.push(self.cx.le(&1.into(), &self.rest(rest).count.clone()));
                }
            }
            if !some.is_empty() {
                let why = self.cx.note("the baselines of a list of items");
                let more = self.cx.loose_real(why, Range::from(0));
                ascent += self.cx.only_if(&Formula::or(some), more);
            }
            let descent = most(self, true);
            heights.push(self.cx.only_if(&any, &ascent + descent));
        }
        let height = self.cx.max(heights);
        let line = Rc::new(Line { height, ascent });
        self.lines.insert(id, line.clone());
        line
    }

    /// Percentages of the height have a meaning in the children of `parent`, where `None` is the window.
    pub(crate) fn room_given(&mut self, parent: Option<NodeId>) -> Formula {
        match parent {
            None => Formula::TRUE,
            Some(parent) if self.model(parent).scrolls() => Formula::TRUE,
            Some(parent) => self.given(parent),
        }
    }

    /// The height inside `parent`, or that of the window.
    pub(crate) fn room_y(&mut self, parent: Option<NodeId>) -> Term {
        match parent {
            None => self.given_height.clone(),
            Some(parent) => {
                let inset = self.style(parent).inset_y();
                let height = self.height(parent);
                self.cx.positive(height - inset)
            }
        }
    }

    /// The height of a node was given from outside, so percentages inside have a meaning.
    fn given(&mut self, id: NodeId) -> Formula {
        if let Some(given) = self.given.get(&id) {
            return given.clone();
        }
        let node = self.node(id);
        let parent = node.parent;
        let wants = self.wants(id);
        let own = wants.gives_height();
        let given = if self.is_unknown(id) {
            let why = self.cx.note("the height of something unknown");
            self.cx.loose_truth(why)
        } else if self.node(id).kind == NodeKind::Layer {
            own | wants.y.is(|y| matches!(y, Tall::Part(_) | Tall::Fill(_)))
        } else if let Some(parent) = parent {
            let part = wants.y.is(|y| matches!(y, Tall::Part(_)));
            match self.model(parent) {
                Model::Row | Model::ScrollX | Model::Flow => {
                    let stretches = self.place_y(id).is(|p| *p == Place::Stretch);
                    let part = if is_false(&part) {
                        part
                    } else {
                        part & self.room_given(Some(parent))
                    };
                    own | stretches | part
                }
                Model::Box | Model::Grid => {
                    own | part | self.place_y(id).is(|p| *p == Place::Stretch)
                }
                Model::Free | Model::Leaf => {
                    if let Some(spot) = self.spot(id, parent) {
                        let given = own | spot.gives_height;
                        self.given.insert(id, given.clone());
                        return given;
                    }
                    let why = self.cx.note("how a `layout` places its children");
                    if self.is_running(parent) {
                        // While it runs, nobody knows.
                        return own | self.cx.loose_truth(why);
                    }
                    own | self.cx.loose_truth(why)
                }
                _ => own | self.room_given(Some(parent)),
            }
        } else {
            Formula::TRUE
        };
        self.given.insert(id, given.clone());
        given
    }

    /// Its style has a height in px, whatever else is unknown. Nothing around it changes that.
    pub(crate) fn sets_its_height(&mut self, id: NodeId) -> bool {
        let wants = self.wants(id);
        self.node(id).kind != NodeKind::Layer
            && wants.y.iter().all(|(_, y)| matches!(y, Tall::Px(_)))
    }

    pub(crate) fn find_height(&mut self, id: NodeId) -> Term {
        if self.is_unknown(id) {
            if self.sets_its_height(id) {
                return self.own_height(id);
            }
            let why = self.cx.note("the height of something unknown");
            return self.cx.loose_real(why, Range::from(0));
        }
        if self.node(id).kind == NodeKind::Layer {
            return self.layer_height(id);
        }
        let Some(parent) = self.node(id).parent else {
            return self.share(id, false);
        };
        let model = self.model(parent);
        match model {
            Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                if is_false(&self.given(parent)) && !model.scrolls() {
                    // Usually it is as high as its content, and then so is everything in it.
                    let natural = self.natural_height(parent);
                    let height = self.height(parent);
                    if natural == height {
                        return self.own_height(id);
                    }
                }
                self.share(id, false)
            }
            Model::Row | Model::ScrollX => {
                let places = self.place_y(id);
                let stretches = places.is(|p| *p == Place::Stretch);
                let own = self.partly_own_height(id, parent);
                if is_false(&stretches) {
                    return own;
                }
                let room = self.room_y(Some(parent));
                let whole = self.limit_height(id, room);
                self.cx.ite(&stretches, whole, own)
            }
            Model::Flow => self.flow_child_height(id, parent),
            Model::Box => {
                let room = self.room_y(Some(parent));
                self.height_in_cell(id, &room)
            }
            Model::Grid => {
                let cell = self.grid_cell(id, parent);
                self.height_in_cell(id, &cell.height)
            }
            Model::Free | Model::Leaf => {
                if let Some(spot) = self.spot(id, parent) {
                    self.link_heights(id, parent);
                    return spot.height;
                }
                let why = self.cx.note("how a `layout` places its children");
                let height = self.cx.loose_real(why, Range::from(0));
                self.limit_height(id, height)
            }
        }
    }

    /// The height of a child of a row that isn't stretched: a part of the row, or its own.
    pub(crate) fn partly_own_height(&mut self, id: NodeId, parent: NodeId) -> Term {
        let wants = self.wants(id);
        let is_part = wants.y.is(|y| matches!(y, Tall::Part(_)));
        let own = if is_true(&is_part) && is_true(&self.room_given(Some(parent))) {
            Term::zero()
        } else {
            self.own_height(id)
        };
        if is_false(&is_part) {
            return own;
        }
        let given = is_part & self.room_given(Some(parent));
        if is_false(&given) {
            return own;
        }
        let part = self.pick(&wants.y, |g, y| match y {
            Tall::Part(p) => {
                let room = g.room_y(Some(parent));
                g.cx.mul(p, &room)
            }
            _ => Term::zero(),
        });
        let part = self.limit_height(id, part);
        self.cx.ite(&given, part, own)
    }

    fn height_in_cell(&mut self, id: NodeId, cell: &Term) -> Term {
        let wants = self.wants(id);
        let stretches = self.place_y(id).is(|p| *p == Place::Stretch);
        let height = self.pick(&wants.y, |g, y| {
            if let Tall::Part(p) = y {
                return g.cx.mul(p, cell);
            }
            if is_true(&stretches) {
                return cell.clone();
            }
            let own = g.own_height(id);
            g.cx.ite(&stretches, cell.clone(), own)
        });
        // Its own height is within its limits already.
        if is_false(&stretches) && !wants.y.iter().any(|(_, y)| matches!(y, Tall::Part(_))) {
            return height;
        }
        self.limit_height(id, height)
    }

    fn layer_height(&mut self, id: NodeId) -> Term {
        let wants = self.wants(id);
        let space = self.window.1.clone();
        let height = self.pick(&wants.y, |g, y| match y {
            Tall::Px(v) => v.clone(),
            Tall::Part(p) => g.cx.mul(p, &space),
            Tall::Fill(_) => space.clone(),
            _ => g.content_height(id),
        });
        let style = self.style(id);
        let height = style.max_height.at_most(&mut self.cx, height);
        let height = self.cx.min([height, space]);
        let height = style.min_height.at_least(&mut self.cx, height);
        let frame = self.frame_y(id);
        self.cx.max([height, frame])
    }
}
