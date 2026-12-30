//! Which element of HTML each view is, by the table "Elements" in `runtime/CSS.md`.

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_ir::intrinsics::normalized;
use mosaic_ir::style::{Events, Layer, Source, Style, StyleValue};
use mosaic_ir::{Const, Expr, ExprKind, FuncBody, Node, Program, View};

use crate::css::Meaning;

/// What a view says about itself, with everything that calls say about it.
pub(super) struct Facts {
    kind: NodeKind,
    events: Events,
    /// Its role, if that is always the same.
    pub role: Option<Role>,
    /// It can have others.
    role_changes: bool,
    level: Option<i64>,
    /// Only the running program knows its level.
    level_changes: bool,
    has_href: bool,
    /// The program computes the address, so it can be empty.
    href_changes: bool,
    /// The arrow keys go through what is in it.
    is_focus_group: bool,
    /// It can always have the focus.
    is_stop: bool,
    /// Pressing it always does something.
    clicks: bool,
    pub can_be_disabled: bool,
    is_modal: bool,
    is_multiline: bool,
    pub is_grip: bool,
    pub is_layer: bool,
    /// People can get to it with a key.
    pub takes_focus: bool,
    /// It can have the focus without `focusable` too.
    is_control: bool,
    pub has_exit: bool,
    takes_text: bool,
    can_be_empty: bool,
    is_labelled: bool,
    /// Assistive technology hears of it.
    pub says: bool,
    /// Presses are for it, or for something in it that a browser makes.
    pub hears: bool,
    is_live: bool,
}

/// What is in a view, whatever is between them.
pub(super) struct Inside {
    pub has_focus: bool,
    pub has_layer: bool,
    /// Assistive technology hears of something in it.
    pub says: bool,
    /// All that is directly in it are items of a list.
    pub is_list: bool,
}

/// The value of a property, if it is always the same and there is one.
pub(in crate::code) fn constant(style: &Style, prop: PropId) -> Option<&Expr> {
    let value = style.base.iter().find(|(p, _)| *p == prop)?;
    let is_changed = || {
        let mut rules = style.rules.iter().flat_map(|rule| &rule.values);
        rules.any(|(p, _)| *p == prop)
    };
    match &value.1 {
        StyleValue::Const(value) if !is_changed() => Some(bare(value.expr())),
        _ => None,
    }
}

/// Whether a style says anything about a property.
pub(in crate::code) fn has(style: &Style, prop: PropId) -> bool {
    let mut all = (style.rules.iter())
        .flat_map(|rule| &rule.values)
        .chain(&style.base);
    all.any(|(p, _)| *p == prop)
}

/// A value without what only its type is about.
pub(in crate::code) fn bare(mut e: &Expr) -> &Expr {
    while let ExprKind::Some(inner)
    | ExprKind::Convert(
        mosaic_ir::Conversion::Wrap | mosaic_ir::Conversion::Refine | mosaic_ir::Conversion::Retag,
        inner,
    ) = &e.kind
    {
        e = inner;
    }
    e
}

/// The number of a constant case.
pub(in crate::code) fn case(e: &Expr) -> Option<u32> {
    match &bare(e).kind {
        ExprKind::Variant(case, _) => Some(*case),
        ExprKind::Const(Const::Int(case)) => u32::try_from(*case).ok(),
        _ => None,
    }
}

pub(in crate::code) fn boolean(e: &Expr) -> Option<bool> {
    match &bare(e).kind {
        ExprKind::Const(Const::Bool(b)) => Some(*b),
        _ => None,
    }
}

pub(in crate::code) fn integer(e: &Expr) -> Option<i64> {
    match &bare(e).kind {
        ExprKind::Const(Const::Int(i)) => i64::try_from(*i).ok(),
        _ => None,
    }
}

pub(in crate::code) fn text(e: &Expr) -> Option<&'static str> {
    match &bare(e).kind {
        ExprKind::Const(Const::Str(text)) => Some(text.as_str()),
        ExprKind::None => Some(""),
        _ => None,
    }
}

/// Whether a text can be without letters at times.
fn can_be_empty(program: &Program, node: &Node, layer: &Layer<'_>, style: &Style) -> bool {
    let is_empty = |value: &StyleValue| match value {
        StyleValue::Const(value) => gives_nothing(program, value.expr()),
        StyleValue::Token(_) => true,
        StyleValue::Slot(index) => {
            let slot = layer.slots.iter().find(|slot| slot.index == *index);
            slot.is_none_or(|slot| match slot.source {
                Source::Code { expr, .. } => gives_nothing(program, expr),
                Source::SelfWidth(_) => true,
            })
        }
    };
    let mut given = style
        .base
        .iter()
        .chain(style.rules.iter().flat_map(|rule| &rule.values));
    if has(style, PropId::Text) {
        return given.any(|(prop, value)| *prop == PropId::Text && is_empty(value));
    }
    // Parts are elements, but those in an `if` or a `for` can be missing.
    !node
        .children
        .iter()
        .any(|view| matches!(view, View::Node(_)))
}

/// Whether a string can be empty, as far as its code tells.
fn gives_nothing(program: &Program, e: &Expr) -> bool {
    match &bare(e).kind {
        ExprKind::Const(Const::Str(text)) => text.as_str().is_empty(),
        ExprKind::Concat(parts) => parts.iter().all(|part| gives_nothing(program, part)),
        ExprKind::If(_, a, Some(b)) => gives_nothing(program, a) || gives_nothing(program, b),
        ExprKind::Call(id, ..) => match &program.funcs[*id].body {
            FuncBody::Intrinsic(name) => !matches!(
                normalized(name.as_str()).as_str(),
                "int.text" | "int64.text" | "float.text" | "float.fixed"
            ),
            _ => true,
        },
        _ => true,
    }
}

/// What a view has wherever its component is used, and not only where a call adds it.
#[derive(Clone, Copy)]
pub(in crate::code) struct Sure {
    pub role: bool,
    pub click: bool,
    pub focusable: bool,
}

impl Facts {
    pub fn new(
        program: &Program,
        node: &Node,
        layer: &Layer<'_>,
        style: &Style,
        calls: &[(&Layer<'_>, &Style)],
        sure: Sure,
    ) -> Self {
        let mut events = layer.events;
        for (layer, _) in calls {
            layer.events.iter().for_each(|event| events.insert(event));
        }
        let styles = || std::iter::once(style).chain(calls.iter().map(|(_, style)| *style));
        let is_set = |prop| {
            styles().any(|style| {
                has(style, prop) && constant(style, prop).is_none_or(|e| boolean(e) != Some(false))
            })
        };
        let given = styles().filter(|style| has(style, PropId::Role)).count();
        let role = if given == 1 {
            let mut found = styles().filter_map(|style| constant(style, PropId::Role));
            found
                .next()
                .and_then(case)
                .and_then(|case| Role::from_u8(case as u8))
        } else {
            None
        };
        let role_changes = given > 0 && (role.is_none() || !sure.role);
        let level = styles().find_map(|style| constant(style, PropId::Level));
        let level = level.and_then(integer);
        let has_href = styles().any(|style| {
            has(style, PropId::Href)
                && constant(style, PropId::Href).is_none_or(|e| text(e) != Some(""))
        });
        let href_changes = styles()
            .any(|style| has(style, PropId::Href) && constant(style, PropId::Href).is_none());
        let takes_text = node.kind == NodeKind::TextInput;
        let is_focusable = is_set(PropId::Focusable);
        let takes_focus = takes_text || is_focusable || has_href || events.contains(EventId::Click);
        let is_labelled = styles().any(|style| {
            has(style, PropId::Label)
                && constant(style, PropId::Label).is_none_or(|e| text(e) != Some(""))
        });
        Self {
            kind: node.kind,
            role: role.filter(|role| *role != Role::None && !role_changes),
            role_changes,
            level,
            level_changes: level.is_none() && styles().any(|style| has(style, PropId::Level)),
            has_href,
            href_changes,
            is_focus_group: styles().any(|style| {
                has(style, PropId::FocusGroup)
                    && constant(style, PropId::FocusGroup)
                        .is_none_or(|e| !matches!(e.kind, ExprKind::None))
            }),
            is_stop: is_focusable && sure.focusable,
            clicks: sure.click,
            can_be_disabled: is_set(PropId::Disabled),
            is_modal: is_set(PropId::Modal),
            is_multiline: is_set(PropId::Multiline),
            is_grip: is_set(PropId::Grip),
            is_layer: node.kind == NodeKind::Layer && !is_set(PropId::HoverOnly),
            takes_focus,
            is_control: takes_text || has_href || events.contains(EventId::Click),
            is_labelled,
            hears: takes_focus
                || node.kind == NodeKind::Scroll
                || [EventId::Hover, EventId::Wheel]
                    .iter()
                    .any(|event| events.contains(*event)),
            says: is_labelled || given > 0 || takes_focus || node.kind == NodeKind::Text,
            has_exit: !super::space::is_boxless(node.kind)
                && styles().any(|style| has(style, PropId::Exit) || has(style, PropId::Animate)),
            takes_text,
            can_be_empty: node.kind == NodeKind::Text && can_be_empty(program, node, layer, style),
            is_live: is_set(PropId::Live),
            events,
        }
    }

    pub fn is_pressed(&self) -> bool {
        use EventId as E;
        [
            E::Click,
            E::DoubleClick,
            E::LongPress,
            E::ContextMenu,
            E::Drag,
            E::PointerDown,
            E::PointerMove,
        ]
        .iter()
        .any(|event| self.events.contains(*event))
    }
}

/// The element of a view.
#[derive(Clone, Copy, Debug, Default)]
pub(in crate::code) struct Element {
    /// The name of the outermost one, or `""` for what the form of the view says.
    pub tag: &'static str,
    /// What `<div>` is called in it.
    plain: &'static str,
    /// The value of `role` in the HTML.
    pub role: Option<&'static str>,
    /// `aria-level`
    pub level: Option<i64>,
    /// It has `tabindex=0`, because it wouldn't take the focus by itself.
    pub is_stop: bool,
    /// It is a link without an `<a>`, and can have the focus only while it leads somewhere.
    pub stops_as_link: bool,
    /// Something in the program lets it have the focus. Others don't get it, whatever their `tab_index` says.
    takes_focus: bool,
    /// It can have the focus without `focusable` too, so `false` only leaves it out for Tab.
    is_control: bool,
    /// The program sets the role.
    pub sets_role: bool,
    /// As a table, it is one to use, which ARIA calls a grid. Screen readers leave the arrow keys to the program there.
    is_grid: bool,
    /// Only some calls of its component give it a handler for clicks, and those make it a button.
    pub sets_click: bool,
    /// `disabled` is an attribute.
    pub has_disabled: bool,
    pub is_multiline: bool,
    pub can_be_item: bool,
    pub disabled_around: bool,
    pub focus_inside: bool,
    pub has_leaving: bool,
    /// It is a text that has no letters at times, and is a line high all the same.
    pub can_be_empty: bool,
    /// Keys pick up something here: 1, or 2 if it only has the focus for that.
    pub picks: u8,
    /// It is in a pin and hears presses, which go through all others there.
    pub hears: bool,
    /// What is in it is read by itself, whatever name it has.
    is_read_apart: bool,
    /// It is an `Image` whose picture can move.
    pub is_live: bool,
    is_pressed: bool,
}

/// The value of the attribute `role`, or nothing.
pub(in crate::code) const fn aria(role: Role) -> &'static str {
    match role {
        Role::None | Role::Text => "",
        Role::Image => "img",
        Role::TextField => "textbox",
        Role::SearchField => "searchbox",
        Role::RadioGroup => "radiogroup",
        Role::Stepper => "spinbutton",
        Role::Progress => "progressbar",
        Role::ComboBox => "combobox",
        Role::ListBox => "listbox",
        Role::ListItem => "listitem",
        Role::TreeItem => "treeitem",
        Role::TableRow => "row",
        Role::ColumnHeader => "columnheader",
        Role::TabList => "tablist",
        Role::TabPanel => "tabpanel",
        Role::MenuBar => "menubar",
        Role::MenuItem => "menuitem",
        Role::AlertDialog => "alertdialog",
        Role::Footer => "contentinfo",
        Role::Aside => "complementary",
        other => other.name(),
    }
}

/// [`aria`] for a view in which the arrow keys go from one thing to the next, or for another.
const fn word(role: Role, is_grid: bool) -> &'static str {
    match role {
        Role::Table if is_grid => "grid",
        other => aria(other),
    }
}

impl Element {
    /// The values of `role` for all roles, by number, for those that the program computes.
    pub fn role_words(&self) -> Vec<&'static str> {
        let words = Role::ALL.iter().map(|role| word(*role, self.is_grid));
        words.collect()
    }

    /// The role of a view that has a name and none of its own, because ARIA forbids a name for a plain element. That of a text stands for its words, as it does for
    /// a picture.
    pub fn role_with_name(&self, kind: NodeKind) -> Option<&'static str> {
        use NodeKind as K;
        let has_own = self.role.is_some() || self.sets_role || self.sets_click;
        match kind {
            _ if has_own || !matches!(self.tag, "" | "div") => None,
            K::Text if !self.is_read_apart => Some("img"),
            K::Span | K::TextInput | K::Image | K::Icon => None,
            K::Canvas | K::Platform | K::SceneView => None,
            _ => Some("group"),
        }
    }

    /// Whether it can ever have the focus.
    pub fn can_have_focus(&self) -> bool {
        self.takes_focus || self.is_stop || matches!(self.tag, "a" | "button")
    }

    /// Whether it still can when `focusable` is `false`.
    pub fn has_own_focus(&self) -> bool {
        self.is_control || self.picks > 0 || matches!(self.tag, "a" | "button")
    }

    pub(super) fn new(facts: &Facts, inside: &Inside) -> Self {
        use Role as R;
        let has_click = facts.clicks;
        let role = facts.role;
        let mut out = Self {
            plain: "div",
            is_pressed: facts.is_pressed(),
            takes_focus: facts.takes_focus,
            is_control: facts.is_control,
            can_be_empty: facts.can_be_empty,
            is_multiline: facts.is_multiline,
            sets_role: facts.role_changes,
            is_grid: facts.is_focus_group,
            sets_click: facts.events.contains(EventId::Click) && !has_click,
            is_read_apart: facts.is_live || inside.has_focus,
            ..Self::default()
        };
        let is_grid = facts.is_focus_group;
        let known = |role: Role| Some(word(role, is_grid)).filter(|word| !word.is_empty());
        let other_stop = has_click || facts.is_stop;
        if matches!(
            facts.kind,
            NodeKind::TextInput | NodeKind::Canvas | NodeKind::Custom | NodeKind::Platform
        ) || matches!(facts.kind, NodeKind::Image | NodeKind::Icon)
            && !facts.has_href
            && !has_click
        {
            out.role = role
                .and_then(known)
                .filter(|_| !facts.takes_text || role != Some(R::TextField));
            out.is_stop = other_stop && !facts.takes_text;
            // Chromium tells assistive technology of a picture without a name.
            if facts.kind == NodeKind::Canvas && role.is_none() && !out.sets_role && !out.is_stop {
                out.role = Some("none");
            }
            return out;
        }
        if super::space::is_in_space(facts.kind) {
            // What is labelled is a picture, or a group if something in it says what it is.
            let word = if inside.says { "group" } else { "img" };
            let own = if facts.clicks { "button" } else { word };
            out.role = match role {
                Some(role) => known(role),
                None => (facts.clicks || facts.is_labelled).then_some(own),
            };
            out.is_stop = other_stop;
            return out;
        }
        if facts.kind == NodeKind::Layer {
            out.tag = if facts.is_modal { "dialog" } else { "div" };
            // Also `dialog` is said, so that a test knows it from one that the program doesn't call that.
            out.role = role.and_then(known);
            out.is_stop = other_stop;
            return out;
        }
        if facts.has_href {
            if inside.has_focus {
                out.role = Some("link");
                out.stops_as_link = facts.href_changes && !other_stop;
                out.is_stop = !out.stops_as_link;
            } else {
                // Without an address it is none of the browser's links, but whatever else its role says.
                out.is_stop = facts.role_changes && other_stop;
                out.tag = "a";
                out.plain = "span";
                out.role = role.filter(|role| *role != R::Link).and_then(known);
            }
            return out;
        }
        let is_control = matches!(
            role,
            Some(
                R::Checkbox
                    | R::Switch
                    | R::Radio
                    | R::Tab
                    | R::Option
                    | R::MenuItem
                    | R::ComboBox
                    | R::TreeItem
            )
        );
        let is_button = !facts.role_changes
            && (role == Some(R::Button) || has_click && (role.is_none() || is_control));
        if is_button {
            let word = role.filter(|role| *role != R::Button).and_then(known);
            if inside.has_focus || inside.has_layer || facts.kind == NodeKind::Span {
                out.role = Some(word.unwrap_or("button"));
                out.is_stop = other_stop;
            } else {
                out.tag = "button";
                out.plain = "span";
                out.role = word;
                out.has_disabled = true;
            }
            return out;
        }
        out.is_stop = other_stop;
        out.role = role.and_then(known);
        if facts.role_changes && has_click && facts.role.is_none() {
            out.role = Some("button");
        }
        let is_text = facts.kind == NodeKind::Text;
        match role {
            // An element can't get another level later.
            Some(R::Heading) if facts.level_changes => {}
            Some(R::Heading) => match facts.level.unwrap_or(2) {
                level @ 1..=6 => {
                    out.tag = ["h1", "h2", "h3", "h4", "h5", "h6"][level as usize - 1];
                    out.plain = "span";
                    out.role = None;
                }
                level => out.level = Some(level),
            },
            None if is_text && facts.level.is_some_and(|level| (1..=6).contains(&level)) => {
                let level = facts.level.unwrap_or(2);
                out.tag = ["h1", "h2", "h3", "h4", "h5", "h6"][level as usize - 1];
            }
            // Without bullets, Safari takes a `<ul>` for a list only if its role says so too.
            Some(R::List) if inside.is_list && !is_text => out.tag = "ul",
            Some(R::ListItem) => out.can_be_item = true,
            Some(R::Main) => (out.tag, out.role) = ("main", None),
            Some(R::Navigation) => (out.tag, out.role) = ("nav", None),
            Some(R::Aside) => (out.tag, out.role) = ("aside", None),
            Some(R::Article) => (out.tag, out.role) = ("article", None),
            Some(R::Region) => (out.tag, out.role) = ("section", None),
            Some(R::Search) => (out.tag, out.role) = ("search", None),
            _ => {}
        }
        if facts.can_be_disabled && inside.has_focus && out.tag.is_empty() && !is_text {
            out.tag = "fieldset";
            out.has_disabled = true;
        }
        out
    }

    /// It is in a list, and nowhere else.
    pub fn make_item(&mut self) {
        (self.tag, self.role, self.can_be_item) = ("li", None, false);
    }

    /// Whether HTML has only text in it.
    pub fn is_phrasing(&self) -> bool {
        matches!(
            self.tag,
            "button" | "a" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        )
    }

    /// It is in a button, a link or a heading.
    pub fn make_phrasing(&mut self) {
        self.plain = "span";
        if matches!(
            self.tag,
            "main" | "nav" | "aside" | "article" | "section" | "search" | "ul" | "li" | "fieldset"
        ) {
            // Their meaning doesn't count inside of a control.
            self.tag = "";
            self.has_disabled = false;
        }
    }

    /// The names of the elements that the form of a view has.
    pub fn names_in(&self, kind: NodeKind, form: crate::css::Form) -> Vec<&'static str> {
        let mut names = form.elements(kind).to_vec();
        for name in &mut names {
            match *name {
                "div" => *name = self.plain,
                "p" if self.plain == "span" => *name = "span",
                "input" if self.is_multiline => *name = "textarea",
                _ => {}
            }
        }
        if self.is_live && names == ["img"] {
            names[0] = "canvas";
        }
        if !self.tag.is_empty() {
            names[0] = self.tag;
        }
        names
    }

    /// All names that the elements of a view may have.
    pub fn names(&self, node: &Node) -> Vec<&'static str> {
        let mut names = self.names_in(node.kind, crate::css::Form::One);
        names.push(self.plain);
        match node.kind {
            NodeKind::TextInput => names.push(if self.is_multiline {
                "textarea"
            } else {
                "input"
            }),
            NodeKind::Image if self.is_live => names.extend(["img", "canvas"]),
            NodeKind::Image => names.push("img"),
            NodeKind::Icon => names.push("svg"),
            NodeKind::Canvas => names.push("canvas"),
            _ => {}
        }
        names
    }

    /// What the HTML says about the state of the view.
    pub fn meaning(&self, node: &Node) -> Meaning {
        let is_button = self.tag == "button" && self.role.is_none();
        Meaning {
            has_disabled: self.has_disabled,
            disabled_around: self.disabled_around,
            focus_inside: self.focus_inside || node.kind == NodeKind::TextInput,
            is_pressed: self.is_pressed && self.tag != "button",
            has_theme: has_theme(node),
            has_leaving: self.has_leaving,
            is_live: self.is_live,
            checked: if is_button {
                "[aria-pressed=true]"
            } else {
                "[aria-checked=true]"
            },
            selected: self.selected(),
        }
    }

    /// How the element says that it is selected.
    pub fn selected(&self) -> &'static str {
        if self.tag == "a" {
            "[aria-current=page]"
        } else if has_selected(self.role) {
            "[aria-selected=true]"
        } else {
            "[aria-current=true]"
        }
    }
}

/// Whether `aria-selected` means something for this role.
fn has_selected(role: Option<&str>) -> bool {
    matches!(
        role,
        Some("option" | "tab" | "row" | "gridcell" | "columnheader" | "treeitem")
    )
}

/// Whether a view has the argument `theme`.
pub(in crate::code) fn has_theme(node: &Node) -> bool {
    node.attrs.iter().any(|attr| attr.prop.name() == "theme")
}
