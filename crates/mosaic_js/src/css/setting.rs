//! What views depend on besides their own state: the others around and in them, and what the whole program uses.

use std::collections::{BTreeSet, HashMap, HashSet};

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::Idx;
use mosaic_ir::style::StyleValue;
use mosaic_ir::{CompId, Expr, ExprKind};

use super::Css;
use super::form::Form;
use super::layout::frame;
use super::look::{self, Setting, moved, would_move};
use super::motion::{Normal, Opacity, Transition};
use super::state::{Hole, State, Val};
use super::theme::named_token;
use super::value::{bare, float, ligatures, parts, tabular, tracking};
use super::view::{Block, ViewId};
use super::web::{Count, Web};
use super::when::{Fact, What};

/// The motion of the theme for `enter` or `exit`. If themes have different ones, it is that of the first.
pub(super) fn usual_motion<'c>(css: &'c Css<'_>, name: &str) -> Option<&'c Expr> {
    let token = named_token(css.program, name)?;
    css.read.themes.value(css.read.themes.modes.first()?, token)
}

/// The components whose width the browser can be asked for, with the padding and border of their roots.
pub(super) fn queries(css: &Css<'_>, web: &Web<'_, '_>) -> HashMap<CompId, f32> {
    let mut asking: BTreeSet<CompId> = BTreeSet::new();
    let mut not: BTreeSet<CompId> = BTreeSet::new();
    for (id, view) in css.views.iter_enumerated() {
        let asks = |block: &Block| {
            block
                .when()
                .facts()
                .any(|fact| matches!(fact, Fact::Switch(s) if matches!(s.what, What::SelfWidth(_))))
        };
        let Some(comp) = view
            .own
            .comp
            .filter(|_| web.blocks[id.index()].iter().any(asks))
        else {
            continue;
        };
        asking.insert(comp);
        // An element can't be asked for its own width.
        if css
            .roots
            .iter()
            .any(|(c, root)| *c == comp && web.node(*root) == view.node)
        {
            not.insert(comp);
        }
    }
    let frame_of = |view: ViewId| {
        let kind = web.kind(view);
        let of = |state: &State<'_, '_>| frame(kind, state)[0].known();
        let blocks = web.blocks_of(view);
        let usual = of(&web.state(view, blocks.iter().filter(|block| block.is_always())))?;
        let props = [
            PropId::PadStart,
            PropId::PadEnd,
            PropId::BorderStart,
            PropId::BorderEnd,
        ];
        (!web.can(view, &props, &|state| of(state) != Some(usual))).then_some(usual as f32)
    };
    let mut out = HashMap::new();
    for comp in asking.difference(&not) {
        let roots = || {
            css.roots
                .iter()
                .filter(|(c, _)| c == comp)
                .flat_map(|(_, root)| web.group[&web.node(*root)].iter().copied())
        };
        let is_container = |view: ViewId| {
            matches!(
                web.kind(view),
                NodeKind::Row
                    | NodeKind::Column
                    | NodeKind::Box
                    | NodeKind::Grid
                    | NodeKind::Flow
                    | NodeKind::Scroll
            )
        };
        let mut frames = roots().map(frame_of);
        let Some(Some(first)) = frames.next() else {
            continue;
        };
        let is_same = frames.all(|frame| frame == Some(first));
        if is_same && roots().all(|root| is_container(root) && web.has_given_width(root)) {
            out.insert(*comp, first);
        }
    }
    out
}

/// What the views of one element look like in every state, as far as `enter` and `exit` add to it.
fn normal(web: &Web<'_, '_>, group: &[ViewId]) -> Normal {
    let always = |prop: PropId, usual: f64| {
        let mut own = None;
        for block in group.iter().flat_map(|view| &web.blocks[view.index()]) {
            for (_, value) in block.values.iter().filter(|(p, _)| *p == prop) {
                let Some(Val::Const(constant)) = value else {
                    return None;
                };
                let value = float(constant.expr());
                let is_first = own.is_none() && block.is_always();
                if !value.is_finite() || !is_first && own != Some(value) {
                    return None;
                }
                own = Some(value);
            }
        }
        Some(own.unwrap_or(usual))
    };
    let opacity = always(PropId::Opacity, 1.0).map(|v| v.clamp(0.0, 1.0));
    Normal {
        opacity: opacity.map_or(Opacity::Varies, Opacity::Always),
        scale: always(PropId::Scale, 1.0).unwrap_or(1.0),
        rotate: always(PropId::Rotate, 0.0).unwrap_or(0.0),
    }
}

/// Whether `enter` or `exit` of these views need the opacity that they have by themselves as a custom property.
fn asks_opacity(css: &Css<'_>, group: &[ViewId], own: Opacity) -> bool {
    let entries = group.iter().flat_map(|view| {
        let style = &css.views[*view].own.style;
        style
            .rules
            .iter()
            .flat_map(|rule| &rule.values)
            .chain(&style.base)
    });
    let mut played = entries.filter(|(prop, _)| matches!(prop, PropId::Enter | PropId::Exit));
    played.any(|(_, value)| {
        let constant = match value {
            // The runtime makes the look for this one.
            StyleValue::Slot(_) => return true,
            StyleValue::Const(constant) => Some(constant.clone()),
            StyleValue::Token(id) => css.read.themes.constant(*id),
        };
        let transition = constant.and_then(|constant| Transition::new(constant.expr(), None));
        own == Opacity::Varies && transition.is_some_and(|transition| transition.asks_opacity())
    })
}

/// Views in a `Box` that come after one which CSS paints late: an element with a position, an opacity or a transform is in front of all others
/// without one, also of those after it. With a position of their own, they are painted in order again.
fn covering(css: &Css<'_>, web: &Web<'_, '_>) -> HashSet<ViewId> {
    const LATE: [PropId; 14] = [
        PropId::Z,
        PropId::Opacity,
        PropId::Blend,
        PropId::Blur,
        PropId::BackdropBlur,
        PropId::Scale,
        PropId::Rotate,
        PropId::OffsetX,
        PropId::OffsetY,
        PropId::Sticky,
        PropId::Shared,
        PropId::Animate,
        PropId::Enter,
        PropId::Exit,
    ];
    let is_late = |view: ViewId| {
        let blocks = web.chain(view).into_iter();
        let mut values = blocks.flat_map(|view| web.blocks[view.index()].iter().map(|b| &b.values));
        match web.kind(view) {
            // It is in front of everything.
            NodeKind::Layer => return false,
            NodeKind::Custom | NodeKind::Platform => true,
            // The one with the picture is placed in the other.
            _ if web.form(view) == Form::Over => true,
            _ => {
                css.views[view].meaning.has_leaving
                    || web.has_helper(web.node(view))
                    || values.any(|values| {
                        let mut late = values.iter().filter(|(prop, _)| LATE.contains(prop));
                        late.any(|(_, value)| value.is_some())
                    })
            }
        }
    };
    let mut out = HashSet::new();
    for &node in web.group.keys() {
        if web.kind(node) != NodeKind::Box {
            continue;
        }
        let children = web.children_of(node);
        let first = children
            .iter()
            .position(|c| is_late(c.view) || web.has_inside(web.node(c.view), &is_late));
        if let Some(first) = first {
            // One of a `for` comes after itself.
            let next = first + usize::from(children[first].count != Count::Many);
            out.extend(children[next..].iter().map(|child| web.node(child.view)));
        }
    }
    out
}

/// What views look like because of others, or of the whole program.
pub(super) fn settings(
    css: &Css<'_>,
    web: &Web<'_, '_>,
    queries: &HashMap<CompId, f32>,
) -> HashMap<ViewId, Setting> {
    let fonts = fonts(css);
    let has_tracking = fonts
        .iter()
        .any(|font| font.as_ref().is_none_or(|e| tracking(e) != "0"));
    let has_figures = fonts.iter().any(|font| font.as_ref().is_none_or(tabular));
    let has_ligatures = |font: &Option<Expr>| font.as_ref().is_some_and(ligatures);
    let has_apart = !fonts.iter().all(has_ligatures);
    let covering = covering(css, web);
    let mut out = HashMap::new();
    for (&node, group) in &web.group {
        let has = |view: ViewId, prop: PropId| {
            let blocks = &web.blocks[view.index()];
            blocks
                .iter()
                .any(|b| b.values.iter().any(|(p, val)| *p == prop && val.is_some()))
        };
        let isolates = web.children_of(node).iter().any(|child| {
            web.chain(child.view)
                .into_iter()
                .any(|view| has(view, PropId::Z))
        });
        let has_helper = web.has_helper(node);
        let names = css.roots.iter().filter(|(_, root)| web.node(*root) == node);
        let mut names: Vec<CompId> = names
            .map(|(c, _)| *c)
            .filter(|c| queries.contains_key(c))
            .collect();
        names.sort_unstable();
        names.dedup();
        let container = (!names.is_empty()).then(|| {
            if queries.len() == 1 {
                return String::new();
            }
            let names = names
                .iter()
                .map(|comp| css.read.mark(Hole::Container(comp.0)));
            names.collect::<Vec<_>>().join(" ")
        });
        let normal = normal(web, group);
        let says_opacity = asks_opacity(css, group, normal.opacity);
        let is_left = group
            .iter()
            .any(|view| css.views[*view].meaning.has_leaving);
        let setting = Setting {
            can_mirror: css.options.can_mirror,
            has_tracking,
            has_figures,
            has_apart,
            has_helper,
            has_edges: has_helper
                && look::EDGES
                    .iter()
                    .any(|edge| group.iter().any(|view| has(*view, *edge))),
            isolates,
            container,
            moves: moves(css, web, node),
            is_pressed: group.iter().any(|view| css.views[*view].meaning.is_pressed),
            is_left,
            covers: covering.contains(&node),
            normal,
            says_opacity,
        };
        out.insert(node, setting);
    }
    // These are inherited, so all have to say them or none.
    if out.values().any(|setting| setting.has_edges) {
        out.values_mut()
            .for_each(|setting| setting.has_edges = setting.has_helper);
    }
    out
}

/// All fonts of the program. `None` is one that it computes.
fn fonts(css: &Css<'_>) -> Vec<Option<Expr>> {
    let mut out = Vec::new();
    let mut token = |id| out.extend(css.read.themes.values(id).into_iter().map(Some));
    named_token(css.program, "font.body")
        .into_iter()
        .for_each(&mut token);
    for view in &css.views {
        let style = &view.own.style;
        let values = style
            .rules
            .iter()
            .flat_map(|rule| &rule.values)
            .chain(&style.base);
        for (_, value) in values.filter(|(prop, _)| *prop == PropId::Font) {
            match value {
                StyleValue::Const(font) => out.push(Some(font.expr().clone())),
                StyleValue::Token(id) => {
                    out.extend(css.read.themes.values(*id).into_iter().map(Some))
                }
                StyleValue::Slot(slot) => {
                    for leaf in view.own.leaves.get(slot).into_iter().flatten() {
                        match leaf {
                            Some(e) => match bare(e).kind {
                                ExprKind::Token(id) => {
                                    out.extend(css.read.themes.values(id).into_iter().map(Some));
                                }
                                ExprKind::None => {}
                                _ => out.push(Some(e.clone())),
                            },
                            None => out.push(None),
                        }
                    }
                }
            }
        }
    }
    out.retain(|font| font.as_ref().is_none_or(|e| !parts(e).is_empty()));
    out
}

/// The properties that `animate` moves, if a browser would also move others that change.
fn moves(css: &Css<'_>, web: &Web<'_, '_>, node: ViewId) -> Option<Vec<&'static str>> {
    let group = &web.group[&node];
    let blocks = || group.iter().flat_map(|view| &web.blocks[view.index()]);
    let has_motion = blocks().any(|b| b.values.iter().any(|(prop, _)| *prop == PropId::Animate));
    if !has_motion {
        return None;
    }
    let has_modes = css.read.themes.modes.len() > 1;
    let mut changing: BTreeSet<PropId> = BTreeSet::new();
    for block in blocks() {
        for (prop, val) in &block.values {
            let changes = match val {
                Some(Val::Token(_)) => has_modes,
                Some(Val::Slot { .. }) => true,
                _ => false,
            };
            if changes || !block.is_always() || group.len() > 1 {
                changing.insert(*prop);
            }
        }
    }
    if !changing.iter().any(|prop| would_move(*prop)) {
        return None;
    }
    let mut names: Vec<&str> = changing
        .iter()
        .flat_map(|prop| moved(*prop))
        .copied()
        .collect();
    names.dedup();
    Some(names)
}
