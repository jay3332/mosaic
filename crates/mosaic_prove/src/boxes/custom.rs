//! What a `layout` of the program does with its children: its `arrange` runs on sizes that aren't known.
//!
//! As in the engine, it runs once without any limit, which gives the natural width, once with the width that it got, which gives the height, and
//! once more if it is higher or lower than that. A child is as high as its own layout says at the width that `arrange` asks about, so that part of
//! the tree is laid out for each such width by itself ([`Geometry::height_at`]).
//!
//! Where the number of children isn't known, or `arrange` does something that isn't followed, its children can be anywhere, as before.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_solver::{Formula, Rational, Term};

use super::{Child, Geometry, Metric, NodeId, RestId, tolerance};
use crate::math::{Range, is_false};

/// More than any size, as in the engine and as `px.unlimited`.
pub(crate) const UNLIMITED: i64 = 1_000_000_000;

/// The most layouts inside of each other whose `arrange` runs. Each runs the ones inside for every width that it asks about.
const DEEPEST: usize = 6;

/// The sizes that a child had in an example, by its place and the width that was asked for. No width is the natural one.
pub type Answers = HashMap<(usize, Option<Rational>), [Rational; 2]>;

/// What an `arrange` did in an example.
pub enum Answer {
    /// It needs the size of this child at this width first.
    Asks(usize, Option<Rational>),
    /// Children by place, with position, width and perhaps height, and the size of all.
    Done(Vec<PlacedAt>, [Rational; 2]),
}

/// A child, where it is, and the size that was asked for.
pub type PlacedAt = (usize, [Rational; 2], [Option<Rational>; 2]);

/// The code of a `layout`, for one node.
pub trait Arrange<'p> {
    /// Runs `arrange(children, limits)`. Without `heights`, children have any height. `None` if it isn't followed.
    fn arrange(
        &self,
        g: &mut Geometry<'p>,
        children: &[(NodeId, Formula)],
        limits: [Term; 2],
        heights: bool,
    ) -> Option<Arranged>;

    /// Runs it in an example, on children with these natural widths, as far as the answers of the layout go. The error says why that can't
    /// be done.
    fn answer(
        &self,
        naturals: &[Rational],
        limits: &[Rational; 2],
        answers: &Answers,
    ) -> Result<Answer, String>;

    /// Whether it looks at the height that it may have.
    fn uses_height(&self) -> bool;
}

/// Where a `layout` puts a child.
#[derive(Clone, Debug)]
pub struct Spot {
    /// It is placed, and so on the screen.
    pub shown: Formula,
    /// From the start of the content box.
    pub x: Term,
    /// From the top of it.
    pub y: Term,
    /// The width that it gets, within its limits.
    pub width: Term,
    /// The height that it gets, or has.
    pub height: Term,
    /// The code says how high it is.
    pub gives_height: Formula,
}

impl Spot {
    /// A child that isn't placed.
    pub(crate) fn hidden() -> Self {
        Self {
            shown: Formula::FALSE,
            x: Term::zero(),
            y: Term::zero(),
            width: Term::zero(),
            height: Term::zero(),
            gives_height: Formula::FALSE,
        }
    }
}

/// What came out of `arrange`.
#[derive(Clone, Debug)]
pub struct Arranged {
    /// The children.
    pub spots: HashMap<NodeId, Spot>,
    /// The size that it returns, never negative.
    pub size: [Term; 2],
    /// The heights of children that it asked about, by width.
    pub measured: Vec<Measured>,
}

/// A child at some width.
#[derive(Clone, Debug)]
pub struct Measured {
    pub(crate) id: NodeId,
    pub(crate) width: Term,
    pub(crate) height: Term,
    /// What was worked out about it and what is inside.
    pub(crate) part: Part,
}

impl Measured {
    /// A height of which nothing else is known.
    pub(crate) fn of_height(id: NodeId, width: &Term, height: Term) -> Self {
        Self {
            id,
            width: width.clone(),
            height,
            part: Part::default(),
        }
    }
}

/// A node with a `layout`, and whether its height is up to it.
pub(crate) type Run = (NodeId, bool);

/// What is known about a part of the tree that depends on its width.
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    known: Vec<((NodeId, Metric), Term)>,
    shares: Vec<((NodeId, bool, bool), Rc<super::Shares>)>,
    items: Vec<((NodeId, bool), Rc<super::Item>)>,
    grids: Vec<(NodeId, Rc<super::grid::Grid>)>,
    rows: Vec<((NodeId, bool), Rc<super::grid::Rows>)>,
    flows: Vec<(NodeId, Rc<super::flow::Lines>)>,
    lines: Vec<(NodeId, Rc<super::heights::Line>)>,
    loose: Vec<(RestId, Rc<super::rest::Loose>)>,
    arranged: Vec<(Run, Option<Rc<Arranged>>)>,
}

/// Whether something about a node is the same at every width.
fn goes_without_width(metric: Metric) -> bool {
    matches!(metric, Metric::Natural | Metric::Least)
}

/// Takes the entries out of a map whose keys are about a part of the tree.
fn take<K: Clone + Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, V>,
    is_part: impl Fn(&K) -> bool,
) -> Vec<(K, V)> {
    let keys: Vec<K> = map.keys().filter(|key| is_part(key)).cloned().collect();
    let entry = |key: K| map.remove(&key).map(|value| (key, value));
    keys.into_iter().filter_map(entry).collect()
}

impl<'p> Geometry<'p> {
    /// Says what runs for a node with a `layout`.
    pub(crate) fn arranges(&mut self, id: NodeId, code: Rc<dyn Arrange<'p> + 'p>) {
        self.layouts.insert(id, code);
    }

    /// What runs for a node with a `layout`, if that is followed.
    pub(crate) fn layout(&self, id: NodeId) -> Option<Rc<dyn Arrange<'p> + 'p>> {
        self.layouts.get(&id).cloned()
    }

    /// The children of a `layout`, if it is known which can be there.
    fn arrangeable(&self, id: NodeId) -> Option<Vec<(NodeId, Formula)>> {
        let children = self.inside(id);
        let one = |child: &Child| match child {
            Child::One(child) => Some((*child, self.node(*child).when.clone())),
            Child::Rest(_) => None,
        };
        children.iter().map(one).collect()
    }

    fn run(&mut self, id: NodeId, limits: [Term; 2], heights: bool) -> Option<Rc<Arranged>> {
        let code = self.layouts.get(&id)?.clone();
        let children = self.arrangeable(id)?;
        if self.running.contains(&id) || self.running.len() >= DEEPEST {
            return None;
        }
        self.running.push(id);
        let arranged = code.arrange(self, &children, limits, heights);
        self.running.pop();
        arranged.map(Rc::new)
    }

    /// Whether the `arrange` of a node runs now.
    pub(super) fn is_running(&self, id: NodeId) -> bool {
        self.running.contains(&id)
    }

    /// The natural width that `arrange` gives the content of a node.
    pub(super) fn arranged_width(&mut self, id: NodeId) -> Option<Term> {
        let unlimited = [UNLIMITED.into(), UNLIMITED.into()];
        let width = self.run(id, unlimited, false)?.size[0].clone();
        if !self.may_be_unlimited(&width) {
            return Some(width);
        }
        // The engine takes the widest child then.
        let children = self.inside(id);
        let most = self.most_of(&children, super::What::Natural);
        let is_limited = self.cx.lt(&width, &(UNLIMITED / 2).into());
        Some(self.cx.ite(&is_limited, width, most))
    }

    /// Whether a size can come from a limit that there isn't.
    fn may_be_unlimited(&self, size: &Term) -> bool {
        self.cx.has_constant_above(size, &Rational::from(1_000_000))
    }

    /// What `arrange` does at the width that a node has, if its height is up to it.
    fn arranged_freely(&mut self, id: NodeId) -> Option<Rc<Arranged>> {
        self.arranged_as(id, true)
    }

    /// Where the children of a `layout` are in the end. `None` if they can be anywhere.
    pub(crate) fn arranged(&mut self, id: NodeId) -> Option<Rc<Arranged>> {
        self.arranged_as(id, false)
    }

    fn arranged_as(&mut self, id: NodeId, freely: bool) -> Option<Rc<Arranged>> {
        let uses_height = self.layouts.get(&id)?.uses_height();
        let key = (id, freely || !uses_height);
        if let Some(known) = self.arranged.get(&key) {
            return known.clone();
        }
        if self.running.contains(&id) {
            return None;
        }
        let width = self.room_x(id);
        let height = if key.1 {
            UNLIMITED.into()
        } else {
            self.limit_at_rest(id)?
        };
        let arranged = self.run(id, [width, height], true);
        // Asking for its width can have brought it up already.
        let arranged = self.arranged.entry(key).or_insert(arranged).clone();
        if let (false, Some(arranged)) = (freely && uses_height, &arranged) {
            self.settle_children(arranged);
        }
        arranged
    }

    /// The limit of the height when `arrange` runs for the last time: none if the node is as high as it asked to be.
    fn limit_at_rest(&mut self, id: NodeId) -> Option<Term> {
        let first = self.arranged_freely(id)?;
        let natural = self.natural_height(id);
        let height = self.height(id);
        let room = self.room_y(Some(id));
        let is_unlimited = self.cx.le(&(UNLIMITED / 2).into(), &first.size[1]);
        let is_unlimited = if self.may_be_unlimited(&first.size[1]) {
            is_unlimited
        } else {
            Formula::FALSE
        };
        let same = if natural == height {
            Formula::TRUE
        } else {
            // The engine compares rounded sizes.
            let why = self
                .cx
                .note("whether a `layout` is as high as it asked to be");
            let same = self.cx.loose_truth(why);
            let close = tolerance();
            let near = natural.le(&height + &close) & natural.ge(&height - &close);
            self.cx.fact(same.clone().implies(near));
            same
        };
        let is_free = same & !is_unlimited;
        Some(self.cx.ite(&is_free, UNLIMITED.into(), room))
    }

    /// The height that `arrange` gives the content of a node.
    pub(super) fn arranged_height(&mut self, id: NodeId) -> Option<Term> {
        let arranged = self.arranged_freely(id)?;
        let height = arranged.size[1].clone();
        if !self.may_be_unlimited(&height) {
            return Some(height);
        }
        // The engine takes the highest child then.
        let why = self.cx.note("the height of a `layout` without a limit");
        let other = self.cx.loose_real(why, Range::from(0));
        let is_limited = self.cx.lt(&height, &(UNLIMITED / 2).into());
        Some(self.cx.ite(&is_limited, height, other))
    }

    /// Where a child of a `layout` is.
    pub(crate) fn spot(&mut self, id: NodeId, parent: NodeId) -> Option<Spot> {
        self.arranged(parent)?.spots.get(&id).cloned()
    }

    /// What was found out about a child at the width that it has in the end holds for it.
    fn settle_children(&mut self, arranged: &Arranged) {
        for measured in &arranged.measured {
            let Some(spot) = arranged.spots.get(&measured.id) else {
                continue;
            };
            if spot.width == measured.width {
                self.put_back(measured.part.clone());
            }
        }
    }

    /// The heights that `arrange` was told are those of the child at these widths.
    pub(super) fn link_heights(&mut self, id: NodeId, parent: NodeId) {
        let Some(arranged) = self.arranged(parent) else {
            return;
        };
        let Some(spot) = arranged.spots.get(&id) else {
            return;
        };
        let all = arranged.measured.iter().filter(|m| m.id == id);
        let all: Vec<_> = all.map(|m| (m.width.clone(), m.height.clone())).collect();
        if all.iter().any(|(width, _)| *width == spot.width) {
            return;
        }
        for (width, height) in all {
            let own = self.own_height(id);
            let same = self.cx.eq(&spot.width, &width);
            self.cx.fact(same.implies(own.eq(&height)));
        }
    }

    /// The height of a child if it has this width, and what follows from the width for what is inside.
    pub(crate) fn height_at(&mut self, id: NodeId, width: &Term) -> Measured {
        let mut nodes = HashSet::new();
        let mut left = vec![id];
        while let Some(id) = left.pop() {
            if nodes.insert(id) {
                for child in &self.node(id).children {
                    match child {
                        Child::One(child) => left.push(*child),
                        Child::Rest(rest) => {
                            left.extend(self.rest(*rest).like.iter().map(|(id, _)| *id));
                        }
                    }
                }
            }
        }
        let before = self.take_part(&nodes);
        // Whoever asks may be working out the same for another width.
        let open = self.open.clone();
        self.open
            .retain(|(id, metric)| !nodes.contains(id) || goes_without_width(*metric));
        self.known.insert((id, Metric::Width), width.clone());
        let height = self.own_height(id);
        let part = self.take_part(&nodes);
        self.put_back(before);
        self.open = open;
        Measured {
            id,
            width: width.clone(),
            height,
            part,
        }
    }

    /// Forgets everything about some nodes that follows from their widths, and returns it.
    fn take_part(&mut self, nodes: &HashSet<NodeId>) -> Part {
        let mut loose = Vec::new();
        for (id, known) in &mut self.loose {
            if nodes.contains(&self.rests[id.0 as usize].parent) {
                loose.push((*id, Rc::new(Rc::make_mut(known).take_part())));
            }
        }
        Part {
            known: take(&mut self.known, |(id, metric)| {
                nodes.contains(id) && !goes_without_width(*metric)
            }),
            shares: take(&mut self.shares, |(id, ..)| nodes.contains(id)),
            items: take(&mut self.items, |(id, _)| nodes.contains(id)),
            grids: take(&mut self.grids, |id| nodes.contains(id)),
            rows: take(&mut self.rows, |(id, _)| nodes.contains(id)),
            flows: take(&mut self.flows, |id| nodes.contains(id)),
            lines: take(&mut self.lines, |id| nodes.contains(id)),
            loose,
            arranged: take(&mut self.arranged, |(id, _)| nodes.contains(id)),
        }
    }

    /// The opposite. What is known already stays.
    fn put_back(&mut self, part: Part) {
        fn put<K: Eq + std::hash::Hash, V>(map: &mut HashMap<K, V>, all: Vec<(K, V)>) {
            for (key, value) in all {
                map.entry(key).or_insert(value);
            }
        }
        put(&mut self.known, part.known);
        put(&mut self.shares, part.shares);
        put(&mut self.items, part.items);
        put(&mut self.grids, part.grids);
        put(&mut self.rows, part.rows);
        put(&mut self.flows, part.flows);
        put(&mut self.lines, part.lines);
        for (id, known) in part.loose {
            // Others of its sums may be known, those that don't follow from the width.
            Rc::make_mut(self.loose.entry(id).or_default()).put_back(&known);
        }
        put(&mut self.arranged, part.arranged);
    }

    /// Whether a child of a `layout` is on the screen. `None` if that isn't known.
    pub(crate) fn is_placed(&mut self, id: NodeId, parent: NodeId) -> Option<Formula> {
        if let Some(shown) = self.shown_in_run.get(&id) {
            return Some(Formula::from(*shown));
        }
        let shown = self.spot(id, parent)?.shown;
        Some(if is_false(&shown) {
            Formula::FALSE
        } else {
            shown
        })
    }
}
