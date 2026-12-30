//! Layout as constraints.
//!
//! [`Geometry`] holds a tree of nodes whose styles are terms and formulas, and answers with a [`Term`] for any size or position of any node.
//! A term is made when it is first asked for, together with the facts that it needs, so a question about one view never pays for the rest of
//! the tree.
//!
//! The rules are those of `mosaic_layout`, in the same order: how wide content is (`widths`), how space on a line is shared (`flex`), how
//! high things are (`heights`) and where they go (`place`, `grid`, `flow`, `layer`). Numbers are exact here. The engine computes with 32
//! bits, so its results may differ by up to [`TOLERANCE`]; where that decides something, both outcomes are allowed.
//!
//! What isn't linear is replaced by a variable that is only known to be in some range, and noted in [`Cx::loose`].

mod custom;
mod flex;
mod flow;
mod grid;
mod heights;
mod layer;
mod place;
mod plain;
mod rest;
mod style;
mod text;
mod wants;
mod widths;

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::{NodeKind, Sticky};
use mosaic_solver::{Formula, Rational, Term};

pub(crate) use custom::{Answer, Answers, Arrange, Arranged, Measured, Spot};
pub(crate) use layer::gaps_around;
pub(crate) use style::Within;
pub use style::{Cases, Ext, Limit, Sides, Style, Tracks};
pub use text::{Lines, TextBox};

use crate::math::{Cx, Range, is_false, is_true};
use flex::{Item, Shares};
use rest::What;
use wants::{Tall, Wants};

/// How far the engine's results may be from the exact ones, in px: 1/64.
pub fn tolerance() -> Rational {
    Rational::new(1, 64)
}

/// The largest window that layout is exact for, in px.
pub const WIDEST: i64 = 16384;

/// A node of the tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeId(pub u32);

/// Some items of a list whose length isn't known, which are only known as a whole.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct RestId(pub u32);

/// Something in a list of children.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Child {
    /// A node.
    One(NodeId),
    /// Any number of nodes.
    Rest(RestId),
}

/// What a node shows besides its children.
#[derive(Clone, Debug, Default)]
pub enum Content {
    /// Nothing that matters to layout.
    #[default]
    Nothing,
    /// A paragraph.
    Text(Rc<TextBox>),
    /// A field for text, as high as its lines. If the condition holds, it scrolls lines that don't fit, and can be as low as one of them.
    Field(Rc<TextBox>, Formula),
    /// A picture. The size is 0 by 0 where `loaded` doesn't hold.
    Image {
        /// The size of the picture is known.
        loaded: Formula,
        /// Its width.
        width: Term,
        /// Its height.
        height: Term,
    },
    /// An icon, as large as its drawing.
    Icon(Term),
    /// Things in space, whose picture is there in any size.
    Scene,
    /// Something of which nothing is known: a slot, a native view, or a component that is too deep inside.
    Unknown,
}

/// A node.
#[derive(Clone, Debug)]
pub struct Node {
    /// What it is.
    pub kind: NodeKind,
    /// Its style.
    pub style: Rc<Style>,
    /// What it shows.
    pub content: Content,
    /// The node around it.
    pub parent: Option<NodeId>,
    /// The nodes inside, in order, including layers.
    pub children: Vec<Child>,
    /// When it is there, if its parent is.
    pub when: Formula,
    /// What it shows goes by its width, and so has no say in that. See `Tree::uses_width` in `mosaic_layout`.
    pub uses_width: bool,
    /// The same for its height.
    pub uses_height: bool,
}

/// A group of nodes of which only sums and extremes are known.
#[derive(Clone, Debug)]
pub struct Rest {
    /// The node they are in.
    pub parent: NodeId,
    /// How many there are.
    pub count: Term,
    /// The nodes of one of them, which stands for any of them: what always holds for it holds for each of the group. The condition is when
    /// a node belongs to its item.
    pub like: Vec<(NodeId, Formula)>,
}

/// Something that can be asked about a node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Metric {
    /// Width of content without wrapping, padding and border included, before limits.
    Natural,
    /// Least width of content, likewise.
    Least,
    /// Width.
    Width,
    /// Height of content at the width it has, likewise.
    NaturalHeight,
    /// Height when nothing around it has a say.
    OwnHeight,
    /// Height.
    Height,
    /// Distance from the start of the parent's box.
    X,
    /// Distance from the top of the parent's box.
    Y,
    /// Distance from the start of the component.
    Left,
    /// Distance from the top of the component.
    Top,
    /// Distance from its top to its first baseline.
    Baseline,
    /// How far a child of a grid moves down to line up its baseline.
    Shift,
    /// How far the content of a scroll has moved to the start.
    ScrolledX,
    /// How far the content of a scroll has moved up.
    ScrolledY,
}

/// A tree of nodes with symbolic styles, and what was found out about it.
pub struct Geometry<'p> {
    /// Decides, and knows ranges.
    pub cx: Cx,
    /// The nodes. Parents come before their children.
    pub nodes: Vec<Node>,
    /// Groups of nodes.
    pub rests: Vec<Rest>,
    /// The size of the window.
    pub window: (Term, Term),
    /// It runs from right to left. Known when a view has a direction of its own.
    pub window_rtl: Formula,
    /// The width that the root gets, unless it decides that itself.
    pub given_width: Term,
    /// The height that the root gets, if it fills or can be cut short.
    pub given_height: Term,
    known: HashMap<(NodeId, Metric), Term>,
    /// Being computed. Asking for one of these again means that conditions make a circle that the engine doesn't have.
    open: Vec<(NodeId, Metric)>,
    wants: HashMap<NodeId, Rc<Wants>>,
    fills: HashMap<(NodeId, bool), Formula>,
    shrinks: HashMap<NodeId, Formula>,
    scrolls_inside: HashMap<NodeId, Formula>,
    others: HashMap<(NodeId, bool), Formula>,
    given: HashMap<NodeId, Formula>,
    shares: HashMap<(NodeId, bool, bool), Rc<Shares>>,
    items: HashMap<(NodeId, bool), Rc<Item>>,
    grids: HashMap<NodeId, Rc<grid::Grid>>,
    rows: HashMap<(NodeId, bool), Rc<grid::Rows>>,
    flows: HashMap<NodeId, Rc<flow::Lines>>,
    lines: HashMap<NodeId, Rc<heights::Line>>,
    loose: HashMap<RestId, Rc<rest::Loose>>,
    /// What runs for a node with a `layout`.
    layouts: HashMap<NodeId, Rc<dyn Arrange<'p> + 'p>>,
    /// Where it put its children: if its height is up to it, and in the end.
    arranged: HashMap<(NodeId, bool), Option<Rc<Arranged>>>,
    /// The nodes whose `arrange` runs now.
    running: Vec<NodeId>,
    /// In an example that was laid out: which children of a `layout` it placed.
    pub(crate) shown_in_run: HashMap<NodeId, bool>,
    /// How far each scroll was moved, for looking at the case where nothing was.
    scrolls: Vec<Term>,
    /// Layers have the limits that a scene gives them: no larger than the window, and parts of what they are attached to.
    /// `mosaic_layout` by itself knows nothing about that.
    pub limits_layers: bool,
    /// Layers whose style has these limits already.
    limited: Vec<NodeId>,
}

impl<'p> Geometry<'p> {
    /// Without nodes, in a window of any size.
    pub fn new(mut cx: Cx) -> Self {
        let size = |cx: &mut Cx, name: &str| cx.real(name, Range::new(0, WIDEST));
        let window = (
            size(&mut cx, "window.width"),
            size(&mut cx, "window.height"),
        );
        let given_width = size(&mut cx, "given width");
        let given_height = size(&mut cx, "given height");
        Self {
            cx,
            nodes: Vec::new(),
            rests: Vec::new(),
            window,
            window_rtl: Formula::FALSE,
            given_width,
            given_height,
            known: HashMap::new(),
            open: Vec::new(),
            wants: HashMap::new(),
            fills: HashMap::new(),
            shrinks: HashMap::new(),
            scrolls_inside: HashMap::new(),
            others: HashMap::new(),
            given: HashMap::new(),
            shares: HashMap::new(),
            items: HashMap::new(),
            grids: HashMap::new(),
            rows: HashMap::new(),
            flows: HashMap::new(),
            lines: HashMap::new(),
            loose: HashMap::new(),
            layouts: HashMap::new(),
            arranged: HashMap::new(),
            running: Vec::new(),
            shown_in_run: HashMap::new(),
            scrolls: Vec::new(),
            limits_layers: true,
            limited: Vec::new(),
        }
    }

    /// Adds a node as the last child of `parent`.
    pub fn add(
        &mut self,
        parent: Option<NodeId>,
        kind: NodeKind,
        style: Style,
        content: Content,
        when: Formula,
    ) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            style: Rc::new(style),
            content,
            parent,
            children: Vec::new(),
            when,
            uses_width: false,
            uses_height: false,
        });
        if let Some(parent) = parent {
            self.node_mut(parent).children.push(Child::One(id));
        }
        id
    }

    /// Adds a group of nodes as the last child of `parent`.
    pub fn add_rest(
        &mut self,
        parent: NodeId,
        count: Term,
        like: Vec<(NodeId, Formula)>,
    ) -> RestId {
        let id = RestId(self.rests.len() as u32);
        self.rests.push(Rest {
            parent,
            count,
            like,
        });
        self.node_mut(parent).children.push(Child::Rest(id));
        id
    }

    /// The node.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }

    pub(crate) fn rest(&self, id: RestId) -> &Rest {
        &self.rests[id.0 as usize]
    }

    /// When a node is on the screen: it and everything around it is there.
    pub fn there(&self, id: NodeId) -> Formula {
        let mut there = self.node(id).when.clone();
        let mut at = id;
        while let Some(parent) = self.node(at).parent {
            there = self.node(parent).when.clone() & there;
            at = parent;
        }
        there
    }

    pub(crate) fn style(&self, id: NodeId) -> Rc<Style> {
        self.node(id).style.clone()
    }

    /// The nodes that take part in the layout of `id`: not layers, and not those that are never there.
    pub(crate) fn inside(&self, id: NodeId) -> Vec<Child> {
        let takes_part = |child: &&Child| match child {
            Child::One(child) => {
                let child = self.node(*child);
                child.kind != NodeKind::Layer && !is_false(&child.when)
            }
            Child::Rest(rest) => {
                let rest = self.rest(*rest);
                rest.count.as_constant().is_none_or(|n| !n.is_zero())
                    && rest
                        .like
                        .iter()
                        .any(|(n, _)| self.node(*n).kind != NodeKind::Layer)
            }
        };
        self.node(id)
            .children
            .iter()
            .filter(takes_part)
            .copied()
            .collect()
    }

    /// The nodes among [`Self::inside`] that stand for themselves.
    pub(crate) fn singles(&self, id: NodeId) -> Vec<NodeId> {
        let single = |child| match child {
            Child::One(id) => Some(id),
            Child::Rest(_) => None,
        };
        self.inside(id).into_iter().filter_map(single).collect()
    }

    /// The root is as high as its content asks for, unless that scrolls or is about the height that there is.
    ///
    /// Whether a page around a component scrolls isn't up to the component, so it isn't its fault if it gets less.
    pub(crate) fn root_has_its_height(&mut self, root: NodeId) -> Formula {
        let wants = self.wants(root);
        let hugs = wants.y.is(|y| matches!(y, Tall::Auto | Tall::Hug));
        let scrolls = self.scrolls_inside(root);
        if self.is_unknown(root) || is_false(&hugs) || is_true(&scrolls) {
            return Formula::TRUE;
        }
        let height = self.own_height(root);
        !self.there(root) | !hugs | scrolls | height.le(&self.given_height)
    }

    /// How many of some children are there.
    pub(crate) fn count_of(&mut self, children: &[Child]) -> Term {
        self.sum_of(children, What::One)
    }

    /// Answers from what is known, or else asks `find` and remembers what it says.
    pub(crate) fn remember(
        &mut self,
        id: NodeId,
        metric: Metric,
        find: impl FnOnce(&mut Self) -> Term,
    ) -> Term {
        let key = (id, metric);
        if let Some(term) = self.known.get(&key) {
            return term.clone();
        }
        self.limit_layer(id);
        if self.open.contains(&key) {
            // Only possible where the engine would take one of several orders. Any value contains what it does.
            let why = self.cx.note("a size that depends on itself");
            let term = self.cx.loose_real(why, Range::ANY);
            self.known.insert(key, term.clone());
            return term;
        }
        self.open.push(key);
        let term = find(self);
        self.open.pop();
        // The circle above already gave out a variable, which has to be the same number.
        if let Some(early) = self.known.insert(key, term.clone()) {
            self.cx.fact(early.eq(&term));
        }
        term
    }

    /// The term for one of several alternatives: `f` of the one whose condition holds.
    pub(crate) fn pick<T>(
        &mut self,
        cases: &Cases<T>,
        mut f: impl FnMut(&mut Self, &T) -> Term,
    ) -> Term {
        let mut cases = cases.iter().rev();
        let Some((_, last)) = cases.next() else {
            return Term::zero();
        };
        let mut result = f(self, last);
        for (when, case) in cases {
            let term = f(self, case);
            result = self.cx.ite(when, term, result);
        }
        result
    }

    /// How far each scroll that something was asked about has moved. All are 0 when a component appears.
    pub fn scroll_offsets(&self) -> &[Term] {
        &self.scrolls
    }

    /// The width of a node.
    pub fn width(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Width, |g| g.find_width(id))
    }

    /// The height of a node.
    pub fn height(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Height, |g| g.find_height(id))
    }

    /// The distance from the start of the component to the start of the node.
    pub fn left(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Left, |g| g.find_edge(id, true))
    }

    /// The distance from the top of the component to the top of the node.
    pub fn top(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Top, |g| g.find_edge(id, false))
    }

    /// The width that the content of a node would have without limits.
    pub fn natural_width(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Natural, |g| g.find_content_width(id, true))
    }

    /// The least width of the content of a node.
    pub fn least_width(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Least, |g| g.find_content_width(id, false))
    }

    /// The height of the content of a node at the width that it has.
    pub fn natural_height(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::NaturalHeight, |g| g.find_natural_height(id))
    }

    /// Says how large something is or where, instead of asking for it.
    pub(crate) fn know(&mut self, id: NodeId, metric: Metric, value: Term) {
        self.known.insert((id, metric), value);
    }

    /// What is known already.
    pub(crate) fn known(&self, id: NodeId, metric: Metric) -> Option<Term> {
        self.known.get(&(id, metric)).cloned()
    }

    /// How far to the right or down a node is from where layout puts it: a length, and a part of its own size.
    pub(super) fn moved(&mut self, id: NodeId, sideways: bool) -> Term {
        let style = self.style(id);
        let (length, part) = if sideways {
            (&style.offset_x, &style.offset_x_part)
        } else {
            (&style.offset_y, &style.offset_y_part)
        };
        let is_none = part.as_constant().is_some_and(|part| part.is_zero());
        let moved = if is_none {
            length.clone()
        } else {
            let size = if sideways {
                self.width(id)
            } else {
                self.height(id)
            };
            length + self.cx.mul(part, &size)
        };
        if !sideways {
            return moved;
        }
        let turned = self.turned(id);
        self.cx.ite(&turned, -&moved, moved.clone())
    }

    fn find_edge(&mut self, id: NodeId, sideways: bool) -> Term {
        if self.node(id).kind == NodeKind::Layer {
            return self.layer_edge(id, sideways);
        }
        let Some(parent) = self.node(id).parent else {
            return Term::zero();
        };
        let style = self.style(id);
        let stuck = self.stuck(&style.sticky, sideways);
        if sideways {
            let mut at = self.x(id) + stuck - self.scrolled(parent, true);
            let turned = self.turned(parent);
            if !is_false(&turned) {
                let back = self.width(parent) - &at - self.width(id);
                at = self.cx.ite(&turned, back, at);
            }
            self.left(parent) + at + self.moved(id, true)
        } else {
            let at = self.top(parent) + self.y(id) + self.moved(id, false) + stuck;
            at - self.scrolled(parent, false)
        }
    }

    /// Whether what is in a node runs from right to left.
    fn is_rtl(&self, id: NodeId) -> Formula {
        let mut result = Formula::FALSE;
        let mut left = Formula::TRUE;
        let mut at = Some(id);
        while let Some(id) = at {
            let node = self.node(id);
            if let Some([is_set, is_right]) = &node.style.rtl {
                result = result | left.clone() & is_set & is_right;
                left = left & !is_set;
            }
            at = node.parent;
        }
        result | left & &self.window_rtl
    }

    /// Whether what is in a node runs against the direction of the root, whose start is where the component is measured from.
    pub(crate) fn turned(&self, id: NodeId) -> Formula {
        let (mut root, mut has_own) = (id, false);
        while let Some(parent) = self.node(root).parent {
            has_own |= self.node(root).style.rtl.is_some();
            root = parent;
        }
        if !has_own {
            return Formula::FALSE;
        }
        let (own, around) = (self.is_rtl(id), self.is_rtl(root));
        own.clone() & !&around | !own & around
    }

    /// How far a view that sticks to an edge is from its place.
    fn stuck(&mut self, sticky: &Cases<Sticky>, sideways: bool) -> Term {
        if sticky.only() == Some(&Sticky::Off) {
            return Term::zero();
        }
        let why = self.cx.note("where a view with `sticky` is");
        self.pick(sticky, |g, edge| {
            let moves = match edge {
                Sticky::Off => false,
                Sticky::Top | Sticky::Bottom => !sideways,
                Sticky::Start | Sticky::End => sideways,
            };
            if moves {
                g.cx.loose_real(why, Range::ANY)
            } else {
                Term::zero()
            }
        })
    }
}
