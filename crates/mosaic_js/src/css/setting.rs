//! What views depend on besides their own state: the others around and in them, and what the whole program uses.

use std::collections::{BTreeSet, HashMap, HashSet};

use mosaic_abi::{NodeKind, PropId, TextAlign};
use mosaic_base::Idx;
use mosaic_ir::style::StyleValue;
use mosaic_ir::{CompId, Expr, ExprKind};

use super::Css;
use super::form::Form;
use super::layout::frame;
use super::look::{self, Setting, moved};
use super::motion::{Normal, Opacity, Transition};
use super::slot::Part;
use super::state::{Hole, State, Val};
use super::theme::named_token;
use super::value::{bare, boolean, case, float, ligatures, parts, tabular, tracking};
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
        if web.roots.contains(&(comp, view.node)) {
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
            let nodes = web
                .roots
                .range((*comp, ViewId(0))..=(*comp, ViewId(u32::MAX)));
            nodes.flat_map(|(_, node)| web.group[node].iter().copied())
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
        if is_same && roots().all(is_container) {
            out.insert(*comp, first);
        }
    }
    out
}

/// Whether some view has a `direction` of its own, in a program that isn't always from left to right.
pub(crate) fn turns(css: &Css<'_>) -> bool {
    css.options.can_mirror && !given(css, PropId::Direction).is_empty()
}

/// Whether this is an icon that is mirrored in some state, on a page that may run from right to left.
fn flips(css: &Css<'_>, web: &Web<'_, '_>, group: &[ViewId]) -> bool {
    let values = |prop: PropId| {
        let blocks = group.iter().flat_map(|view| &web.blocks[view.index()]);
        blocks.flat_map(move |block| block.values.iter().filter(move |(p, _)| *p == prop))
    };
    // What isn't a constant can be both.
    let can_be = |value: &Option<Val>, is: bool, part: Part| match value {
        Some(Val::Const(constant)) => boolean(part.of(constant.expr())) == is,
        Some(_) => true,
        None => false,
    };
    let mut data = values(PropId::Data);
    let mut mirror = values(PropId::Mirror).peekable();
    css.options.can_mirror
        && group.iter().any(|view| web.kind(*view) == NodeKind::Icon)
        && data.any(|(_, value)| can_be(value, true, Part::IconMirrored))
        && (mirror.peek().is_none() || mirror.any(|(_, value)| can_be(value, true, Part::Whole)))
}

/// What the views of one element look like in every state, as far as `enter` and `exit` add to it.
fn normal(web: &Web<'_, '_>, group: &[ViewId], flips: bool) -> Normal {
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
        flips,
    }
}

/// Whether `enter` or `exit` of these views need the opacity that they have by themselves as a custom property.
fn asks_opacity(css: &Css<'_>, group: &[ViewId], own: Opacity) -> bool {
    let is_played = |prop: &PropId| matches!(prop, PropId::Enter | PropId::Exit);
    let entries = group.iter().flat_map(|view| {
        let style = &css.views[*view].own.style;
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        // The runtime makes the look for those with a condition.
        let when = rules.clone().any(|(prop, _)| is_played(prop));
        rules.chain(&style.base).map(move |entry| (when, entry))
    });
    let mut played = entries.filter(|(_, (prop, _))| is_played(prop));
    played.any(|(when, (_, value))| {
        let constant = match value {
            // And for this one.
            StyleValue::Slot(_) => return true,
            _ if when => return true,
            StyleValue::Const(constant) => Some(constant.clone()),
            StyleValue::Token(id) => css.read.themes.constant(*id),
        };
        let transition = constant.and_then(|constant| Transition::new(constant.expr(), None));
        own == Opacity::Varies && transition.is_some_and(|transition| transition.asks_opacity())
    })
}

/// Views in a `Box` that come after one which CSS paints late: an element with a position, an opacity or a transform is in front of all others
/// without one, also of those after it. With a position of their own, they are painted in order again. `helped` are the nodes with a helper.
fn covering(css: &Css<'_>, web: &Web<'_, '_>, helped: &HashSet<ViewId>) -> HashSet<ViewId> {
    const LATE: [PropId; 16] = [
        PropId::Z,
        PropId::Opacity,
        PropId::Blend,
        PropId::Blur,
        PropId::BackdropBlur,
        PropId::Scale,
        PropId::Rotate,
        PropId::OffsetX,
        PropId::OffsetY,
        PropId::OffsetXPart,
        PropId::OffsetYPart,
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
            NodeKind::Layer => false,
            NodeKind::Custom | NodeKind::Platform => true,
            // The one with the picture is placed in the other.
            _ if web.form(view) == Form::Over => true,
            _ => {
                css.views[view].meaning.has_leaving
                    || helped.contains(&web.node(view))
                    || values.any(|values| {
                        let mut late = values.iter().filter(|(prop, _)| LATE.contains(prop));
                        late.any(|(_, value)| value.is_some())
                    })
            }
        }
    };
    let mut out = HashSet::new();
    let of_boxes = || {
        let nodes = web.children.iter();
        nodes.filter(|(node, _)| web.kind(**node) == NodeKind::Box)
    };
    if of_boxes().next().is_none() {
        return out;
    }
    let late: HashSet<ViewId> = css.views.indices().filter(|view| is_late(*view)).collect();
    let has_late = web.nodes_around(late.iter().copied());
    for (_, children) in of_boxes() {
        let first = children
            .iter()
            .position(|c| late.contains(&c.view) || has_late.contains(&web.node(c.view)));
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
    let nodes = web.group.keys().copied();
    let helped: HashSet<ViewId> = nodes.filter(|node| web.has_helper(*node)).collect();
    let covering = covering(css, web, &helped);
    let is_justified = |align: &Option<Expr>| {
        let case = align.as_ref().and_then(case);
        case.is_none_or(|(case, _)| case == TextAlign::Justify as u32)
    };
    let has_justified = given(css, PropId::TextAlign).iter().any(is_justified);
    let mut asked: HashMap<ViewId, Vec<CompId>> = HashMap::new();
    for (comp, node) in web
        .roots
        .iter()
        .filter(|(comp, _)| queries.contains_key(comp))
    {
        asked.entry(*node).or_default().push(*comp);
    }
    let turns = turns(css);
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
        let has_helper = helped.contains(&node);
        let names = asked.remove(&node).unwrap_or_default();
        let container = (!names.is_empty()).then(|| {
            if queries.len() == 1 {
                return String::new();
            }
            let names = names
                .iter()
                .map(|comp| css.read.mark(Hole::Container(comp.0)));
            names.collect::<Vec<_>>().join(" ")
        });
        let normal = normal(web, group, flips(css, web, group));
        let says_opacity = asks_opacity(css, group, normal.opacity);
        let is_left = group
            .iter()
            .any(|view| css.views[*view].meaning.has_leaving);
        let setting = Setting {
            can_mirror: css.options.can_mirror,
            turns,
            has_tracking,
            has_figures,
            has_apart,
            has_justified,
            is_lower: is_lower(css, web, node),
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

/// Whether the lines of each font of a `Span` are at most as high as those of the text it is in, or higher each time. `None` if that isn't known, or
/// not always the same.
fn is_lower(css: &Css<'_>, web: &Web<'_, '_>, node: ViewId) -> Option<bool> {
    if web.kind(node) != NodeKind::Span {
        return None;
    }
    let modes = &css.read.themes.modes;
    // How high the lines of all fonts of a view are, in each mode.
    let lines = |view: ViewId| -> Option<Vec<Vec<f64>>> {
        let of = |e: &Expr| float(Part::FontLine.of(e));
        let blocks = web.blocks_of(view);
        let values = blocks.iter().flat_map(|block| &block.values);
        let fonts = values.filter(|(prop, _)| *prop == PropId::Font);
        let lines = fonts.map(|(_, val)| match val.as_ref()? {
            Val::Const(font) => Some(vec![of(font.expr()); modes.len()]),
            Val::Token(id) => {
                let fonts = modes.iter().map(|mode| css.read.themes.value(mode, *id));
                fonts.map(|font| font.map(of)).collect()
            }
            Val::Slot { .. } => None,
        });
        lines.collect()
    };
    let has_font = |view: ViewId| {
        let blocks = web.blocks_of(view);
        let mut always = blocks.iter().filter(|block| block.is_always());
        always.any(|block| block.values.iter().any(|(prop, _)| *prop == PropId::Font))
    };
    let own = lines(node)?;
    let mut found = None;
    let texts = web.group[&node]
        .iter()
        .filter_map(|view| web.parents.get(view));
    for &text in texts.flatten() {
        let texts = lines(text).filter(|_| has_font(text))?;
        for (own, text) in own
            .iter()
            .flat_map(|own| texts.iter().map(move |text| (own, text)))
        {
            for (own, text) in own.iter().zip(text) {
                if *found.get_or_insert(own <= text) != (own <= text) {
                    return None;
                }
            }
        }
    }
    found
}

/// All fonts of the program. `None` is one that it computes.
fn fonts(css: &Css<'_>) -> Vec<Option<Expr>> {
    let mut out = given(css, PropId::Font);
    if let Some(id) = named_token(css.program, "font.body") {
        out.extend(css.read.themes.values(id).into_iter().map(Some));
    }
    out.retain(|font| font.as_ref().is_none_or(|e| !parts(e).is_empty()));
    out
}

/// What the program gives a property anywhere. `None` is something that it computes.
fn given(css: &Css<'_>, wanted: PropId) -> Vec<Option<Expr>> {
    let mut out = Vec::new();
    let token = |id| css.read.themes.values(id).into_iter().map(Some);
    for view in &css.views {
        let style = &view.own.style;
        let values = style
            .rules
            .iter()
            .flat_map(|rule| &rule.values)
            .chain(&style.base);
        for (_, value) in values.filter(|(prop, _)| *prop == wanted) {
            match value {
                StyleValue::Const(value) => out.push(Some(value.expr().clone())),
                StyleValue::Token(id) => out.extend(token(*id)),
                StyleValue::Slot(slot) => {
                    for leaf in view.own.leaves.get(slot).into_iter().flatten() {
                        match leaf.as_ref().map(|e| (e, &bare(e).kind)) {
                            Some((_, ExprKind::Token(id))) => out.extend(token(*id)),
                            Some((_, ExprKind::None)) => {}
                            Some((e, _)) => out.push(Some(e.clone())),
                            None => out.push(None),
                        }
                    }
                }
            }
        }
    }
    out
}

/// The properties that `animate` moves: those of the views themselves that change.
fn moves(css: &Css<'_>, web: &Web<'_, '_>, node: ViewId) -> Vec<&'static str> {
    let group = &web.group[&node];
    let blocks = || group.iter().flat_map(|view| &web.blocks[view.index()]);
    let has_motion = blocks().any(|b| b.values.iter().any(|(prop, _)| *prop == PropId::Animate));
    if !has_motion {
        return Vec::new();
    }
    // A `layout` writes the size that it gives to each of its children.
    let mut around = group
        .iter()
        .filter_map(|view| web.parents.get(view))
        .flatten();
    let is_placed = around.any(|view| web.kind(*view) == NodeKind::Custom);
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
    if is_placed {
        changing.remove(&PropId::Width);
        changing.remove(&PropId::Height);
    }
    let mut names = Vec::new();
    for name in changing.iter().flat_map(|prop| moved(*prop)) {
        if !names.contains(name) {
            names.push(*name);
        }
    }
    names
}
