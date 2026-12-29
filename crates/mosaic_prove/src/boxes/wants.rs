//! What a node asks of its parent.

use std::rc::Rc;

use mosaic_abi::{Align, Axis, NodeKind};
use mosaic_solver::{Formula, Term};

use super::{Cases, Child, Content, Ext, Geometry, NodeId, Tracks};
use crate::math::is_false;

/// How a node treats its children, as `Model` in `mosaic_layout`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Model {
    Row,
    Column,
    Box,
    Grid,
    Flow,
    ScrollX,
    ScrollY,
    ScrollBoth,
    Layer,
    /// Children can be anywhere: placed by a program, or something else that isn't known.
    Free,
    Leaf,
}

/// The direction in which a parent shares space.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Main {
    Horizontal,
    Vertical,
    Cell,
    Free,
}

impl Model {
    pub fn main(self) -> Main {
        match self {
            Self::Row | Self::Flow | Self::ScrollX => Main::Horizontal,
            Self::Column | Self::ScrollY | Self::ScrollBoth | Self::Layer => Main::Vertical,
            Self::Box | Self::Grid => Main::Cell,
            Self::Free | Self::Leaf => Main::Free,
        }
    }

    pub fn scrolls(self) -> bool {
        matches!(self, Self::ScrollX | Self::ScrollY | Self::ScrollBoth)
    }

    /// Scrolls sideways.
    pub fn hides_x(self) -> bool {
        matches!(self, Self::ScrollX | Self::ScrollBoth)
    }
}

/// How high a node wants to be.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tall {
    Auto,
    Hug,
    ByWidth,
    Fill(Term),
    Px(Term),
    Part(Term),
}

/// What a node asks for.
#[derive(Clone, Debug)]
pub(crate) struct Wants {
    pub x: Cases<Ext>,
    pub y: Cases<Tall>,
    /// A picture that takes the space it is given and has no size of its own.
    pub covers: Formula,
    /// A picture that can shrink to nothing.
    pub yields: Formula,
}

impl Wants {
    pub fn fills_x(&self) -> Formula {
        self.x.is(|x| matches!(x, Ext::Fill(_)))
    }

    pub fn fills_y(&self) -> Formula {
        self.y.is(|y| matches!(y, Tall::Fill(_)))
    }

    pub fn by_width(&self) -> Formula {
        self.y.is(|y| *y == Tall::ByWidth)
    }

    /// Percentages inside can refer to its height.
    pub fn gives_height(&self) -> Formula {
        self.y.is(|y| matches!(y, Tall::Px(_) | Tall::ByWidth))
    }
}

/// Placement along one axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Start,
    Center,
    End,
    Stretch,
    Baseline,
}

impl Place {
    pub fn offset(self, free: Term) -> Term {
        match self {
            Self::Center => free / 2,
            Self::End => free,
            _ => Term::zero(),
        }
    }
}

pub(crate) fn sideways(align: Align) -> Place {
    match align {
        Align::Center | Align::Top | Align::Bottom => Place::Center,
        Align::End | Align::TopEnd | Align::BottomEnd => Place::End,
        Align::Stretch => Place::Stretch,
        _ => Place::Start,
    }
}

pub(crate) fn up_and_down(align: Align) -> Place {
    match align {
        Align::Center => Place::Center,
        Align::End | Align::BottomStart | Align::Bottom | Align::BottomEnd => Place::End,
        Align::Stretch => Place::Stretch,
        Align::Baseline => Place::Baseline,
        _ => Place::Start,
    }
}

/// The same in a `Box`, where `.start` and `.end` are the middle of those sides, since the corners have names of their own.
pub(crate) fn up_and_down_in_box(align: Align) -> Place {
    match align {
        Align::Start | Align::End => Place::Center,
        _ => up_and_down(align),
    }
}

/// The part that places things sideways in a `Grid`, where only the names of corners and edges say something about that.
fn sideways_in_grid(align: Align) -> Place {
    match align {
        Align::Start | Align::Center | Align::End | Align::Baseline => Place::Stretch,
        _ => sideways(align),
    }
}

/// Whether one of these columns or rows shares what is free.
pub(crate) fn has_share(list: &[Cases<Ext>]) -> bool {
    let is_share = |(_, e): (&Formula, &Ext)| matches!(e, Ext::Fill(_));
    list.iter().any(|cases| cases.iter().any(is_share))
}

impl Geometry<'_> {
    pub(crate) fn model(&self, id: NodeId) -> Model {
        let node = self.node(id);
        match node.kind {
            NodeKind::Row => Model::Row,
            NodeKind::Column => Model::Column,
            NodeKind::Box => Model::Box,
            NodeKind::Grid => Model::Grid,
            NodeKind::Flow => Model::Flow,
            NodeKind::Scroll => match node.style.axis.only() {
                Some(Axis::Vertical) => Model::ScrollY,
                Some(Axis::Horizontal) => Model::ScrollX,
                Some(Axis::Both) => Model::ScrollBoth,
                None => Model::Free,
            },
            NodeKind::Layer => Model::Layer,
            NodeKind::Custom => Model::Free,
            _ => Model::Leaf,
        }
    }

    /// Nothing is known about it.
    pub(crate) fn is_unknown(&self, id: NodeId) -> bool {
        let node = self.node(id);
        matches!(node.content, Content::Unknown)
            || (node.kind == NodeKind::Scroll && node.style.axis.only().is_none())
    }

    pub(crate) fn is_image(&self, id: NodeId) -> bool {
        matches!(self.node(id).content, Content::Image { .. })
    }

    pub(crate) fn is_icon(&self, id: NodeId) -> bool {
        matches!(self.node(id).content, Content::Icon(_))
    }

    /// A picture or icon whose own ratio counts, because `aspect` isn't set. It is that of the drawing, without padding and border.
    pub(crate) fn has_picture_ratio(&self, id: NodeId) -> Formula {
        let shown = match &self.node(id).content {
            Content::Image { loaded, .. } => loaded.clone(),
            Content::Icon(_) => Formula::TRUE,
            _ => return Formula::FALSE,
        };
        shown & !self.cx.lt(&Term::zero(), &self.node(id).style.aspect)
    }

    /// Its width follows from its height, or the other way around.
    pub(crate) fn has_ratio(&self, id: NodeId) -> Formula {
        if self.is_icon(id) {
            return Formula::TRUE;
        }
        self.has_picture_ratio(id) | self.cx.lt(&Term::zero(), &self.node(id).style.aspect)
    }

    /// The children of this node are beside each other, so that `fill` is about their width.
    pub(crate) fn is_beside_others(&self, parent: NodeId) -> bool {
        self.model(parent).main() == Main::Horizontal
    }

    /// The main axis of the parent.
    pub(crate) fn main_around(&self, id: NodeId) -> Main {
        let node = self.node(id);
        match node.parent {
            Some(parent) if node.kind != NodeKind::Layer => self.model(parent).main(),
            _ => Main::Vertical,
        }
    }

    /// What a node asks for, by the rules of the language.
    pub(crate) fn wants(&mut self, id: NodeId) -> Rc<Wants> {
        if let Some(wants) = self.wants.get(&id) {
            return wants.clone();
        }
        self.limit_layer(id);
        let main = self.main_around(id);
        let mut style = self.style(id);
        if self.is_icon(id) {
            // A length is that of the drawing. Padding and border come on top of it.
            let (x, y) = (style.inset_x(), style.inset_y());
            let with = |own: &Cases<Ext>, frame: &Term| {
                own.map(|e| match e {
                    Ext::Px(v) => Ext::Px(v + frame),
                    other => other.clone(),
                })
            };
            let (width, height) = (with(&style.width, &x), with(&style.height, &y));
            let style = Rc::make_mut(&mut style);
            (style.width, style.height) = (width, height);
        }
        let filled = self.cx.lt(&Term::zero(), &style.fill);
        let sideways = matches!(main, Main::Horizontal | Main::Cell);
        let upwards = matches!(main, Main::Vertical | Main::Cell);
        let with_fill = |on: bool, own: &Cases<Ext>| {
            if !on {
                return own.clone();
            }
            Cases::split(
                &filled,
                || Cases::one(Ext::Fill(style.fill.clone())),
                || own.clone(),
            )
        };
        let asked_x = with_fill(sideways, &style.width);
        let mut asked_y = with_fill(upwards, &style.height);
        if self.is_image(id) && self.node(id).uses_height {
            // The picture doesn't decide the height that it goes by, and asks for the same before it is there.
            let by_itself = !&self.cx.lt(&Term::zero(), &style.aspect);
            asked_y = asked_y.then(|e| match e {
                Ext::Auto | Ext::Hug => Cases::either(&by_itself, Ext::Fill(1.into()), e.clone()),
                other => Cases::one(other.clone()),
            });
        }
        let has_auto = |cases: &Cases<Ext>| cases.iter().any(|(_, e)| *e == Ext::Auto);
        let fills_x = if has_auto(&asked_x) {
            self.fills(id, true)
        } else {
            Formula::FALSE
        };
        let fills_y = if has_auto(&asked_y) {
            self.fills(id, false)
        } else {
            Formula::FALSE
        };
        let own_width = {
            let content = style.width.is(|e| matches!(e, Ext::Auto | Ext::Hug));
            if self.node(id).uses_width {
                Formula::FALSE
            } else if sideways {
                content & !&filled
            } else {
                content
            }
        };
        let (image, icon) = (self.is_image(id), self.is_icon(id));
        let ratio = self.has_ratio(id);

        // Width.
        let mut x = asked_x.then(|e| match e {
            Ext::Auto => Cases::either(&fills_x, Ext::Fill(1.into()), Ext::Auto),
            other => Cases::one(other.clone()),
        });
        let heights = if image { &asked_y } else { &style.height };
        let by_height = heights.is(|e| matches!(e, Ext::Px(_))) & &ratio & &own_width;
        if !is_false(&by_height) {
            let heights = heights.clone();
            let from_height = self.pick(&heights, |g, e| match e {
                Ext::Px(v) => {
                    let limited = g.limit_height(id, v.clone());
                    g.width_for(id, limited)
                }
                _ => Term::zero(),
            });
            let otherwise = x.clone();
            x = Cases::split(
                &by_height,
                || Cases::one(Ext::Px(from_height.clone())),
                || otherwise.clone(),
            );
        }
        let covers = if image {
            asked_y.is(|e| matches!(e, Ext::Fill(_) | Ext::Part(_)))
        } else {
            Formula::FALSE
        };
        let covering = covers.clone() & &own_width;
        if !is_false(&covering) {
            let otherwise = x.clone();
            x = Cases::split(
                &covering,
                || Cases::one(Ext::Fill(1.into())),
                || otherwise.clone(),
            );
        }
        if icon {
            let natural = self.natural_width(id);
            x = x.map(|e| match e {
                Ext::Auto | Ext::Hug => Ext::Px(natural.clone()),
                other => other.clone(),
            });
        }
        let yields = if image || icon {
            let unlimited = !style.max_width.lengths().set;
            Formula::or(x.iter().map(|(when, e)| {
                let yields = match e {
                    Ext::Part(_) => Formula::TRUE,
                    Ext::Fill(_) if main != Main::Horizontal => Formula::TRUE,
                    _ => unlimited.clone(),
                };
                when.clone() & yields
            }))
        } else {
            Formula::FALSE
        };

        // Height.
        let y = asked_y.then(|e| match e {
            Ext::Auto => Cases::split(
                &ratio,
                || Cases::one(Tall::ByWidth),
                || Cases::either(&fills_y, Tall::Fill(1.into()), Tall::Auto),
            ),
            Ext::Hug => Cases::either(&ratio, Tall::ByWidth, Tall::Hug),
            Ext::Fill(w) => Cases::one(Tall::Fill(w.clone())),
            Ext::Px(v) => Cases::one(Tall::Px(v.clone())),
            Ext::Part(p) => Cases::one(Tall::Part(p.clone())),
        });
        let wants = Rc::new(Wants {
            x: x.merged(),
            y: y.merged(),
            covers,
            yields,
        });
        self.wants.insert(id, wants.clone());
        wants
    }

    /// Whether something inside fills the width or the height.
    fn fills(&mut self, id: NodeId, sideways: bool) -> Formula {
        if let Some(known) = self.fills.get(&(id, sideways)) {
            return known.clone();
        }
        let model = self.model(id);
        let node = self.node(id);
        let uses_side = if sideways {
            node.uses_width
        } else {
            node.uses_height
        };
        let fills = if uses_side {
            Formula::TRUE
        } else if self.is_unknown(id) {
            let why = self.cx.note("whether something unknown fills its parent");
            self.cx.loose_truth(why)
        } else {
            match model {
                Model::Leaf | Model::Free => Formula::FALSE,
                Model::Grid if sideways => self.node(id).style.columns.is(|tracks| match tracks {
                    Tracks::Count(_) | Tracks::Fit { .. } => true,
                    Tracks::List(list) => has_share(list),
                }),
                Model::Grid | Model::ScrollBoth => Formula::FALSE,
                Model::ScrollX if sideways => Formula::FALSE,
                Model::ScrollY | Model::Flow if !sideways => Formula::FALSE,
                _ => {
                    let along = if sideways {
                        Main::Horizontal
                    } else {
                        Main::Vertical
                    };
                    let mut any = Vec::new();
                    for child in self.nodes_inside(id) {
                        let wants = self.wants(child);
                        let mut fills = if sideways {
                            wants.fills_x()
                        } else {
                            wants.fills_y()
                        };
                        if model.main() != along {
                            fills = fills & !&wants.covers;
                        }
                        any.push(self.node(child).when.clone() & fills);
                    }
                    let any = Formula::or(any);
                    match model {
                        _ if is_false(&any) => any,
                        // Otherwise what fills is as large as the others make the box, or as the content of a layer beside a view.
                        Model::Box => any & !self.has_others(id, sideways),
                        Model::Layer => any & !&self.node(id).style.beside,
                        _ => any,
                    }
                }
            }
        };
        self.fills.insert((id, sideways), fills.clone());
        fills
    }

    /// Whether a `Box` has something inside that doesn't fill it. That decides how large the box is, and not what fills it.
    fn has_others(&mut self, id: NodeId, sideways: bool) -> Formula {
        if let Some(known) = self.others.get(&(id, sideways)) {
            return known.clone();
        }
        let mut any = Vec::new();
        for child in self.inside(id) {
            let (nodes, is_group) = match child {
                Child::One(child) => (vec![child], false),
                Child::Rest(rest) => {
                    let like = self.like(rest).into_iter();
                    (like.map(|(child, _)| child).collect(), true)
                }
            };
            for child in nodes {
                let wants = self.wants(child);
                let fills = if sideways {
                    wants.fills_x()
                } else {
                    wants.fills_y()
                };
                let mut other = !&fills;
                if is_group && !is_false(&fills) && !is_false(&other) {
                    // The one that stands for the group may fill while another one doesn't.
                    let why = self.cx.note("which items of a list fill");
                    other = other | self.cx.loose_truth(why);
                }
                any.push(self.node(child).when.clone() & other);
            }
        }
        let any = Formula::or(any);
        self.others.insert((id, sideways), any.clone());
        any
    }

    /// Whether a child of a `Box` fills it while something else decides how large the box is.
    pub(crate) fn fills_beside_others(&mut self, id: NodeId, sideways: bool) -> Formula {
        let Some(parent) = self.node(id).parent else {
            return Formula::FALSE;
        };
        let wants = self.wants(id);
        let fills = if sideways {
            wants.fills_x()
        } else {
            wants.fills_y()
        };
        if is_false(&fills) {
            return fills;
        }
        fills & self.has_others(parent, sideways)
    }

    /// The nodes that take part in the layout of `id`, including those that stand for others.
    pub(crate) fn nodes_inside(&self, id: NodeId) -> Vec<NodeId> {
        let mut all = Vec::new();
        for child in self.inside(id) {
            match child {
                Child::One(child) => all.push(child),
                Child::Rest(rest) => all.extend(
                    self.rest(rest)
                        .like
                        .iter()
                        .map(|(n, _)| *n)
                        .filter(|n| self.node(*n).kind != NodeKind::Layer),
                ),
            }
        }
        all
    }

    /// It is or holds a scroll.
    pub(crate) fn scrolls_inside(&mut self, id: NodeId) -> Formula {
        if let Some(known) = self.scrolls_inside.get(&id) {
            return known.clone();
        }
        let scrolls = if self.node(id).uses_height {
            Formula::TRUE
        } else if self.is_unknown(id) {
            let why = self.cx.note("whether something unknown scrolls");
            self.cx.loose_truth(why)
        } else {
            match self.model(id) {
                Model::ScrollY | Model::ScrollBoth => Formula::TRUE,
                Model::Leaf | Model::Free | Model::Flow => Formula::FALSE,
                _ if is_false(&self.passes_height_on(id)) => Formula::FALSE,
                _ => {
                    let mut any = Vec::new();
                    for child in self.nodes_inside(id) {
                        let scrolls = self.scrolls_inside(child);
                        let scrolls = self.if_flexible(child, scrolls);
                        any.push(self.node(child).when.clone() & scrolls);
                    }
                    self.passes_height_on(id) & Formula::or(any)
                }
            }
        };
        self.scrolls_inside.insert(id, scrolls.clone());
        scrolls
    }

    /// Whether what is inside can become lower with a container. In a `Grid` only a row that shares the height does.
    fn passes_height_on(&self, id: NodeId) -> Formula {
        match self.model(id) {
            Model::Grid => self.node(id).style.rows.is(|rows| has_share(rows)),
            _ => Formula::TRUE,
        }
    }

    /// It cuts or scrolls what doesn't fit, or holds something that does, so it can take less height than its content.
    fn shrinks(&mut self, id: NodeId) -> Formula {
        if let Some(known) = self.shrinks.get(&id) {
            return known.clone();
        }
        let shrinks = if self.node(id).uses_height {
            Formula::TRUE
        } else if self.is_unknown(id) {
            let why = self.cx.note("whether something unknown can shrink");
            let scrolls = self.scrolls_inside(id);
            self.cx.loose_truth(why) | scrolls
        } else {
            let inside = match (&self.node(id).content, self.model(id)) {
                (Content::Field(_, several), _) => several.clone(),
                (_, Model::ScrollY | Model::ScrollBoth) => Formula::TRUE,
                (_, Model::Leaf | Model::Free | Model::Flow) => Formula::FALSE,
                _ if is_false(&self.passes_height_on(id)) => Formula::FALSE,
                (_, model) => {
                    let mut any = Vec::new();
                    for child in self.nodes_inside(id) {
                        let mut gives = self.can_shrink(child);
                        if model.main() != Main::Vertical && !is_false(&gives) {
                            // In a row or a cell, only what is stretched becomes less high with its parent.
                            let scrolls = self.scrolls_inside(child);
                            let stretches = self.place_y(child).is(|p| *p == Place::Stretch);
                            gives = gives & (scrolls | stretches);
                        }
                        any.push(self.node(child).when.clone() & gives);
                    }
                    self.passes_height_on(id) & Formula::or(any)
                }
            };
            if self.is_image(id) || self.is_icon(id) {
                inside
            } else {
                inside | &self.node(id).style.clip
            }
        };
        self.shrinks.insert(id, shrinks.clone());
        shrinks
    }

    pub(crate) fn can_shrink(&mut self, id: NodeId) -> Formula {
        let shrinks = self.shrinks(id);
        self.if_flexible(id, shrinks)
    }

    /// Something that only matters if the height depends on the content or on what is around.
    fn if_flexible(&mut self, id: NodeId, holds: Formula) -> Formula {
        if is_false(&holds) {
            return holds;
        }
        let wants = self.wants(id);
        let flexible = |y: &Tall| matches!(y, Tall::Auto | Tall::Hug | Tall::Fill(_));
        holds & wants.y.is(flexible)
    }

    /// How low it can be in a column if it can shrink, before its limits.
    pub(crate) fn least_height(&mut self, id: NodeId) -> Term {
        let node = self.node(id);
        let Content::Field(text, several) = node.content.clone() else {
            return Term::zero();
        };
        if node.uses_height {
            return Term::zero();
        }
        let height = &text.line + self.frame_y(id);
        self.cx.only_if(&several, height)
    }

    /// `align` of a container, with the default of its kind.
    pub(crate) fn align_of(&self, id: NodeId) -> Cases<Align> {
        let model = self.model(id);
        match model {
            Model::ScrollX | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                Cases::one(Align::Stretch)
            }
            _ => {
                let default = if matches!(model, Model::Row | Model::Flow) {
                    Align::Center
                } else {
                    Align::Stretch
                };
                self.node(id)
                    .style
                    .align
                    .map(|align| align.unwrap_or(default))
            }
        }
    }

    /// `align_self`, or else what the parent says.
    pub(crate) fn align_in(&self, id: NodeId) -> Cases<Align> {
        let node = self.node(id);
        let around = match node.parent {
            Some(parent) if node.kind != NodeKind::Layer => self.align_of(parent),
            _ => Cases::one(Align::Stretch),
        };
        node.style.align_self.then(|own| match own {
            Some(align) => Cases::one(*align),
            None => around.clone(),
        })
    }

    pub(crate) fn place_x(&self, id: NodeId) -> Cases<Place> {
        let node = self.node(id);
        let in_grid = node.kind != NodeKind::Layer
            && (node.parent).is_some_and(|parent| self.model(parent) == Model::Grid);
        let place = if in_grid { sideways_in_grid } else { sideways };
        self.align_in(id).map(|align| place(*align)).merged()
    }

    pub(crate) fn place_y(&mut self, id: NodeId) -> Cases<Place> {
        let wants = self.wants(id);
        let style = self.style(id);
        let align = self.align_in(id);
        let scrolls = self.scrolls_inside(id);
        let free = style.align_self.is(Option::is_none) & !&style.max_height.set;
        wants
            .y
            .then(|y| {
                let stretches = match y {
                    Tall::Fill(_) => return Cases::one(Place::Stretch),
                    Tall::Auto => scrolls.clone() & &free,
                    _ => Formula::FALSE,
                };
                let by_align = || {
                    align.map(|align| match up_and_down(*align) {
                        Place::Stretch if *y != Tall::Auto => Place::Start,
                        Place::Baseline if matches!(y, Tall::Part(_)) => Place::Start,
                        place => place,
                    })
                };
                Cases::split(&stretches, || Cases::one(Place::Stretch), by_align)
            })
            .merged()
    }
}
