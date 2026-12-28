//! Where things are in their parents.

use mosaic_abi::{Align, Justify};
use mosaic_solver::{Formula, Rational, Term};

use super::{
    Cases, Child, Content, Geometry, Metric, NodeId, RestId,
    wants::{Model, Place, up_and_down, up_and_down_in_box},
};
use crate::math::{Range, is_false, is_true};

impl Geometry<'_> {
    /// Distance from the start of the parent's box.
    pub(crate) fn x(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::X, |g| {
            let Some(parent) = g.node(id).parent else {
                return Term::zero();
            };
            let lead = g.style(parent).lead_x();
            let model = g.model(parent);
            match model {
                _ if g.is_unknown(parent) => g.anywhere(),
                Model::Row | Model::ScrollX => lead + g.along(id, parent, true),
                Model::Flow => lead + g.flow_x(id, parent),
                Model::Free | Model::Leaf => match g.spot(id, parent) {
                    Some(spot) => lead + spot.x,
                    None => lead + g.anywhere(),
                },
                Model::Grid => {
                    let cell = g.grid_cell(id, parent);
                    let width = g.width(id);
                    lead + cell.x + g.offset_x(id, cell.width - width)
                }
                _ => {
                    let free = g.room_x(parent) - g.width(id);
                    let free = g.free_in(model, free);
                    lead + g.offset_x(id, free)
                }
            }
        })
    }

    /// Distance from the top of the parent's box.
    pub(crate) fn y(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Y, |g| {
            let Some(parent) = g.node(id).parent else {
                return Term::zero();
            };
            let lead = g.style(parent).lead_y();
            let model = g.model(parent);
            match model {
                _ if g.is_unknown(parent) => g.anywhere(),
                Model::Free | Model::Leaf => match g.spot(id, parent) {
                    Some(spot) => lead + spot.y,
                    None => lead + g.anywhere(),
                },
                Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                    lead + g.along(id, parent, false)
                }
                Model::Row | Model::ScrollX => {
                    let places = g.place_y(id);
                    let at = g.pick(&places, |g, place| match place {
                        Place::Baseline => g.line(parent).ascent.clone() - g.baseline(id),
                        Place::Stretch | Place::Start => Term::zero(),
                        place => {
                            let free = g.room_y(Some(parent)) - g.height(id);
                            place.offset(g.free_in(model, free))
                        }
                    });
                    lead + at
                }
                Model::Flow => lead + g.flow_y(id, parent),
                Model::Box => {
                    let room = g.room_y(Some(parent));
                    lead + g.y_in_cell(id, &room, up_and_down_in_box)
                }
                Model::Grid => {
                    let cell = g.grid_cell(id, parent);
                    lead + cell.y + g.y_in_cell(id, &cell.height, up_and_down)
                }
            }
        })
    }

    fn anywhere(&mut self) -> Term {
        let why = self.cx.note("how a `layout` places its children");
        self.cx.loose_real(why, Range::ANY)
    }

    /// What is left over across the axis of a node. Everything in a scroll begins at its start at the earliest, because nobody can scroll to what
    /// is before that.
    fn free_in(&mut self, model: Model, free: Term) -> Term {
        if model.scrolls() {
            self.cx.positive(free)
        } else {
            free
        }
    }

    /// Distance from the start of a column or cell that leaves `free` beside the node.
    fn offset_x(&mut self, id: NodeId, free: Term) -> Term {
        let places = self.place_x(id);
        self.pick(&places, |_, place| place.offset(free.clone()))
    }

    /// Distance from the top of a cell. `place` is what an alignment means there.
    fn y_in_cell(&mut self, id: NodeId, cell: &Term, place: fn(Align) -> Place) -> Term {
        let stretches = self.place_y(id).is(|p| *p == Place::Stretch);
        let auto = self
            .wants(id)
            .y
            .is(|y| matches!(y, super::wants::Tall::Auto));
        let places = self.align_in(id).map(|a| place(*a)).merged();
        let at = self.pick(&places, |g, place| match place {
            Place::Start | Place::Stretch | Place::Baseline => Term::zero(),
            place => {
                let free = cell - g.height(id);
                place.offset(free)
            }
        });
        self.cx.ite(&(auto & stretches), Term::zero(), at)
    }

    /// Where the views on a line start, and what is added to each gap.
    fn spread(&mut self, parent: NodeId, free: &Term) -> (Term, Term) {
        let model = self.model(parent);
        let justify = if model == Model::Layer || model.scrolls() {
            Cases::one(Justify::Start)
        } else {
            self.style(parent).justify.clone()
        };
        if justify.only() == Some(&Justify::Start) {
            return (Term::zero(), Term::zero());
        }
        let free = self.cx.positive(free.clone());
        let children = self.inside(parent);
        let count = if justify
            .iter()
            .all(|(_, j)| matches!(j, Justify::Start | Justify::Center | Justify::End))
        {
            1.into()
        } else {
            let sum = self.count_of(&children);
            self.few(sum)
        };
        let part = |g: &mut Self, more: i64, factor: Rational| {
            // Without children there is nothing to place.
            let divisor = g.cx.max([&count + more, 1.into()]);
            g.cx.div(&(&free * factor), &divisor)
        };
        let start = self.pick(&justify, |g, justify| match justify {
            Justify::Start | Justify::Between => Term::zero(),
            Justify::Center => &free / 2,
            Justify::End => free.clone(),
            Justify::Around => part(g, 0, Rational::new(1, 2)),
            Justify::Evenly => part(g, 1, Rational::ONE),
        });
        let extra = self.pick(&justify, |g, justify| match justify {
            Justify::Start | Justify::Center | Justify::End => Term::zero(),
            Justify::Between => {
                let several = g.cx.lt(&1.into(), &count);
                let extra = part(g, -1, Rational::ONE);
                g.cx.only_if(&several, extra)
            }
            Justify::Around => part(g, 0, Rational::ONE),
            Justify::Evenly => part(g, 1, Rational::ONE),
        });
        (start, extra)
    }

    /// A count as one variable, so that things can depend on each value it can have.
    fn few(&mut self, count: Term) -> Term {
        if count.as_constant().is_some() || self.cx.choices(&count).is_some() {
            return count;
        }
        let range = self.cx.range(&count);
        let var = self.cx.int("", range);
        self.cx.fact(var.eq(&count));
        var
    }

    /// Distance of a child from the start of the content box of a row or column.
    fn along(&mut self, id: NodeId, parent: NodeId, sideways: bool) -> Term {
        let children = self.inside(parent);
        let model = self.model(parent);
        let gap = if model == Model::Layer {
            Term::zero()
        } else {
            self.style(parent).gap.clone()
        };
        let simple = model.scrolls()
            || model == Model::Layer
            || self.style(parent).justify.only() == Some(&Justify::Start);
        // Where a line starts doesn't depend on what comes after this child, so that isn't looked at.
        let (start, extra) = if simple {
            (Term::zero(), Term::zero())
        } else {
            let free = self.shares(Some(parent), sideways, parent).free.clone();
            self.spread(parent, &free)
        };
        let mut at = start;
        for child in &children {
            match *child {
                Child::One(one) => {
                    if one == id {
                        return at;
                    }
                    let when = self.node(one).when.clone();
                    let size = if sideways {
                        self.width(one)
                    } else {
                        self.height(one)
                    };
                    at += self.cx.only_if(&when, size + &gap + &extra);
                }
                Child::Rest(rest) => {
                    let what = self.shares(Some(parent), sideways, parent);
                    let index = children.iter().position(|c| c == child).unwrap_or(0);
                    let sizes = what.sizes[index].clone();
                    let like = self.like(rest);
                    let step = &gap + &extra;
                    if let Some(own) = like.iter().position(|(n, _)| *n == id) {
                        return self.inside_group(rest, own, at, (&sizes, &step), sideways);
                    }
                    let count = self.count_of(&[Child::Rest(rest)]);
                    at += sizes + self.cx.mul(&count, &step);
                }
            }
        }
        at
    }

    /// Where a node is that stands for any item of a group that starts at `start`.
    fn inside_group(
        &mut self,
        rest: RestId,
        own: usize,
        start: Term,
        (sizes, step): (&Term, &Term),
        sideways: bool,
    ) -> Term {
        let like = self.like(rest);
        // From the start of the item to this node, and from there to the end of the item.
        let mut before = Term::zero();
        let mut after = Term::zero();
        for (i, (other, when)) in like.iter().enumerate() {
            let size = if sideways {
                self.width(*other)
            } else {
                self.height(*other)
            };
            if i == own {
                after += size;
            } else {
                let with = self.cx.only_if(when, size + step);
                if i < own {
                    before += with;
                } else {
                    after += with;
                }
            }
        }
        let why = self.cx.note("where an item of a list is");
        let place = self.cx.loose_real(why, Range::from(0));
        let count = self.rest(rest).count.clone();
        let nodes = self.count_of(&[Child::Rest(rest)]);
        let any = self.cx.le(&1.into(), &count);
        let gaps = self.cx.mul(&(&nodes - 1), step);
        self.cx.fact(
            any.clone()
                .implies((&place + &before + after).le(sizes + gaps)),
        );
        self.cx.fact((count.eq(1) & any).implies(place.eq(0)));
        start + place + before
    }

    /// Distance from the top of a view to its first baseline, or to its bottom edge if it has no text.
    pub(crate) fn baseline(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Baseline, |g| g.find_baseline(id))
    }

    /// Distance from the top of a view that scrolls to its bottom edge inside.
    fn bottom_of_scroll(&mut self, id: NodeId) -> Term {
        let style = self.style(id);
        let height = self.height(id) - style.border_y();
        let pad = &style.pad.top + &style.pad.bottom;
        &style.border.top + self.cx.max([height, pad])
    }

    fn find_baseline(&mut self, id: NodeId) -> Term {
        let style = self.style(id);
        if self.is_unknown(id) {
            return self.anywhere();
        }
        let content = self.node(id).content.clone();
        if let Content::Text(text) | Content::Field(text, _) = &content {
            let own = text.ascent.clone() + style.lead_y();
            let Content::Field(_, multiline) = &content else {
                return own;
            };
            // One with several lines scrolls them.
            let bottom = self.bottom_of_scroll(id);
            let lower = self.cx.min([own.clone(), bottom]);
            // Otherwise the line stays in the middle.
            let above = self.height(id) - (text.line.clone() + style.inset_y());
            let middle = own + above * Rational::new(1, 2);
            return self.cx.ite(multiline, lower, middle);
        }
        let model = self.model(id);
        let children = self.inside(id);
        let bottom = if model.scrolls() {
            self.bottom_of_scroll(id)
        } else {
            self.height(id)
        };
        if matches!(model, Model::Leaf | Model::Free) || children.is_empty() {
            return bottom;
        }
        let lines_up = matches!(model, Model::Row | Model::Flow | Model::Grid);
        let mut candidates: Vec<(NodeId, Formula, Formula)> = Vec::new();
        for child in &children {
            let Child::One(child) = *child else {
                // Which one of the group is first isn't modelled.
                return self.anywhere();
            };
            let when = self.node(child).when.clone();
            let baseline = if lines_up {
                self.place_y(child).is(|p| *p == Place::Baseline)
            } else {
                Formula::FALSE
            };
            if !is_false(&baseline) && !is_true(&baseline)
                || (!is_false(&baseline) && model != Model::Row && children.len() > 1)
            {
                // Which line it is on matters too.
                return self.anywhere();
            }
            candidates.push((child, when, baseline));
        }
        // The first one that lines up its baseline, or else the first one.
        let mut result = bottom.clone();
        let ordered = candidates
            .iter()
            .filter(|(.., b)| is_true(b))
            .chain(candidates.iter().filter(|(.., b)| !is_true(b)));
        for (child, when, _) in ordered.collect::<Vec<_>>().into_iter().rev() {
            let mut at = self.y(*child) + self.baseline(*child);
            if model.scrolls() {
                at = self.cx.min([at, bottom.clone()]);
                at = self.cx.max([at, style.border.top.clone()]);
            }
            result = self.cx.ite(when, at, result);
        }
        result
    }
}
