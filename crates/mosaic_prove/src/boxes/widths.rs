//! How wide content is, and how wide everything becomes.

use mosaic_abi::NodeKind;
use mosaic_solver::{Formula, Term};

use super::{
    Child, Content, Ext, Geometry, Limit, Metric, NodeId, Within,
    rest::What,
    wants::{Model, Place, Tall},
};
use crate::math::{Range, is_false};

/// Natural width of a field for text.
const FIELD_WIDTH: i64 = 160;

/// How wide and high things in space are by themselves.
pub(super) const SCENE_SIZE: (i64, i64) = (320, 240);

impl Geometry<'_> {
    /// Least width of a node whatever is inside: its border and padding, except that the padding of a scroll scrolls.
    pub(crate) fn frame_x(&self, id: NodeId) -> Term {
        let node = self.node(id);
        if node.kind == NodeKind::Scroll {
            node.style.border_x()
        } else {
            node.style.inset_x()
        }
    }

    /// Least height of a node whatever is inside.
    pub(crate) fn frame_y(&self, id: NodeId) -> Term {
        let node = self.node(id);
        if node.kind == NodeKind::Scroll {
            node.style.border_y()
        } else {
            node.style.inset_y()
        }
    }

    /// The length that a limit of the width of a node stands for.
    pub(crate) fn limit_x(&mut self, id: NodeId, limit: &Limit, within: Within<'_>) -> Limit {
        if limit.is_length() {
            return limit.clone();
        }
        let (mut set, mut value) = (limit.set.clone(), limit.value.clone());
        if !is_false(&limit.part) {
            if let Within::Space(space) = within {
                let part = self.cx.mul(&limit.value, space);
                value = self.cx.ite(&limit.part, part, value);
            } else {
                // Nothing is a part of the space where there is none yet.
                set = set & !&limit.part;
            }
        }
        if !is_false(&limit.hug) {
            let natural = self.content_width(id, true);
            let content = match within {
                Within::Unlimited => natural,
                Within::Space(_) | Within::Nothing => {
                    let mut most = self.content_width(id, false);
                    if let Within::Space(space) = within {
                        most = self.cx.max([most, space.clone()]);
                    }
                    self.cx.min([natural, most])
                }
            };
            value = self.cx.ite(&limit.hug, content, value);
        }
        Limit::length(set, value)
    }

    pub(crate) fn limit_width(&mut self, id: NodeId, width: Term, within: Within<'_>) -> Term {
        let style = self.style(id);
        let most = self.limit_x(id, &style.max_width, within);
        let width = most.at_most(&mut self.cx, width);
        let least = self.limit_x(id, &style.min_width, within);
        let width = least.at_least(&mut self.cx, width);
        let frame = self.frame_x(id);
        self.cx.max([width, frame])
    }

    pub(crate) fn limit_height(&mut self, id: NodeId, height: Term) -> Term {
        let style = self.style(id);
        let height = style.max_height.at_most(&mut self.cx, height);
        let height = style.min_height.at_least(&mut self.cx, height);
        let frame = self.frame_y(id);
        self.cx.max([height, frame])
    }

    /// Width divided by height, where the node has a ratio.
    fn ratio(&mut self, id: NodeId) -> Term {
        let style = self.style(id);
        let has_aspect = self.cx.lt(&Term::zero(), &style.aspect);
        let own = match self.node(id).content.clone() {
            Content::Image { width, height, .. } => {
                // A picture that is there isn't empty.
                self.cx.div(&width, &height)
            }
            _ => 1.into(),
        };
        self.cx.ite(&has_aspect, style.aspect.clone(), own)
    }

    /// Width that goes with a height, for a node with a ratio.
    pub(crate) fn width_for(&mut self, id: NodeId, height: Term) -> Term {
        let style = self.style(id);
        let ratio = self.ratio(id);
        let picture = self.has_picture_ratio(id);
        let whole = self.cx.mul(&height, &ratio);
        let inner = self.cx.positive(height - style.inset_y());
        let inner = self.cx.mul(&inner, &ratio) + style.inset_x();
        self.cx.ite(&picture, inner, whole)
    }

    /// Height that goes with a width, for a node with a ratio.
    pub(crate) fn height_for(&mut self, id: NodeId, width: Term) -> Term {
        let style = self.style(id);
        let ratio = self.ratio(id);
        let picture = self.has_picture_ratio(id);
        let whole = self.cx.div(&width, &ratio);
        let inner = self.cx.positive(width - style.inset_x());
        let inner = self.cx.div(&inner, &ratio) + style.inset_y();
        self.cx.ite(&picture, inner, whole)
    }

    pub(crate) fn find_content_width(&mut self, id: NodeId, natural: bool) -> Term {
        let node = self.node(id);
        let (content, style) = (node.content.clone(), node.style.clone());
        let uses_width = node.uses_width;
        if self.is_unknown(id) {
            let why = self.cx.note("the width of something unknown");
            if natural {
                return self.cx.loose_real(why, Range::from(0));
            }
            let natural = self.natural_width(id);
            let least = self.cx.loose_real(why, Range::from(0));
            self.cx.fact(least.le(&natural));
            return least;
        }
        let model = self.model(id);
        let inside = match &content {
            _ if model.hides_x() && !natural => return style.border_x(),
            _ if uses_width => return self.frame_x(id),
            Content::Text(text) if natural => text.natural.clone(),
            Content::Text(text) => text.least.clone(),
            Content::Field(..) if natural => FIELD_WIDTH.into(),
            Content::Image { loaded, width, .. } if natural => {
                self.cx.only_if(loaded, width.clone())
            }
            Content::Icon(size) if natural => size.clone(),
            Content::Scene if natural => SCENE_SIZE.0.into(),
            Content::Field(..) | Content::Image { .. } | Content::Icon(_) | Content::Scene => {
                Term::zero()
            }
            Content::Nothing | Content::Unknown => match model {
                Model::Leaf => Term::zero(),
                Model::Free => self.free_content_width(id, natural),
                Model::Grid => self.grid_content_width(id, natural),
                _ => self.line_content_width(id, model, natural),
            },
        };
        let whole = inside + style.inset_x();
        if natural || self.is_image(id) || self.is_icon(id) {
            return whole;
        }
        let cut = self.frame_x(id);
        self.cx.ite(&style.clip, cut, whole)
    }

    /// Content width of a container whose children lie on a line or in one place.
    fn line_content_width(&mut self, id: NodeId, model: Model, natural: bool) -> Term {
        let what = if natural { What::Natural } else { What::Least };
        let children = self.inside(id);
        let adds =
            matches!(model, Model::Row | Model::ScrollX) || (model == Model::Flow && natural);
        if adds {
            let sum = self.sum_of(&children, what);
            let gap = self.style(id).gap.clone();
            sum + self.gaps(&children, &gap)
        } else {
            self.most_of(&children, what)
        }
    }

    /// The gaps between children: one less than there are children.
    pub(crate) fn gaps(&mut self, children: &[Child], gap: &Term) -> Term {
        if gap.as_constant().is_some_and(|g| g.is_zero()) {
            return Term::zero();
        }
        let count = self.count_of(children);
        let between = self.cx.positive(count - 1);
        self.cx.mul(&between, gap)
    }

    /// What a program's own layout says about its width. Only limits are known if it isn't followed.
    fn free_content_width(&mut self, id: NodeId, natural: bool) -> Term {
        let children = self.inside(id);
        let least = self.most_of(&children, What::Least);
        if !natural {
            return least;
        }
        if let Some(width) = self.arranged_width(id) {
            return self.cx.max([width, least]);
        }
        let why = self.cx.note("how a `layout` places its children");
        let width = self.cx.loose_real(why, Range::from(0));
        self.cx.fact(width.ge(&least));
        width
    }

    /// What a child adds to the natural or least width of its parent.
    pub(crate) fn contribution(&mut self, id: NodeId, natural: bool) -> Term {
        let around = self.node(id).parent.map(|parent| self.model(parent));
        if self.is_unknown(id) {
            let adds = if natural {
                self.natural_width(id)
            } else {
                self.least_width(id)
            };
            return if around == Some(Model::Box) {
                self.beside_others(id, adds, natural)
            } else {
                adds
            };
        }
        let wants = self.wants(id);
        let limited = self.pick(&wants.x, |g, x| {
            let width = match x {
                Ext::Px(v) => v.clone(),
                _ => g.content_width(id, natural),
            };
            g.limit_width(id, width, Within::asked(natural))
        });
        // In unlimited space nothing is narrower than its content, whatever its limit is.
        let whole = match around {
            Some(Model::ScrollX) if natural => wants.fills_x(),
            Some(Model::ScrollBoth) if natural => {
                wants.x.is(|x| !matches!(x, Ext::Px(_) | Ext::Part(_)))
            }
            Some(Model::Box) => {
                let adds = if natural {
                    limited
                } else {
                    self.least_in_cell(id, limited)
                };
                return self.beside_others(id, adds, natural);
            }
            _ => return limited,
        };
        let whole = whole & !&self.style(id).min_width.set;
        if is_false(&whole) {
            return limited;
        }
        let content = self.content_width(id, true);
        self.cx.ite(&whole, content, limited)
    }

    /// What a child adds to the width of its `Box`, if it adds this much where it doesn't fill the box or nothing else is in it.
    fn beside_others(&mut self, id: NodeId, adds: Term, natural: bool) -> Term {
        let fills = self.fills_beside_others(id, true);
        if is_false(&fills) {
            return adds;
        }
        let least = self.limit_width(id, Term::zero(), Within::asked(natural));
        self.cx.ite(&fills, least, adds)
    }

    /// What a child adds to the least width of a cell.
    pub(crate) fn least_in_cell(&mut self, id: NodeId, adds: Term) -> Term {
        let style = self.style(id);
        let gives_way = if self.is_image(id) || self.is_icon(id) {
            Formula::TRUE
        } else {
            style.min_width.set.clone()
        };
        if is_false(&gives_way) {
            return adds;
        }
        let wants = self.wants(id);
        let gives_way = gives_way & !wants.x.is(|x| matches!(x, Ext::Px(_)));
        let frame = self.frame_x(id);
        let least = self.limit_x(id, &style.min_width, Within::Nothing);
        let least = least.at_least(&mut self.cx, frame);
        self.cx.ite(&gives_way, least, adds)
    }

    /// Natural or least width of the content of a node, before its limits, but with those that a ratio makes of limits of the height.
    pub(crate) fn content_width(&mut self, id: NodeId, natural: bool) -> Term {
        let ratio = self.has_ratio(id);
        let (image, icon) = (self.is_image(id), self.is_icon(id));
        if is_false(&ratio) && !image && !icon || self.node(id).uses_width {
            return if natural {
                self.natural_width(id)
            } else {
                self.least_width(id)
            };
        }
        let wants = self.wants(id);
        let style = self.style(id);
        let mut width = if natural {
            self.natural_width(id)
        } else {
            self.least_width(id)
        };
        if image || icon {
            let whole = {
                let mut whole = self.natural_width(id);
                let by_height =
                    ratio.clone() & wants.y.is(|y| matches!(y, Tall::Px(_))) & Formula::from(image);
                if !is_false(&by_height) {
                    let height = self.own_height(id);
                    let other = self.width_for(id, height);
                    whole = self.cx.ite(&by_height, other, whole);
                }
                whole
            };
            width = if natural {
                whole
            } else {
                self.cx.ite(&wants.yields, width, whole)
            };
        }
        let mut limits = wants.by_width();
        if !natural {
            limits = limits & !&wants.yields;
        }
        if !is_false(&limits) {
            let mut limited = width.clone();
            if !is_false(&style.max_height.set) {
                let most = self.width_for(id, style.max_height.value.clone());
                let less = self.cx.min([limited.clone(), most]);
                limited = self.cx.ite(&style.max_height.set, less, limited);
            }
            let frame = self.frame_y(id);
            let least = style.min_height.at_least(&mut self.cx, frame);
            let floor = self.width_for(id, least);
            let limited = self.cx.max([limited, floor]);
            width = self.cx.ite(&limits, limited, width);
        }
        self.cx.ite(&wants.covers, style.inset_x(), width)
    }

    /// Width of a node that doesn't share its line: in a column or in a cell.
    pub(crate) fn cross_width(&mut self, id: NodeId, space: &Term) -> Term {
        let places = self.place_x(id);
        let stretch = places.is(|p| *p == Place::Stretch);
        self.cross_width_with(id, space, &stretch)
    }

    fn cross_width_with(&mut self, id: NodeId, space: &Term, stretch: &Formula) -> Term {
        let wants = self.wants(id);
        let width = self.pick(&wants.x, |g, x| match x {
            Ext::Px(v) => v.clone(),
            Ext::Part(p) => g.cx.mul(p, space),
            Ext::Fill(_) => space.clone(),
            Ext::Auto => {
                if crate::math::is_true(stretch) {
                    return space.clone();
                }
                let hugs = g.hugging_width(id, space);
                g.cx.ite(stretch, space.clone(), hugs)
            }
            Ext::Hug => g.hugging_width(id, space),
        });
        self.limit_width(id, width, Within::Space(space))
    }

    fn hugging_width(&mut self, id: NodeId, space: &Term) -> Term {
        let natural = self.content_width(id, true);
        if self.node(id).kind == NodeKind::Text {
            // A word that is longer than its place breaks.
            return self.cx.min([natural, space.clone()]);
        }
        let least = self.content_width(id, false);
        let most = self.cx.max([space.clone(), least]);
        self.cx.min([natural, most])
    }

    /// The width that a node has for its children.
    pub(crate) fn room_x(&mut self, id: NodeId) -> Term {
        let inset = self.style(id).inset_x();
        let width = self.width(id);
        self.cx.positive(width - inset)
    }

    /// The width of a node.
    pub(crate) fn find_width(&mut self, id: NodeId) -> Term {
        let kind = self.node(id).kind;
        if self.is_unknown(id) {
            let parent = self.node(id).parent;
            if kind != NodeKind::Layer
                && let Some(parent) = parent
                && self.model(parent) == Model::Row
            {
                return self.share(id, true);
            }
            let why = self.cx.note("the width of something unknown");
            return self.cx.loose_real(why, Range::from(0));
        }
        if kind == NodeKind::Layer {
            return self.layer_width(id);
        }
        let Some(parent) = self.node(id).parent else {
            let space = self.given_width.clone();
            return self.cross_width(id, &space);
        };
        if self.is_unknown(parent) {
            return self.any_width(id);
        }
        let model = self.model(parent);
        match model {
            Model::Row | Model::ScrollX => self.share(id, true),
            Model::Flow => self.flow_width(id),
            Model::Grid => self.grid_width(id),
            Model::Free | Model::Leaf => match self.spot(id, parent) {
                Some(spot) => spot.width,
                None => self.any_width(id),
            },
            Model::Column | Model::Box | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                let space = self.room_x(parent);
                let width = self.cross_width(id, &space);
                if model != Model::ScrollBoth {
                    return width;
                }
                let wants = self.wants(id);
                let own = wants.x.is(|x| matches!(x, Ext::Px(_) | Ext::Part(_)));
                let natural = self.content_width(id, true);
                let whole = self.cx.max([width.clone(), natural.clone()]);
                let least_set = self.style(id).min_width.set.clone();
                let mut limited = width.clone();
                if self.is_image(id) || self.is_icon(id) {
                    let stretch = self.place_x(id).is(|p| *p == Place::Stretch);
                    let hugs = wants.x.is(|x| *x == Ext::Hug)
                        | (wants.x.is(|x| *x == Ext::Auto) & !stretch);
                    let other = self.limit_width(id, natural, Within::Space(&space));
                    limited = self.cx.ite(&hugs, other, width.clone());
                }
                let inside = self.cx.ite(&least_set, limited, whole);
                self.cx.ite(&own, width, inside)
            }
        }
    }

    /// A width of which nothing is known but the limits of the node itself.
    fn any_width(&mut self, id: NodeId) -> Term {
        let why = self.cx.note("how a `layout` places its children");
        let width = self.cx.loose_real(why, Range::from(0));
        self.limit_width(id, width, Within::Unlimited)
    }

    fn layer_width(&mut self, id: NodeId) -> Term {
        let space = self.window.0.clone();
        let mut width = self.cross_width_with(id, &space, &Formula::FALSE);
        let wants = self.wants(id);
        let style = self.style(id);
        let by_height = wants.by_width() & wants.x.is(|x| matches!(x, Ext::Auto | Ext::Hug));
        if !is_false(&by_height) {
            let window = self.window.1.clone();
            let most = style.min_height.at_least(&mut self.cx, window);
            let most = self.width_for(id, most);
            let limited = self.cx.min([width.clone(), most]);
            width = self.cx.ite(&by_height, limited, width);
        }
        let least = self.limit_x(id, &style.min_width, Within::Space(&space));
        let width = self.cx.min([width, space]);
        let width = least.at_least(&mut self.cx, width);
        let frame = self.frame_x(id);
        self.cx.max([width, frame])
    }

    /// How far the content of a scroll has moved.
    pub(crate) fn scrolled(&mut self, id: NodeId, sideways: bool) -> Term {
        let scrolls = match self.model(id) {
            Model::ScrollBoth => true,
            Model::ScrollX => sideways,
            Model::ScrollY => !sideways,
            _ => false,
        };
        if !scrolls {
            return Term::zero();
        }
        let metric = if sideways {
            Metric::ScrolledX
        } else {
            Metric::ScrolledY
        };
        self.remember(id, metric, |g| {
            let why = g.cx.note("how far a scroll was moved");
            let moved = g.cx.loose_real(why, Range::from(0));
            let (content, size) = if sideways {
                (g.content_end_x(id), g.width(id))
            } else {
                (g.natural_height(id), g.height(id))
            };
            // Never further than to the end of the content.
            let most = g.cx.positive(content - size);
            g.cx.fact(moved.le(most));
            g.scrolls.push(moved.clone());
            moved
        })
    }

    /// Width of the content of a scroll as it was laid out, with its padding and border.
    fn content_end_x(&mut self, id: NodeId) -> Term {
        let children = self.inside(id);
        let style = self.style(id);
        let width = if self.model(id) == Model::ScrollX {
            self.sum_of(&children, What::Width) + self.gaps(&children, &style.gap)
        } else {
            self.most_of(&children, What::Width)
        };
        width + style.inset_x()
    }
}
