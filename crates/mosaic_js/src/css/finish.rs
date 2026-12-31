//! From all views to the style sheet.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::{Style, StyleValue};
use mosaic_ir::{CompId, Expr, ExprKind, TokenId};

use super::cascade::{AROUND, Cascade};
use super::look::Setting;
use super::motion::Transition;
use super::names::{Names, PROPERTIES};
use super::print::{self, Writer, sides_at_once};
use super::rules::{self, Classes, Decl, Used};
use super::selector::{GroupMeaning, MORE_CONTRAST, Selectors};
use super::setting::{queries, settings, turns, usual_motion};
use super::sheet::{Entries, SetBy, marked, symbol_of, with_unit};
use super::slot::{Format, Part, Reading};
use super::state::{Reader, Val};
use super::symbol::{Owner, Symbol, Symbols};
use super::theme::{Mode, Place, named_token};
use super::value::{bare, token_in};
use super::view::{Blocks, ViewId};
use super::web::{AsksItself, Child, Count, Web};
use super::when::make_room;
use super::{Css, Leaf, PART_CLASS, Played, Sheet, Target, Toggle, Value, ViewCss};

const RESET: &str = include_str!("../../runtime/reset.css");

/// Rules that belong to the elements but not to the browser's own look.
const ICON: &str = ".icon{fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}";
/// A `Span` is no paragraph of its own.
const SPANS: &str = "p *,span *{unicode-bidi:normal}";
/// An icon that points sideways points the other way where the page runs from right to left. Not the view, whose `scale` is that of the program.
const FLIPPED: &str = "path{scale:var(--flip,1) 1;transform-origin:50%}";
/// The picture fills its place, and what is too much of it is cut.
const IMAGE: &str = "img{object-fit:cover}";
/// A text without letters is as high as one line.
const EMPTY: &str = ".e:empty::before{content:\"\\200b\"}";
/// The same for one with other elements in it, which are empty too. If it is the element of a gradient, there can be letters beside it, and no line may end
/// between them and this character.
const EMPTY_PARTS: &str = ".es:not(:has(>:not(:empty)))::before{content:\"\\2060\"}";
/// A part without letters doesn't make a line higher, whatever its font is.
const EMPTY_PART: &str = ".ep:empty{line-height:0!important}";
/// The element for a gradient that goes outward, which can be asked for its size.
const GRADIENT: &str = ".g{position:absolute;inset:0;z-index:-1;border-radius:inherit;overflow:clip;container-type:size}\
.g::before{content:\"\";position:absolute;inset:0;background:var(--paint)}";
/// A box that is empty and alone in another: the knob of a switch, and the circle of a radio button.
macro_rules! knob {
    () => {
        ":is(div,span)>:is(div,span):empty:only-child:not(.e)"
    };
}
/// What says of itself that it is chosen, without the lines of a `RadioGroup`, where the circle shows it. A `Button` says `aria-checked` in place of
/// `aria-pressed` in a program where others are links.
macro_rules! chosen {
    () => {
        concat!(
            ":is([aria-selected=true],[aria-current],[aria-pressed=true],[role=button][aria-checked=true],[role=radio][aria-checked=true]:not(:has(",
            knob!(),
            ")))"
        )
    };
}
/// Where the system forces its own colors on a page, grounds and shadows are gone, and with them what some views show. By what a program has: what brings
/// it back, in colors of the system. `chosen` is everything that can be `selected`, or pressed and stay so.
const FORCED: [(&[&str], &str); 6] = [
    (
        &["switch"],
        concat!(
            "[role=switch] :is(div,span):has(>:is(div,span):empty:only-child:not(.e)){outline:1px solid ButtonText;outline-offset:-1px}\
[role=switch][aria-checked=true] :is(div,span):has(>:is(div,span):empty:only-child:not(.e)){background:Highlight!important}\
[role=switch][aria-checked=false] ",
            knob!(),
            "{background:ButtonText!important}"
        ),
    ),
    (
        &["progressbar"],
        "[role=progressbar]{outline:1px solid ButtonText;outline-offset:-1px}\
[role=progressbar]>:is(div,span):empty{background:Highlight!important}",
    ),
    // One with nothing but room around its thumb shows what it means in its own ground, such as the colors to choose from.
    (
        &["slider"],
        "[role=slider]>:is(div,span):empty{background:ButtonText!important}\
[role=slider]>:is(div,span):empty:first-child{background:Highlight!important}\
[role=slider]:has(>:empty+:empty+:empty){forced-color-adjust:none}\
[role=slider]:has(>:empty+:empty+:empty)>:is(div,span):empty{background:none!important}",
    ),
    // So does a choice without words.
    (
        &["radio"],
        "[role=radio]:empty,[role=radio]:has(>svg:only-child){forced-color-adjust:none}",
    ),
    (
        &["separator"],
        "[role=separator]:empty,[role=separator]>:is(div,span):empty{background:CanvasText!important}",
    ),
    // The ring of the focus takes the place of this edge, and is thicker.
    (
        &["radio", "chosen"],
        concat!(
            chosen!(),
            "{outline:2px solid Highlight!important;outline-offset:-2px!important}",
            chosen!(),
            ":focus-visible{outline-width:4px!important;outline-offset:-4px!important}"
        ),
    ),
];
/// It also reaches under the border.
const EDGES: &str = ".g{inset-block:var(--edge-y);inset-inline:var(--edge-x)}";

/// Everything about the views, before names are known.
pub(super) fn finish(css: &Css<'_>) -> Sheet {
    make_room(css.options.is_readable);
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
    let layers = css.views.iter_enumerated();
    let layers = layers.filter(|(_, view)| view.kind == NodeKind::Layer);
    let has_layer = web.nodes_around(layers.map(|(id, _)| id));
    let known: RefCell<HashMap<ViewId, Rc<GroupMeaning>>> = RefCell::default();
    let meaning = |node: ViewId| {
        let mut known = known.borrow_mut();
        let of_node = known.entry(node).or_insert_with(|| {
            let all = web.group[&node].iter().map(|id| &css.views[*id].meaning);
            Rc::new(GroupMeaning::new(all, has_layer.contains(&node)))
        });
        of_node.clone()
    };
    let mut containers = settings.values().filter_map(|s| s.container.as_ref());
    let selectors = Selectors {
        web: &web,
        cascade: &cascade,
        symbols: &symbols,
        meaning: &meaning,
        can_claim: css.options.can_claim,
        window: css.options.window(),
        root: css.options.root(),
        has_containers: containers.any(|names| !names.is_empty()),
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
    let of = Blocks {
        read: &css.read,
        query,
    };
    let views = css.views.iter_enumerated();
    let blocks = views.map(|(id, view)| of.of(id, &view.own));
    Web::new(
        &css.read,
        &css.views,
        (&css.children, &css.places),
        &css.window,
        &css.roots,
        &|comp| {
            let uses = css.program.comps[comp].uses_size.unwrap_or_default();
            [uses.width, uses.height]
        },
        blocks.collect(),
    )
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
        let mut more: Vec<String> = defaults
            .body
            .iter()
            .map(|(_, value)| value.clone())
            .collect();
        let early: IndexVec<ViewId, Vec<Early>> = self
            .css
            .views
            .indices()
            .map(|view| self.values(view))
            .collect();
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
            self.css.options.is_part.then_some(PART_CLASS),
        );
        let used = self.used();
        let needed = used.classes().with(Classes::L);
        let needed = self.symbols.asked().into_iter().fold(needed, Classes::with);
        let views = early.raw.into_iter().enumerate();
        let views: IndexVec<ViewId, ViewCss> = views
            .map(|(i, early)| self.view(ViewId(i as u32), early, needed, &names))
            .collect();
        let asked: BTreeSet<&str> = views.iter().flat_map(asked).collect();
        let text = self.text(&used, &defaults, &names, &asked);
        let mut too_much = self.web.too_much.borrow().clone();
        let lost = self.web.lost.borrow();
        let text = if lost.is_empty() || !self.css.options.is_readable {
            too_much.extend(&*lost);
            text
        } else {
            let names: BTreeSet<&str> = lost.iter().map(|id| &*self.css.views[*id].name).collect();
            let names = names.into_iter().collect::<Vec<_>>().join(", ");
            format!(
                "/* Some rules are missing, because there are so many ways to fill these views: {names}. A build for release has them all, or says that it can't. */\n{text}"
            )
        };
        let too_much = too_much.into_iter().collect();
        Sheet {
            text,
            views,
            too_much,
            unsaid: self.web.unsaid.borrow().iter().copied().collect(),
        }
    }

    /// The class of a text that can be without letters, or of such a part of one, for the element that holds them. Most texts are never empty, and need none.
    fn empty(&self, id: ViewId) -> Option<&'static str> {
        let view = &self.css.views[id];
        if view.kind == NodeKind::Span {
            let mut values = self.web.blocks[id.index()].iter().flat_map(|b| &b.values);
            let is_higher = self.settings[&id].is_lower != Some(true)
                && values.any(|(prop, _)| *prop == PropId::Font);
            return (is_higher && !view.own.has_letters).then_some("ep");
        }
        if view.kind != NodeKind::Text || view.base.is_some() || view.own.has_letters {
            return None;
        }
        let parts = self.web.children_of(id);
        let has_letters = |part: &Child| self.css.views[part.view].own.has_letters;
        if parts
            .iter()
            .any(|part| part.count == Count::One && has_letters(part))
        {
            return None;
        }
        let has_gradient = self.settings[&id].has_helper && self.web.form(id).content() == 0;
        Some(if has_gradient || !parts.iter().all(has_letters) {
            "es"
        } else {
            "e"
        })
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
            let text = self
                .css
                .read
                .text(&Val::Token(id), Reading::new(Part::Whole, format));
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
        if self.settings.values().any(|setting| setting.has_apart) {
            add("font-variant-ligatures", "font.body", Format::Ligatures);
        }
        add("--ring", "color.focus", Format::Color);
        let part = body.clone();
        // One in a page of others has the background of that page.
        if self.css.options.is_part {
            return Defaults { body, part };
        }
        let mut add = |name: &str, token: &str, format: Format| {
            let id = named_token(self.css.program, token)?;
            let text = self
                .css
                .read
                .text(&Val::Token(id), Reading::new(Part::Whole, format))?;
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
                Some(name) if name.starts_with("--") => Target::Variable(name.clone()),
                Some(name) => Target::Style(name.clone()),
                None => Target::Variable(String::new()),
            };
            let leaves = own.leaves.get(slot).into_iter().flatten();
            let leaves = leaves.map(|leaf| match leaf {
                None => Leaf::Computed,
                Some(e) => self.leaf(e, reading, &target),
            });
            let value = Value {
                slot: own.same.get(slot).copied().unwrap_or(*slot),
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
        let of_token = |id: TokenId, format: Format| {
            let reading = Reading::new(Part::Whole, format);
            self.css.read.text(&Val::Token(id), reading)
        };
        let text = match (&bare(e).kind, token_in(e)) {
            (ExprKind::None, _) => None,
            // A part of a token can be missing.
            (ExprKind::Token(id), _) => self.css.read.text(&Val::Token(*id), reading.clone()),
            (_, Some((case, id))) => match (reading.part, &reading.format) {
                // The first case of a `Paint` is a color.
                (_, Format::Paint(_)) if case == 0 => of_token(id, Format::Color),
                (Part::Payload, format) => of_token(id, format.clone()),
                _ => return Leaf::Computed,
            },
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
        // Many elements are alike, and all rules are compared with each that isn't.
        let mut known = HashSet::new();
        let mut add = |this: Classes, place: rules::Place| {
            if known.insert((this, place)) {
                used.add(this, place);
            }
        };
        for (node, group) in &self.web.group {
            let contexts = self.cascade.contexts[node].iter();
            let around: HashSet<rules::Place> = contexts.map(|context| context.classes).collect();
            let views = group.iter().map(|view| &self.cascade.classes[view]);
            let views: HashSet<&Vec<Classes>> = views.collect();
            for (around, classes) in around
                .iter()
                .flat_map(|around| views.iter().map(move |classes| (around, classes)))
            {
                let mut place = *around;
                for (i, this) in classes.iter().enumerate() {
                    let inner = match (i, self.web.kind(*node)) {
                        (1, NodeKind::TextInput) => Classes::INPUT.with(Classes::TEXTAREA),
                        _ => Classes::NONE,
                    };
                    add(this.with(inner), place);
                    place = rules::Place {
                        parent: *this,
                        outer: place.parent,
                    };
                }
            }
        }
        // The page itself, which windows are in.
        add(Classes::COLUMN, rules::Place::default());
        for view in &self.web.boxed {
            for around in &self.web.parents[view] {
                add(AROUND, self.cascade.place_by_classes(*around));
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
            if i == self.web.form(id).content() {
                names_of.extend(self.empty(id).map(str::to_string));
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
            if let Target::Variable(name) = &mut value.target
                && name.is_empty()
            {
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
            around: self.web.boxed.contains(&id).then(|| {
                let names: Vec<String> = AROUND.needed(needed).names().collect();
                names.join(" ")
            }),
            toggles: toggles.collect(),
            values: sides_at_once(values.collect()),
            has_gradient: view.base.is_none() && self.settings[&view.node].has_helper,
            enter: played(PropId::Enter),
            exit: played(PropId::Exit),
            animate: played(PropId::Animate),
        }
    }

    /// What the runtime plays for a view, if it has no conditions around it.
    fn played(&self, view: ViewId, prop: PropId) -> Option<Played> {
        let style = &self.css.views[view].own.style;
        if says_when(style, prop) {
            return None;
        }
        let (_, value) = style.base.iter().find(|(p, _)| *p == prop)?;
        let constant = match value {
            StyleValue::Slot(slot) => return Some(Played::Slot(*slot)),
            StyleValue::Const(constant) => constant.clone(),
            StyleValue::Token(id) => self.css.read.themes.constant(*id)?,
        };
        if prop == PropId::Animate {
            return Some(Played::Script {
                text: super::motion::Motions::new(constant.expr(), None).script(),
                with_parent: false,
            });
        }
        let is_enter = prop == PropId::Enter;
        let usual = usual_motion(
            self.css,
            if is_enter {
                "motion.enter"
            } else {
                "motion.exit"
            },
        );
        let transition = Transition::new(constant.expr(), usual)?;
        let normal = &self.settings[&self.web.node(view)].normal;
        (!is_enter || !transition.is_animation()).then(|| Played::Script {
            text: transition.script(normal, self.css.options.can_mirror),
            with_parent: transition.with_parent,
        })
    }

    /// `asked` is what [`asked`] has found for all views.
    fn text(
        &self,
        used: &Used,
        defaults: &Defaults,
        names: &Names,
        asked: &BTreeSet<&str>,
    ) -> String {
        let is_readable = self.css.options.is_readable;
        let mut views = Writer::new(is_readable);
        self.write_views(&mut views, names);
        let views = views.finish();
        let frames = self.keyframes(names);
        // What the rules turned out to use.
        let has =
            |name: &str| asked.contains(name) || views.contains(name) || frames.contains(name);

        let mut out = Writer::new(is_readable);
        out.inside(&["@layer".into()]);
        let mut reset = self.reset(has("--flip"));
        if self.css.options.is_part {
            for_part(&mut reset, &has);
        }
        for rule in reset.iter().chain(&used.rules()) {
            if let Some(note) = rule.note.as_ref().filter(|note| !note.starts_with("@part")) {
                out.note(note);
            }
            out.rule(&rule.selector, &rule.decls);
        }
        let is_there =
            |names: &&(&[&str], &str)| names.0.iter().any(|name| self.css.elements.contains(*name));
        for (_, css) in FORCED.iter().filter(is_there) {
            out.inside(&["@layer".into(), "@media(forced-colors:active)".into()]);
            for rule in rules::parse(css) {
                out.rule(&rule.selector, &rule.decls);
            }
        }
        out.inside(&[]);
        self.write_tokens(&mut out, defaults, names, &has);
        let mut text = out.finish();
        text += &views;
        text += &frames;
        text
    }

    /// The rules for elements that there are. `flips` says that an icon is mirrored.
    fn reset(&self, flips: bool) -> Vec<rules::Rule> {
        let has = |name: &str| self.css.elements.contains(name);
        let has_kind = |kind| self.css.views.iter().any(|view| view.kind == kind);
        let has_field = has_kind(NodeKind::TextInput) || has("input") || has("textarea");
        let has_exit = self.css.views.iter().any(|view| {
            let style = &view.own.style;
            says_when(style, PropId::Exit)
                || style.base.iter().any(|(prop, _)| *prop == PropId::Exit)
        });
        let mut out = Vec::new();
        let mut is_wanted = true;
        for mut rule in rules::parse(RESET) {
            if let Some(part) = rule
                .note
                .as_ref()
                .and_then(|note| note.strip_prefix("@part "))
            {
                is_wanted = match part.split('.').next().unwrap_or_default() {
                    "always" => true,
                    "h1-h6" => ["h1", "h2", "h3", "h4", "h5", "h6"].into_iter().any(has),
                    "ul, ol" => has("ul") || has("ol"),
                    "a" => has("a"),
                    "button, input, textarea" => has("button") || has_field,
                    "input, textarea" => has_field,
                    "fieldset" => has("fieldset"),
                    "img, canvas, svg" => [NodeKind::Image, NodeKind::Canvas, NodeKind::Icon]
                        .into_iter()
                        .any(has_kind),
                    "popover, dialog" => has_kind(NodeKind::Layer) || has("carry"),
                    "exit" => has_exit,
                    "hidden text for assistive technology" => has("away"),
                    "press and drag" => has("drag"),
                    "carried views" => has("carry"),
                    other => {
                        debug_assert!(false, "reset.css has a part that isn't known here: {other}");
                        true
                    }
                };
            }
            if is_wanted {
                rule.note = None;
                if self.css.options.can_mirror && rule.selector == "body" {
                    let aligns = rule
                        .decls
                        .iter_mut()
                        .filter(|(name, _)| name == "text-align");
                    aligns.for_each(|(_, value)| *value = "var(--start,left)".into());
                }
                out.push(rule);
            }
        }
        let mut more = |css: &str, is_wanted: bool| {
            if is_wanted {
                out.extend(rules::parse(css));
            }
        };
        more(SPANS, has_kind(NodeKind::Span));
        more(ICON, has_kind(NodeKind::Icon));
        more(FLIPPED, flips);
        more(IMAGE, has_kind(NodeKind::Image));
        let is_there = |class| {
            self.css
                .views
                .indices()
                .any(|id| self.empty(id) == Some(class))
        };
        more(EMPTY, is_there("e"));
        more(EMPTY_PARTS, is_there("es"));
        more(EMPTY_PART, is_there("ep"));
        more(
            GRADIENT,
            self.settings.values().any(|setting| setting.has_helper),
        );
        more(
            EDGES,
            self.settings.values().any(|setting| setting.has_edges),
        );
        out
    }

    fn write_views(&self, out: &mut Writer, names: &Names) {
        let is_stacked: BTreeSet<usize> = {
            let above = self
                .css
                .views
                .iter_enumerated()
                .filter(|(_, view)| view.base.is_some());
            above.map(|(id, _)| self.entries.of[&id]).collect()
        };
        // Queries, selectors and declarations.
        let mut rules: Vec<(Vec<String>, Vec<String>, Vec<Decl>)> = Vec::new();
        let mut first_of: HashMap<Vec<Decl>, usize> = HashMap::new();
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
                    for query in &selector.containers {
                        let text = names.text(query, self.symbols, id);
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
            let all = others
                .iter()
                .filter_map(|(name, number)| match self.symbols.get(*number) {
                    Symbol::Token(texts, _) => Some((format!("--{name}"), texts[mode].clone())),
                    _ => None,
                });
            all.collect()
        };
        let named = |values: &[(String, String)]| -> Vec<(String, String)> {
            let texts = values.iter();
            texts
                .map(|(n, v)| (n.clone(), names.text(v, self.symbols, 0)))
                .collect()
        };
        let is_dark = |place: Place| themes.modes.iter().any(|m| m.place == place && m.is_dark);
        let (light, dark) = (!is_dark(Place::Page), is_dark(Place::Dark));
        let has_parts = themes.modes.iter().any(|mode| mode.place.is_part());
        let mut root = if themes.modes.is_empty() {
            Vec::new()
        } else {
            tokens(0)
        };
        let scheme = |dark: bool| {
            (
                "color-scheme".to_string(),
                if dark { "dark" } else { "light" }.to_string(),
            )
        };
        if themes.has_dark() && light && dark {
            root.push(("color-scheme".into(), "light dark".into()));
        } else if !light || has_parts && (is_dark(Place::Part) || is_dark(Place::PartInDark)) {
            root.push(scheme(!light));
        }
        if self.moves_sizes() || has("interpolate-size") {
            root.push(("interpolate-size".into(), "allow-keywords".into()));
        }
        let is_part = self.css.options.is_part;
        out.rule(self.css.options.root(), &root);
        // What the page says for more contrast comes before what is said in a part of it, which can be all of the page.
        let mut order: Vec<usize> = (0..themes.modes.len()).collect();
        order.sort_by_key(|i| {
            let mode = &themes.modes[*i];
            (mode.place.is_part(), mode.has_contrast)
        });
        for i in order {
            let mode = &themes.modes[i];
            if let Some(usual) = themes.without_contrast(mode) {
                self.write_contrast(out, mode, &tokens, [i, usual]);
                continue;
            }
            match mode.place {
                Place::Page => {}
                Place::Dark => {
                    let query = ["@media(prefers-color-scheme:dark)".to_string()];
                    let mut decls = tokens(i);
                    if !themes.sets_dark() && !is_part {
                        out.inside(&query);
                        out.rule(":root", &decls);
                        out.inside(&[]);
                        continue;
                    }
                    decls.push(scheme(mode.is_dark));
                    if !is_part {
                        out.inside(&query);
                        out.rule(":root:where(:not([data-dark=\"0\"]))", &decls);
                        out.inside(&[]);
                    }
                    out.rule("[data-dark=\"1\"]", &decls);
                    out.rule("[data-dark=\"0\"]", &[scheme(!light)]);
                }
                Place::Part => {
                    let mut decls = tokens(i);
                    decls.extend(named(&defaults.part));
                    decls.push(scheme(mode.is_dark));
                    out.rule(&themes.attribute(mode.part), &decls);
                }
                Place::PartInDark => {
                    let light = &themes.modes[i - 1];
                    let mut decls = others(&tokens, [i, i - 1]);
                    if light.is_dark != mode.is_dark {
                        decls.push(scheme(mode.is_dark));
                    }
                    self.write_in_dark(out, "", &themes.attribute(mode.part), &decls);
                }
            }
        }
        out.rule(self.css.options.window(), &named(&defaults.body));
        if self.css.options.can_mirror {
            // A token can be a side too, for what is another one in the dark.
            let is_token = |side: &str| {
                let mut all = (0..themes.modes.len()).flat_map(&tokens);
                all.any(|(_, text)| text.contains(side))
            };
            let used = SIDED.iter().filter(|(name, ..)| {
                let side = format!("var({name},");
                let is_known = has(&side) || is_token(&side) || *name == "--dir" && has("--flip");
                // The body has the side that lines begin on.
                is_known || *name == "--start"
            });
            let used: Vec<_> = used.collect();
            let decls = |of: &dyn Fn(&(&str, &str, &str)) -> String| -> Vec<Decl> {
                let decls = used.iter().map(|side| (side.0.to_string(), of(side)));
                decls.collect()
            };
            if !used.is_empty() {
                out.rule("[dir=rtl]", &decls(&|side| side.2.into()));
                out.rule("[dir=rtl] [dir=ltr]", &decls(&|side| side.1.into()));
            }
            if turns(self.css) {
                // What is inherited is a side already, so it has to be found out again.
                let is_given = has("--al:");
                for (way, side, align, last) in [
                    ("ltr", "left", "--al", "--ll"),
                    ("rtl", "right", "--ar", "--lr"),
                ] {
                    let mut decls = vec![match is_given {
                        true => ("text-align".into(), format!("var({align},{side})")),
                        false => ("text-align".into(), side.into()),
                    }];
                    if has("--ll:") {
                        decls.push(("text-align-last".into(), format!("var({last},auto)")));
                    }
                    out.rule(&format!("[dir={way}]"), &decls);
                }
            }
        }
        let animates = self.css.views.iter().any(|view| {
            let style = &view.own.style;
            let values = style
                .rules
                .iter()
                .flat_map(|rule| &rule.values)
                .chain(&style.base);
            values.into_iter().any(|(prop, _)| *prop == PropId::Animate)
        });
        if animates {
            out.inside(&["@media(prefers-reduced-motion:reduce)".into()]);
            out.rule(
                "*",
                &[("transition-property".into(), "opacity!important".into())],
            );
            out.inside(&[]);
        }
    }

    /// The tokens that are something else for people who want more contrast. `at` is the number of the mode, and that of the one in whose place it is.
    fn write_contrast(
        &self,
        out: &mut Writer,
        mode: &Mode,
        tokens: &dyn Fn(usize) -> Vec<(String, String)>,
        at: [usize; 2],
    ) {
        let themes = &self.css.read.themes;
        let mut decls = others(tokens, at);
        let light = match mode.place {
            Place::Dark => Some([themes.modes.len() / 2, 0]),
            Place::PartInDark => Some(at.map(|i| i - 1)),
            Place::Page | Place::Part => None,
        };
        if let Some(light) = light {
            // The light ones hold in the dark too, unless it says something itself.
            let light = others(tokens, light);
            for (name, text) in tokens(at[0]) {
                let is_in = |all: &[(String, String)]| all.iter().any(|(n, _)| *n == name);
                if is_in(&light) && !is_in(&decls) {
                    decls.push((name, text));
                }
            }
        }
        if decls.is_empty() {
            return;
        }
        let more = format!("@media{MORE_CONTRAST}");
        let (root, is_part) = (self.css.options.root(), self.css.options.is_part);
        match mode.place {
            Place::Page => {
                out.inside(&[more]);
                out.rule(root, &decls);
            }
            Place::Dark => {
                let dark = format!("{more} and (prefers-color-scheme:dark)");
                if !themes.sets_dark() && !is_part {
                    out.inside(&[dark]);
                    out.rule(root, &decls);
                } else {
                    // In a shadow root, the attribute is always there.
                    if !is_part {
                        out.inside(&[dark]);
                        out.rule(":root:where(:not([data-dark=\"0\"]))", &decls);
                    }
                    out.inside(&[more]);
                    out.rule("[data-dark=\"1\"]", &decls);
                }
            }
            Place::Part => {
                out.inside(&[more]);
                out.rule(&themes.attribute(mode.part), &decls);
            }
            Place::PartInDark => {
                let more = format!("{MORE_CONTRAST} and ");
                self.write_in_dark(out, &more, &themes.attribute(mode.part), &decls);
            }
        }
        out.inside(&[]);
    }

    /// What a part has when the page is dark. `more` is what else the media query asks.
    fn write_in_dark(&self, out: &mut Writer, more: &str, part: &str, decls: &[Decl]) {
        if decls.is_empty() {
            return;
        }
        let dark = format!("@media{more}(prefers-color-scheme:dark)");
        let (sets_dark, is_part) = (self.css.read.themes.sets_dark(), self.css.options.is_part);
        if !is_part {
            out.inside(&[dark]);
            match sets_dark {
                true => out.rule(
                    &format!(":root:where(:not([data-dark=\"0\"])) {part}"),
                    decls,
                ),
                false => out.rule(part, decls),
            }
        }
        if sets_dark || is_part {
            let more = more
                .strip_suffix(" and ")
                .map(|more| format!("@media{more}"));
            out.inside(more.as_slice());
            out.rule(&format!("[data-dark=\"1\"] {part}"), decls);
        }
        out.inside(&[]);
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
                    && Transition::new(constant.expr(), None)
                        .is_some_and(|t| t.collapse && t.is_animation())
            })
        };
        self.web.group.values().any(|group| {
            group.iter().any(|view| has(*view, PropId::Animate, false))
                && group
                    .iter()
                    .any(|view| has(*view, PropId::Width, true) || has(*view, PropId::Height, true))
                || group.iter().any(|view| collapses(*view))
        })
    }
}

/// The rules for the page as those for an `<m-body>`. What it would inherit from the page of others ends there, also the custom properties that `has` finds in the
/// sheet and that aren't always set. The element around the shadow root can be laid out by that page, whose rules win over those for `:host`.
fn for_part(reset: &mut Vec<rules::Rule>, has: &dyn Fn(&str) -> bool) {
    let decl = |name: &str, value: &str| (name.to_string(), value.to_string());
    // What is said about the page as a whole is said about this element.
    let page = reset.iter().position(|rule| rule.selector == "html");
    let page = page.map_or_else(Vec::new, |at| reset.remove(at).decls);
    for rule in reset.iter_mut().filter(|rule| rule.selector == "body") {
        rule.selector = "m-body".into();
        // The ring of a view at the edge would be cut off.
        rule.decls
            .retain(|(name, _)| !["overflow", "margin"].contains(&&**name));
        let own = std::mem::take(&mut rule.decls);
        rule.decls.push(decl("all", "initial"));
        let is_read =
            |name: &&&str| has(&format!("var(--{name},")) || has(&format!("var(--{name})"));
        let read = PROPERTIES.iter().filter(is_read);
        rule.decls
            .extend(read.map(|name| decl(&format!("--{name}"), "initial")));
        rule.decls
            .extend(page.iter().filter(|(name, _)| name != "height").cloned());
        rule.decls.extend(own);
    }
    let around = [
        (":host", decl("display", "block")),
        (":host([hidden])", decl("display", "none")),
    ];
    reset.extend(around.map(|(selector, decl)| rules::Rule {
        selector: selector.into(),
        decls: vec![decl],
        note: None,
    }));
}

/// Custom properties that are something else where the page runs from right to left: what they are from left to right, and then.
const SIDED: [(&str, &str, &str); 3] = [
    ("--dir", "1", "-1"),
    ("--start", "left", "right"),
    ("--end", "right", "left"),
];

/// Which of the custom properties of [`SIDED`] are in what the program sets or plays for a view, as `var(…,`, and `--flip` if it sets that.
fn asked(view: &ViewCss) -> Vec<&'static str> {
    let is_in = |name: &str| {
        let is_played = [&view.enter, &view.exit].into_iter().flatten();
        let is_played = is_played.into_iter().any(|played| match played {
            Played::Script { text, .. } => text.contains(name),
            // The runtime writes it.
            Played::Slot(_) => name == "var(--dir,",
        });
        is_played
            || view.values.iter().any(|value| {
                let is_written =
                    |leaf: &Leaf| matches!(leaf, Leaf::Text(text) if text.contains(name));
                let words = match &value.reading.format {
                    Format::Word(words) => *words,
                    _ => &[],
                };
                value.leaves.iter().any(is_written) || words.iter().any(|word| word.contains(name))
            })
    };
    let names = ["var(--dir,", "var(--start,", "var(--end,"];
    let mut out: Vec<&str> = names.into_iter().filter(|name| is_in(name)).collect();
    if view
        .values
        .iter()
        .any(|value| value.reading.format == Format::Flip)
    {
        out.push("--flip");
    }
    out
}

/// The values of a mode that aren't those of another one.
fn others(tokens: &dyn Fn(usize) -> Vec<Decl>, [now, before]: [usize; 2]) -> Vec<Decl> {
    let both = tokens(now).into_iter().zip(tokens(before));
    let others = both.filter(|(now, before)| now != before);
    others.map(|(now, _)| now).collect()
}

/// A space in front of a query that begins with a word.
fn spaced(query: &str) -> String {
    if query.starts_with('(') {
        query.into()
    } else {
        format!(" {query}")
    }
}

/// Whether a style has something for this property with a condition around it.
fn says_when(style: &Style, prop: PropId) -> bool {
    let mut values = style.rules.iter().flat_map(|rule| &rule.values);
    values.any(|(p, _)| *p == prop)
}
