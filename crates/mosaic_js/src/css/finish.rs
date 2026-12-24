//! From all views to the style sheet.

use std::collections::{BTreeSet, HashMap};

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::StyleValue;
use mosaic_ir::{CompId, Expr, ExprKind};

use super::cascade::Cascade;
use super::layout::frame;
use super::look::{Setting, moved, would_move};
use super::motion::{Normal, Opacity, Transition};
use super::names::Names;
use super::print::{self, Writer};
use super::rules::{self, Classes, Used};
use super::selector::{GroupMeaning, Selectors};
use super::sheet::{Entries, SetBy, marked, symbol_of, with_unit};
use super::slot::{Format, Part, Reading};
use super::state::{Hole, Reader, State, Val};
use super::symbol::{Owner, Symbol, Symbols};
use super::theme::{Place, named_token};
use super::value::{bare, float, parts, tabular, tracking};
use super::view::{Block, Blocks, ViewId};
use super::web::{AsksItself, Web};
use super::when::{Fact, What};
use super::{Css, Leaf, Played, Sheet, Target, Toggle, Value, ViewCss};

const RESET: &str = include_str!("../../runtime/reset.css");

/// Rules that belong to the elements but not to the browser's own look.
const SVG: &str = "svg{fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}";
const EMPTY: &str = ".e:empty::before{content:\"\\200b\"}";
/// The element for a gradient that goes outward, which can be asked for its size.
const GRADIENT: &str = ".g{position:absolute;inset:0;z-index:-1;border-radius:inherit;overflow:clip;container-type:size}\
.g::before{content:\"\";position:absolute;inset:0;background:var(--paint)}";
/// It also reaches under the border.
const EDGES: &str = ".g{inset-block:var(--edge-y);inset-inline:var(--edge-x)}";

/// Everything about the views, before names are known.
pub(super) fn finish(css: &Css<'_>) -> Sheet {
    let none = |_: CompId| None;
    let mut web = web(css, &none);
    // Without queries nobody asks for the own width.
    let _ = web.find_content();
    let mut queries = queries(css, &web);
    let mut web = loop {
        let query = |comp: CompId| queries.get(&comp).copied();
        let mut web = self::web(css, &query);
        match web.find_content() {
            Ok(()) => break web,
            Err(AsksItself(comp)) => {
                if queries.remove(&comp).is_none() {
                    queries.clear();
                }
            }
        }
    };
    web.find_forms();
    let settings = settings(css, &web, &queries);
    let enter = usual_motion(css, "motion.enter");
    let mut cascade = Cascade::new(&web, &settings, enter);
    cascade.write();

    let symbols = Symbols::default();
    let meaning = |node: ViewId| GroupMeaning {
        all: web.group[&node].iter().map(|id| css.views[*id].meaning.clone()).collect(),
        has_layer: web.has_inside(node, &|view| web.kind(view) == NodeKind::Layer),
    };
    let selectors = Selectors {
        web: &web,
        cascade: &cascade,
        symbols: &symbols,
        meaning: &meaning,
        can_claim: css.options.can_claim,
    };
    let entries = Entries::new(css.program, &css.read, &cascade, &selectors);
    let page = Page {
        css,
        web: &web,
        cascade: &cascade,
        settings: &settings,
        symbols: &symbols,
        entries: &entries,
    };
    page.write()
}

fn web<'c, 'p>(css: &'c Css<'p>, query: &dyn Fn(CompId) -> Option<f32>) -> Web<'c, 'p> {
    let takes_drops = |node: ViewId| css.views.iter().any(|v| v.node == node && v.meaning.takes_drops);
    let of = Blocks {
        read: &css.read,
        query,
    };
    let views = css.views.iter_enumerated();
    let blocks = views.map(|(id, view)| of.of(id, &view.own, takes_drops(view.node)));
    Web::new(&css.read, &css.views, &css.children, &css.window, &css.roots, blocks.collect())
}

/// The motion of the theme for `enter` or `exit`. If themes have different ones, it is that of the first.
fn usual_motion<'c>(css: &'c Css<'_>, name: &str) -> Option<&'c Expr> {
    let token = named_token(css.program, name)?;
    css.read.themes.value(css.read.themes.modes.first()?, token)
}

/// The components whose width the browser can be asked for, with the padding and border of their roots.
fn queries(css: &Css<'_>, web: &Web<'_, '_>) -> HashMap<CompId, f32> {
    let mut asking: BTreeSet<CompId> = BTreeSet::new();
    let mut not: BTreeSet<CompId> = BTreeSet::new();
    for (id, view) in css.views.iter_enumerated() {
        let asks = |block: &Block| {
            block.when().facts().any(|fact| {
                matches!(fact, Fact::Switch(s) if matches!(s.what, What::SelfWidth(_)))
            })
        };
        let Some(comp) = view.own.comp.filter(|_| web.blocks[id.index()].iter().any(asks)) else {
            continue;
        };
        asking.insert(comp);
        // An element can't be asked for its own width.
        if css.roots.iter().any(|(c, root)| *c == comp && web.node(*root) == view.node) {
            not.insert(comp);
        }
    }
    let frame_of = |view: ViewId| {
        let kind = web.kind(view);
        let of = |state: &State<'_, '_>| frame(kind, state)[0].known();
        let blocks = web.blocks_of(view);
        let usual = of(&web.state(view, blocks.iter().filter(|block| block.is_always())))?;
        let props = [PropId::PadStart, PropId::PadEnd, PropId::BorderStart, PropId::BorderEnd];
        (!web.can(view, &props, &|state| of(state) != Some(usual))).then_some(usual as f32)
    };
    let mut out = HashMap::new();
    for comp in asking.difference(&not) {
        let roots = || css.roots.iter().filter(|(c, _)| c == comp).flat_map(|(_, root)| {
            web.group[&web.node(*root)].iter().copied()
        });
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
        style.rules.iter().flat_map(|rule| &rule.values).chain(&style.base)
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

/// What views look like because of others, or of the whole program.
fn settings(
    css: &Css<'_>,
    web: &Web<'_, '_>,
    queries: &HashMap<CompId, f32>,
) -> HashMap<ViewId, Setting> {
    let fonts = fonts(css);
    let has_tracking = fonts.iter().any(|font| font.as_ref().is_none_or(|e| tracking(e) != "0"));
    let has_figures = fonts.iter().any(|font| font.as_ref().is_none_or(tabular));
    let mut out = HashMap::new();
    for (&node, group) in &web.group {
        let has = |view: ViewId, prop: PropId| {
            let blocks = &web.blocks[view.index()];
            blocks.iter().any(|b| b.values.iter().any(|(p, val)| *p == prop && val.is_some()))
        };
        let isolates = web.children_of(node).iter().any(|child| {
            web.chain(child.view).into_iter().any(|view| has(view, PropId::Z))
        });
        let has_helper = web.has_helper(node);
        let names = css.roots.iter().filter(|(_, root)| web.node(*root) == node);
        let mut names: Vec<CompId> = names.map(|(c, _)| *c).filter(|c| queries.contains_key(c)).collect();
        names.sort_unstable();
        names.dedup();
        let container = (!names.is_empty()).then(|| {
            if queries.len() == 1 {
                return String::new();
            }
            let names = names.iter().map(|comp| css.read.mark(Hole::Container(comp.0)));
            names.collect::<Vec<_>>().join(" ")
        });
        let normal = normal(web, group);
        let says_opacity = asks_opacity(css, group, normal.opacity);
        let is_left = group.iter().any(|view| css.views[*view].meaning.has_leaving);
        let setting = Setting {
            can_mirror: css.options.can_mirror,
            has_tracking,
            has_figures,
            has_helper,
            has_edges: has_helper
                && super::look::EDGES.iter().any(|edge| group.iter().any(|view| has(*view, *edge))),
            isolates,
            container,
            moves: moves(css, web, node),
            is_pressed: group.iter().any(|view| css.views[*view].meaning.is_pressed),
            is_left,
            normal,
            says_opacity,
        };
        out.insert(node, setting);
    }
    // These are inherited, so all have to say them or none.
    if out.values().any(|setting| setting.has_edges) {
        out.values_mut().for_each(|setting| setting.has_edges = setting.has_helper);
    }
    out
}

/// All fonts of the program. `None` is one that it computes.
fn fonts(css: &Css<'_>) -> Vec<Option<Expr>> {
    let mut out = Vec::new();
    let mut token = |id| out.extend(css.read.themes.values(id).into_iter().map(Some));
    named_token(css.program, "font.body").into_iter().for_each(&mut token);
    for view in &css.views {
        let style = &view.own.style;
        let values = style.rules.iter().flat_map(|rule| &rule.values).chain(&style.base);
        for (_, value) in values.filter(|(prop, _)| *prop == PropId::Font) {
            match value {
                StyleValue::Const(font) => out.push(Some(font.expr().clone())),
                StyleValue::Token(id) => out.extend(css.read.themes.values(*id).into_iter().map(Some)),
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
    let mut names: Vec<&str> = changing.iter().flat_map(|prop| moved(*prop)).copied().collect();
    names.dedup();
    Some(names)
}

/// Everything that is known when the sheet is written.
struct Page<'a, 'c, 'p> {
    css: &'c Css<'p>,
    web: &'a Web<'c, 'p>,
    cascade: &'a Cascade<'a, 'c, 'p>,
    settings: &'a HashMap<ViewId, Setting>,
    symbols: &'a Symbols,
    entries: &'a Entries,
}

/// Values of the page that views have if they say nothing.
struct Defaults {
    /// For the body: text, focus and the color of the window.
    body: Vec<(String, String)>,
    /// The same for a part of the page with another theme, which has no background of its own.
    part: Vec<(String, String)>,
}

/// A value of a view, before names are known.
struct Early {
    value: Value,
    set: SetBy,
}

impl Page<'_, '_, '_> {
    fn write(&self) -> Sheet {
        let defaults = self.defaults();
        let mut more: Vec<String> = defaults.body.iter().map(|(_, value)| value.clone()).collect();
        let early: IndexVec<ViewId, Vec<Early>> =
            self.css.views.indices().map(|view| self.values(view)).collect();
        for value in early.iter().flatten() {
            more.extend(value.value.leaves.iter().filter_map(|leaf| match leaf {
                Leaf::Text(text) => Some(text.clone()),
                _ => None,
            }));
        }
        for setting in self.settings.values() {
            more.extend(setting.container.iter().map(|names| self.marked(names)));
        }
        let names = Names::new(
            self.entries,
            self.symbols,
            &self.css.views,
            &more,
            self.css.options.is_readable,
        );
        let used = self.used();
        let needed = used.classes().with(Classes::L);
        let needed = self.symbols.asked().into_iter().fold(needed, Classes::with);
        let views = early.raw.into_iter().enumerate();
        let views: IndexVec<ViewId, ViewCss> =
            views.map(|(i, early)| self.view(ViewId(i as u32), early, needed, &names)).collect();
        let text = self.text(&used, &defaults, &names, views.iter().any(asks_direction));
        Sheet { text, views }
    }

    fn marked(&self, text: &str) -> String {
        let read: &Reader<'_> = &self.css.read;
        let symbol = |hole| symbol_of(self.css.program, read, hole, &|_| Owner::Own);
        marked(text, read, self.symbols, &symbol)
    }

    fn defaults(&self) -> Defaults {
        let mut body = Vec::new();
        let mut add = |name: &str, token: &str, format: Format| {
            let Some(id) = named_token(self.css.program, token) else {
                return;
            };
            let text = self.css.read.text(&Val::Token(id), Reading::new(Part::Whole, format));
            if let Some(text) = text {
                body.push((name.to_string(), self.marked(&text)));
            }
        };
        add("color", "color.text", Format::Color);
        add("font", "font.body", Format::Font);
        if self.settings.values().any(|setting| setting.has_tracking) {
            add("letter-spacing", "font.body", Format::Tracking);
        }
        if self.settings.values().any(|setting| setting.has_figures) {
            add("font-variant-numeric", "font.body", Format::Figures);
        }
        add("--ring", "color.focus", Format::Color);
        let part = body.clone();
        let mut add = |name: &str, token: &str, format: Format| {
            let id = named_token(self.css.program, token)?;
            let text = self.css.read.text(&Val::Token(id), Reading::new(Part::Whole, format))?;
            body.push((name.to_string(), self.marked(&text)));
            Some(())
        };
        add("background", "color.surface", Format::Color);
        Defaults { body, part }
    }

    /// What the program sets for a view, with the texts of constants.
    fn values(&self, view: ViewId) -> Vec<Early> {
        let entry = &self.entries.all[self.entries.of[&view]];
        let own = &self.css.views[view].own;
        let mut out = Vec::new();
        for set in &entry.set {
            let SetBy::Value(slot, reading) = set else {
                continue;
            };
            let target = match entry.inline.get(set) {
                Some(name) => Target::Style(name.clone()),
                None => Target::Variable(String::new()),
            };
            let leaves = own.leaves.get(slot).into_iter().flatten();
            let leaves = leaves.map(|leaf| match leaf {
                None => Leaf::Computed,
                Some(e) => self.leaf(e, reading, &target),
            });
            let value = Value {
                slot: *slot,
                reading: reading.clone(),
                leaves: leaves.collect(),
                target,
                can_be_none: own.optional.contains(slot),
            };
            out.push(Early {
                value,
                set: set.clone(),
            });
        }
        out
    }

    fn leaf(&self, e: &Expr, reading: &Reading, target: &Target) -> Leaf {
        let text = match bare(e).kind {
            ExprKind::None => None,
            // A part of a token can be missing.
            ExprKind::Token(id) => self.css.read.text(&Val::Token(id), reading.clone()),
            _ => self.css.read.constant(e, reading),
        };
        match text {
            None => Leaf::Unset,
            Some(text) => {
                let text = self.marked(&text);
                Leaf::Text(match target {
                    Target::Variable(_) => with_unit(text, &reading.format),
                    Target::Style(_) => text,
                })
            }
        }
    }

    /// The rules of the layout style sheet that apply to something.
    fn used(&self) -> Used {
        let mut used = Used::default();
        for (view, classes) in &self.cascade.classes {
            for context in &self.cascade.contexts[&self.web.node(*view)] {
                let mut place = context.classes;
                for (i, this) in classes.iter().enumerate() {
                    let inner = match (i, self.web.kind(*view)) {
                        (1, NodeKind::TextInput) => Classes::INPUT.with(Classes::TEXTAREA),
                        _ => Classes::NONE,
                    };
                    used.add(this.with(inner), place);
                    place = rules::Place {
                        parent: *this,
                        outer: place.parent,
                    };
                }
            }
        }
        used
    }

    fn view(&self, id: ViewId, early: Vec<Early>, needed: Classes, names: &Names) -> ViewCss {
        let view = &self.css.views[id];
        let entry_id = self.entries.of[&id];
        let entry = &self.entries.all[entry_id];
        let mut classes: Vec<String> = Vec::new();
        for (i, own) in self.cascade.classes[&id].iter().enumerate() {
            let added = match view.base {
                Some(_) if i > 0 => break,
                Some(base) => own.without(self.cascade.classes[&base][i]),
                None => *own,
            };
            let mut names_of: Vec<String> = added.needed(needed).names().collect();
            if i == 0 {
                names_of.extend(names.entries.get(&entry_id).cloned());
                names_of.extend(names.views.get(&id).cloned());
            }
            classes.push(names_of.join(" "));
        }
        let toggles = entry.set.iter().filter_map(|set| match set {
            SetBy::Class(what) => Some(Toggle {
                class: names.toggles.get(&(entry_id, *what))?.clone(),
                what: *what,
                leaves: view.own.leaves_for(*what),
            }),
            SetBy::Value(..) => None,
        });
        let values = early.into_iter().map(|Early { mut value, set }| {
            if let Target::Variable(name) = &mut value.target {
                *name = format!("--{}", names.values[&(entry_id, set)]);
            }
            for leaf in &mut value.leaves {
                if let Leaf::Text(text) = leaf {
                    *text = names.text(text, self.symbols, entry_id);
                }
            }
            value
        });
        let played = |prop: PropId| self.played(id, prop);
        ViewCss {
            form: self.web.form(id),
            classes,
            toggles: toggles.collect(),
            values: values.collect(),
            has_gradient: view.base.is_none() && self.settings[&view.node].has_helper,
            enter: played(PropId::Enter),
            exit: played(PropId::Exit),
            animate: played(PropId::Animate),
        }
    }

    /// What the runtime plays for a view. A condition around these has no influence.
    fn played(&self, view: ViewId, prop: PropId) -> Option<Played> {
        let style = &self.css.views[view].own.style;
        let (_, value) = style.base.iter().find(|(p, _)| *p == prop)?;
        let constant = match value {
            StyleValue::Slot(slot) => return Some(Played::Slot(*slot)),
            StyleValue::Const(constant) => constant.clone(),
            StyleValue::Token(id) => self.css.read.themes.constant(*id)?,
        };
        if prop == PropId::Animate {
            return Some(Played::Script {
                text: super::motion::Motion::new(constant.expr()).script(),
                with_parent: false,
            });
        }
        let is_enter = prop == PropId::Enter;
        let usual = usual_motion(self.css, if is_enter { "motion.enter" } else { "motion.exit" });
        let transition = Transition::new(constant.expr(), usual)?;
        let normal = &self.settings[&self.web.node(view)].normal;
        (!is_enter || !transition.is_animation()).then(|| Played::Script {
            text: transition.script(normal, self.css.options.can_mirror),
            with_parent: transition.with_parent,
        })
    }

    /// `asks_direction` says that something the program sets depends on the direction of text.
    fn text(&self, used: &Used, defaults: &Defaults, names: &Names, asks_direction: bool) -> String {
        let is_readable = self.css.options.is_readable;
        let mut views = Writer::new(is_readable);
        self.write_views(&mut views, names);
        let views = views.finish();
        let frames = self.keyframes(names);
        // What the rules turned out to use.
        let has = |name: &str| {
            views.contains(name) || frames.contains(name) || name == DIRECTION && asks_direction
        };

        let mut out = Writer::new(is_readable);
        out.inside(&["@layer".into()]);
        for rule in self.reset().iter().chain(&used.rules()) {
            if let Some(note) = rule.note.as_ref().filter(|note| !note.starts_with("@part")) {
                out.note(note);
            }
            out.rule(&rule.selector, &rule.decls);
        }
        out.inside(&[]);
        self.write_tokens(&mut out, defaults, names, &has);
        let mut text = out.finish();
        text += &views;
        text += &frames;
        text
    }

    /// The rules for elements that there are.
    fn reset(&self) -> Vec<rules::Rule> {
        let has = |name: &str| self.css.elements.contains(name);
        let has_kind = |kind| self.css.views.iter().any(|view| view.kind == kind);
        let has_field = has_kind(NodeKind::TextInput) || has("input") || has("textarea");
        let has_exit = self.css.views.iter().any(|view| {
            view.own.style.base.iter().any(|(prop, _)| *prop == PropId::Exit)
        });
        let mut out = Vec::new();
        let mut is_wanted = true;
        for mut rule in rules::parse(RESET) {
            if let Some(part) = rule.note.as_ref().and_then(|note| note.strip_prefix("@part ")) {
                is_wanted = match part.split('.').next().unwrap_or_default() {
                    "always" => true,
                    "h1-h6" => ["h1", "h2", "h3", "h4", "h5", "h6"].into_iter().any(has),
                    "ul, ol" => has("ul") || has("ol"),
                    "a" => has("a"),
                    "button, input, textarea" => has("button") || has_field,
                    "input, textarea" => has_field,
                    "fieldset" => has("fieldset"),
                    "img, canvas, svg" => {
                        [NodeKind::Image, NodeKind::Canvas, NodeKind::Icon].into_iter().any(has_kind)
                    }
                    "popover, dialog" => has_kind(NodeKind::Layer),
                    "exit" => has_exit,
                    "hidden text for assistive technology" => has("away"),
                    "press and drag" => has("drag"),
                    other => {
                        debug_assert!(false, "reset.css has a part that isn't known here: {other}");
                        true
                    }
                };
            }
            if is_wanted {
                rule.note = None;
                out.push(rule);
            }
        }
        let mut more = |css: &str, is_wanted: bool| {
            if is_wanted {
                out.extend(rules::parse(css));
            }
        };
        more(SVG, has_kind(NodeKind::Icon));
        more(EMPTY, has("e"));
        more(GRADIENT, self.settings.values().any(|setting| setting.has_helper));
        more(EDGES, self.settings.values().any(|setting| setting.has_edges));
        out
    }

    fn write_views(&self, out: &mut Writer, names: &Names) {
        let is_stacked: BTreeSet<usize> = {
            let above = self.css.views.iter_enumerated().filter(|(_, view)| view.base.is_some());
            above.map(|(id, _)| self.entries.of[&id]).collect()
        };
        // Queries, selectors and declarations.
        let mut rules: Vec<(Vec<String>, Vec<String>, Vec<(String, String)>)> = Vec::new();
        let mut first_of: HashMap<Vec<(String, String)>, usize> = HashMap::new();
        for &id in &self.entries.order {
            let entry = &self.entries.all[id];
            for (i, part) in entry.parts.iter().enumerate() {
                let style = print::Style {
                    can_mirror: self.css.options.can_mirror,
                    is_first: i == 0 && part.is_plain() && !is_stacked.contains(&id),
                };
                let values: Vec<(String, String)> = part
                    .values
                    .iter()
                    .map(|(name, value)| (name.clone(), names.text(value, self.symbols, id)))
                    .collect();
                let decls = print::combined(&values, style);
                // Selectors with the same queries around them make one rule.
                let mut groups: Vec<(Vec<String>, Vec<String>)> = Vec::new();
                for selector in &part.selectors {
                    let mut queries = Vec::new();
                    if !selector.media.is_empty() {
                        queries.push(format!("@media{}", spaced(&selector.media)));
                    }
                    if !selector.container.is_empty() {
                        let text = names.text(&selector.container, self.symbols, id);
                        queries.push(format!("@container{}", spaced(&text)));
                    }
                    let text = names.text(&selector.text(entry.weak[i]), self.symbols, id);
                    match groups.iter_mut().find(|(other, _)| *other == queries) {
                        Some((_, texts)) => texts.push(text),
                        None => groups.push((queries, vec![text])),
                    }
                }
                for (queries, selectors) in groups {
                    // Nothing before the first rule of a node is about it, so it can stand together with others that say the same.
                    if style.is_first && !decls.is_empty() {
                        if let Some(first) = first_of.get(&decls) {
                            rules[*first].1.extend(selectors);
                            continue;
                        }
                        first_of.insert(decls.clone(), rules.len());
                    }
                    rules.push((queries, selectors, decls.clone()));
                }
            }
        }
        for (queries, selectors, decls) in rules {
            out.inside(&queries);
            out.rule(&selectors.join(","), &decls);
        }
    }

    fn keyframes(&self, names: &Names) -> String {
        let mut out = Writer::new(self.css.options.is_readable);
        for (name, number) in names.others() {
            let Symbol::Keyframes(frames) = self.symbols.get(number) else {
                continue;
            };
            // Sizes without a number move only in browsers that know this.
            let is_sized = frames.contains("overflow:clip");
            if is_sized {
                out.inside(&["@supports(interpolate-size:allow-keywords)".into()]);
            }
            out.raw(&format!("@keyframes {name}{{{frames}}}"));
            out.inside(&[]);
        }
        out.finish()
    }

    /// Custom properties for tokens, and what the page itself looks like.
    fn write_tokens(
        &self,
        out: &mut Writer,
        defaults: &Defaults,
        names: &Names,
        has: &dyn Fn(&str) -> bool,
    ) {
        let themes = &self.css.read.themes;
        let tokens = |mode: usize| -> Vec<(String, String)> {
            let others = names.others();
            let all = others.iter().filter_map(|(name, number)| match self.symbols.get(*number) {
                Symbol::Token(texts, _) => {
                    Some((format!("--{name}"), texts[mode].clone()))
                }
                _ => None,
            });
            all.collect()
        };
        let named = |values: &[(String, String)]| -> Vec<(String, String)> {
            let texts = values.iter();
            texts.map(|(n, v)| (n.clone(), names.text(v, self.symbols, 0))).collect()
        };
        let is_dark = |place: Place| themes.modes.iter().any(|m| m.place == place && m.is_dark);
        let (light, dark) = (!is_dark(Place::Page), is_dark(Place::Dark));
        let has_parts = themes.modes.iter().any(|mode| mode.place == Place::Part);
        let mut root = if themes.modes.is_empty() { Vec::new() } else { tokens(0) };
        let scheme = |dark: bool| ("color-scheme".to_string(), if dark { "dark" } else { "light" }.to_string());
        if themes.has_dark() && light && dark {
            root.push(("color-scheme".into(), "light dark".into()));
        } else if !light || has_parts && is_dark(Place::Part) {
            root.push(scheme(!light));
        }
        if self.moves_sizes() || has("interpolate-size") {
            root.push(("interpolate-size".into(), "allow-keywords".into()));
        }
        out.rule(":root", &root);
        for (i, mode) in themes.modes.iter().enumerate() {
            match mode.place {
                Place::Page => {}
                Place::Dark => {
                    let query = ["@media(prefers-color-scheme:dark)".to_string()];
                    let mut decls = tokens(i);
                    if !themes.sets_dark() {
                        out.inside(&query);
                        out.rule(":root", &decls);
                        out.inside(&[]);
                        continue;
                    }
                    decls.push(scheme(mode.is_dark));
                    out.inside(&query);
                    out.rule(":root:where(:not([data-dark=\"0\"]))", &decls);
                    out.inside(&[]);
                    out.rule("[data-dark=\"1\"]", &decls);
                    out.rule("[data-dark=\"0\"]", &[scheme(!light)]);
                }
                Place::Part => {
                    let mut decls = tokens(i);
                    decls.extend(named(&defaults.part));
                    decls.push(scheme(mode.is_dark));
                    out.rule(&themes.attribute(mode.theme), &decls);
                }
            }
        }
        out.rule("body", &named(&defaults.body));
        if self.css.options.can_mirror && has(DIRECTION) {
            out.rule("[dir=rtl]", &[("--dir".into(), "-1".into())]);
            out.rule("[dir=rtl] [dir=ltr]", &[("--dir".into(), "1".into())]);
        }
        let animates = self.css.views.iter().any(|view| {
            let style = &view.own.style;
            let values = style.rules.iter().flat_map(|rule| &rule.values).chain(&style.base);
            values.into_iter().any(|(prop, _)| *prop == PropId::Animate)
        });
        if animates {
            out.inside(&["@media(prefers-reduced-motion:reduce)".into()]);
            out.rule("*", &[("transition-property".into(), "opacity!important".into())]);
            out.inside(&[]);
        }
    }

    /// Whether a size that isn't a number can move to one that is, or a view that comes makes room for itself.
    fn moves_sizes(&self) -> bool {
        let has = |view: ViewId, prop: PropId, is_changing: bool| {
            let blocks = &self.web.blocks[view.index()];
            blocks.iter().any(|block| {
                block.values.iter().any(|(p, val)| {
                    let changes = !block.is_always() || matches!(val, Some(Val::Slot { .. }));
                    *p == prop && (changes || !is_changing)
                })
            })
        };
        let collapses = |view: ViewId| {
            let style = &self.css.views[view].own.style;
            style.base.iter().any(|(prop, value)| {
                let StyleValue::Const(constant) = value else {
                    return false;
                };
                matches!(prop, PropId::Enter)
                    && Transition::new(constant.expr(), None).is_some_and(|t| t.collapse && t.is_animation())
            })
        };
        self.web.group.values().any(|group| {
            group.iter().any(|view| has(*view, PropId::Animate, false))
                && group.iter().any(|view| {
                    has(*view, PropId::Width, true) || has(*view, PropId::Height, true)
                })
                || group.iter().any(|view| collapses(*view))
        })
    }
}

/// What a value has in it that is another one where text goes from right to left.
const DIRECTION: &str = "var(--dir,1)";

/// Whether something that the program sets or plays for a view has [`DIRECTION`] in it.
fn asks_direction(view: &ViewCss) -> bool {
    let is_played = [&view.enter, &view.exit].into_iter().flatten().any(|played| match played {
        Played::Script { text, .. } => text.contains(DIRECTION),
        // The runtime writes it.
        Played::Slot(_) => true,
    });
    is_played
        || view.values.iter().any(|value| {
            let is_written = |leaf: &Leaf| matches!(leaf, Leaf::Text(text) if text.contains(DIRECTION));
            let words = match &value.reading.format {
                Format::Word(words) => *words,
                _ => &[],
            };
            value.leaves.iter().any(is_written) || words.iter().any(|word| word.contains(DIRECTION))
        })
}

/// A space in front of a query that begins with a word.
fn spaced(query: &str) -> String {
    if query.starts_with('(') { query.into() } else { format!(" {query}") }
}
