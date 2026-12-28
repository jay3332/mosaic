//! A program on a page: which elements there are, what the styles come to in a state, and what the script of the page has to do for it. This is a very small
//! part of what a generator does, written so that the style sheet can be tested without one.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use mosaic_abi::{Interaction, NodeKind, PropId};
use mosaic_base::IndexVec;
use mosaic_ir::builder::color;
use mosaic_ir::style::{
    Cond, Constant, Slot, Source, Style, StyleRule, StyleValue, Styles, Widths,
};
use mosaic_ir::{
    CellId, CompId, CompUse, Const, Expr, ExprKind, Node, Program, Sides, ThemeId, TokenId, Ty,
    View,
};
use mosaic_js::css::{Count, Css, Leaf, Meaning, Sheet, Static, Target, ViewCss, ViewId, What};

use super::program::{Made, number};

/// One of the styles of an element.
#[derive(Clone)]
pub struct Worn<'p> {
    pub view: ViewId,
    /// The instance whose cells the values are computed from.
    pub instance: usize,
    pub style: Style,
    pub slots: Vec<Slot<'p>>,
}

/// An element that stands for a view.
pub struct Shown<'p> {
    pub node: &'p Node,
    /// The weakest first.
    pub worn: Vec<Worn<'p>>,
    /// The instance that the node is written in.
    pub instance: usize,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// An instance of a component.
pub struct Instance {
    pub comp: CompId,
    /// The element of its root.
    pub root: usize,
}

/// Everything on the page.
pub struct Page<'p> {
    pub made: &'p Made,
    /// In document order.
    pub shown: Vec<Shown<'p>>,
    pub instances: Vec<Instance>,
}

/// Which view a node or a call became, by its address.
type Known = HashMap<usize, (ViewId, Style)>;

/// Gives all views to `css`.
pub struct Views<'p> {
    made: &'p Made,
    styles: Styles,
    known: Known,
    roots: HashMap<CompId, ViewId>,
}

fn address<T>(at: &T) -> usize {
    std::ptr::from_ref(at) as usize
}

impl<'p> Views<'p> {
    pub fn new(made: &'p Made) -> Self {
        Self {
            made,
            styles: Styles::for_queries(&made.program),
            known: HashMap::new(),
            roots: HashMap::new(),
        }
    }

    /// Adds a component, once, and gives the view of its root.
    pub fn component(&mut self, css: &mut Css<'p>, comp: CompId) -> ViewId {
        if let Some(id) = self.roots.get(&comp) {
            return *id;
        }
        let made = self.made;
        let id = self.add(css, comp, &made.program.comps[comp].blocks.raw[0].views[0]);
        css.root(comp, id);
        self.roots.insert(comp, id);
        id
    }

    fn add(&mut self, css: &mut Css<'p>, comp: CompId, view: &'p View) -> ViewId {
        let program = &self.made.program;
        match view {
            View::Node(node) => {
                let layer = self.styles.node(program, node).expect("few slots");
                let style = self.styles[layer.style].clone();
                let name = format!("{:?}{}", node.kind, number(node));
                let id = css.view(
                    node.kind,
                    (&style, &layer.slots),
                    Some(comp),
                    self.meaning(node),
                    &name,
                );
                self.known.insert(address(&**node), (id, style));
                for child in &node.children {
                    let child = self.add(css, comp, child);
                    css.put(id, child, Count::One);
                }
                id
            }
            View::Comp(usage) => {
                let root = self.component(css, usage.comp);
                let Some(layer) = self.styles.outer(program, usage).expect("few slots") else {
                    return root;
                };
                let style = self.styles[layer.style].clone();
                let node = root_node(program, usage);
                let name = format!("Call{}", number(node));
                let id = css.call(
                    root,
                    (&style, &layer.slots),
                    Some(comp),
                    self.meaning(node),
                    &name,
                );
                css.root(usage.comp, id);
                self.known.insert(address(&**usage), (id, style));
                id
            }
            _ => unreachable!("only nodes and calls are made"),
        }
    }

    fn meaning(&self, node: &Node) -> Meaning {
        Meaning {
            disabled_around: true,
            has_theme: self.made.nights.contains(&number(node)),
            takes_drops: takes_drops(node),
            focus_inside: node
                .children
                .iter()
                .any(|view| can_focus(&self.made.program, view)),
            ..Meaning::default()
        }
    }

    /// Makes an element for each view.
    pub fn page(&mut self) -> Page<'p> {
        let mut page = Page {
            made: self.made,
            shown: Vec::new(),
            instances: Vec::new(),
        };
        self.instance(&mut page, self.made.main, None);
        page
    }

    fn instance(&mut self, page: &mut Page<'p>, comp: CompId, parent: Option<usize>) -> usize {
        let id = page.instances.len();
        page.instances.push(Instance {
            comp,
            root: page.shown.len(),
        });
        let program = &self.made.program;
        self.show(
            page,
            &program.comps[comp].blocks.raw[0].views[0],
            id,
            parent,
        )
    }

    fn show(
        &mut self,
        page: &mut Page<'p>,
        view: &'p View,
        instance: usize,
        parent: Option<usize>,
    ) -> usize {
        let program = &self.made.program;
        match view {
            View::Node(node) => {
                let layer = self.styles.node(program, node).expect("few slots");
                let (view, style) = self.known[&address(&**node)].clone();
                let id = page.shown.len();
                page.shown.push(Shown {
                    node,
                    worn: vec![Worn {
                        view,
                        instance,
                        style,
                        slots: layer.slots,
                    }],
                    instance,
                    parent,
                    children: Vec::new(),
                });
                for child in &node.children {
                    let child = self.show(page, child, instance, Some(id));
                    page.shown[id].children.push(child);
                }
                id
            }
            View::Comp(usage) => {
                let id = self.instance(page, usage.comp, parent);
                if let Some(layer) = self.styles.outer(program, usage).expect("few slots") {
                    let (view, style) = self.known[&address(&**usage)].clone();
                    page.shown[id].worn.push(Worn {
                        view,
                        instance,
                        style,
                        slots: layer.slots,
                    });
                }
                id
            }
            _ => unreachable!("only nodes and calls are made"),
        }
    }
}

fn root_node<'p>(program: &'p Program, usage: &CompUse) -> &'p Node {
    match &program.comps[usage.comp].blocks.raw[0].views[0] {
        View::Node(node) => node,
        View::Comp(usage) => root_node(program, usage),
        _ => unreachable!("only nodes and calls are made"),
    }
}

/// Something can be dropped on some of the views.
pub fn takes_drops(node: &Node) -> bool {
    number(node).is_multiple_of(5)
}

fn has_attr(node: &Node, prop: PropId) -> bool {
    node.attrs.iter().any(|attr| attr.prop == prop)
}

/// Whether something in a view can have the focus.
fn can_focus(program: &Program, view: &View) -> bool {
    match view {
        View::Node(node) => {
            node.kind == NodeKind::TextInput
                || has_attr(node, PropId::Focusable)
                || node.children.iter().any(|view| can_focus(program, view))
        }
        View::Comp(usage) => can_focus(program, &program.comps[usage.comp].blocks.raw[0].views[0]),
        _ => false,
    }
}

/// What is so while the page is looked at.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub window: f32,
    pub is_dark: bool,
    pub less_motion: bool,
    /// The cells of each instance.
    pub cells: Vec<HashMap<CellId, Expr>>,
    /// What the browser says about each element. Only `Hovered`, `Pressed`, `Focused` and `FocusVisible`.
    pub facts: Vec<HashSet<Interaction>>,
    /// The width of each element.
    pub widths: Vec<f32>,
}

impl<'p> Page<'p> {
    /// The value of an expression, and which of its ends that is.
    fn evaluate(&self, e: &Expr, cells: &HashMap<CellId, Expr>, theme: ThemeId) -> (Expr, usize) {
        match &e.kind {
            ExprKind::If(cond, then, Some(or_else)) => {
                let (cond, _) = self.evaluate(cond, cells, theme);
                if matches!(cond.kind, ExprKind::Const(Const::Bool(true))) {
                    return self.evaluate(then, cells, theme);
                }
                let (value, end) = self.evaluate(or_else, cells, theme);
                (value, end + 1)
            }
            ExprKind::Some(inner) => self.evaluate(inner, cells, theme),
            ExprKind::Cell(id) => (cells[id].clone(), 0),
            ExprKind::Token(id) => (self.token(*id, theme), 0),
            _ => (e.clone(), 0),
        }
    }

    fn token(&self, id: TokenId, theme: ThemeId) -> Expr {
        self.made.program.themes[theme].values[id].clone()
    }

    /// The theme of an element.
    pub fn theme(&self, mut id: usize, state: &State) -> ThemeId {
        loop {
            if self.made.nights.contains(&number(self.shown[id].node)) {
                return ThemeId(2);
            }
            let Some(parent) = self.shown[id].parent else {
                return ThemeId(u32::from(state.is_dark));
            };
            id = parent;
        }
    }

    /// Whether an attribute with a flag in it is on.
    pub fn flag(&self, id: usize, prop: PropId, state: &State) -> bool {
        let shown = &self.shown[id];
        shown.node.attrs.iter().any(|attr| {
            let cells = &state.cells[shown.instance];
            attr.prop == prop
                && matches!(
                    self.evaluate(&attr.value.expr, cells, ThemeId(0)).0.kind,
                    ExprKind::Const(Const::Bool(true))
                )
        })
    }

    fn slot(&self, id: usize, worn: &Worn<'p>, index: u8, state: &State) -> (Expr, usize) {
        let slot = worn
            .slots
            .iter()
            .find(|slot| slot.index == index)
            .expect("a slot");
        let Source::Code { expr, .. } = slot.source else {
            unreachable!("widths are asked for by conditions only");
        };
        self.evaluate(expr, &state.cells[worn.instance], self.theme(id, state))
    }

    fn holds(&self, id: usize, worn: &Worn<'p>, cond: &Cond, state: &State) -> bool {
        let width = || state.widths[self.instances[worn.instance].root];
        match cond {
            Cond::Interaction(Interaction::Disabled) => {
                let mut at = Some(id);
                while let Some(i) = at {
                    if self.flag(i, PropId::Disabled, state) {
                        return true;
                    }
                    at = self.shown[i].parent;
                }
                false
            }
            Cond::Interaction(Interaction::Selected) => self.flag(id, PropId::Selected, state),
            Cond::Interaction(Interaction::Checked) => self.flag(id, PropId::Checked, state),
            Cond::Interaction(what) => state.facts[id].contains(what),
            Cond::Dark => self.theme(id, state) != ThemeId(0),
            Cond::ReducedMotion => state.less_motion,
            // The browser of the tests has a mouse.
            Cond::CanHover => true,
            Cond::WindowWidth(range) => range.contains(state.window),
            Cond::SelfWidth(range) => range.contains(width()),
            Cond::Slot(index) => {
                let slot = |slot: &&Slot<'_>| slot.index == *index || slot.some == Some(*index);
                let slot = worn.slots.iter().find(slot).expect("a slot");
                if let Source::SelfWidth(range) = slot.source {
                    return range.contains(width());
                }
                let (value, _) = self.slot(id, worn, slot.index, state);
                match slot.some {
                    Some(some) if some == *index => !matches!(value.kind, ExprKind::None),
                    _ => matches!(value.kind, ExprKind::Const(Const::Bool(true))),
                }
            }
            Cond::Not(cond) => !self.holds(id, worn, cond, state),
            Cond::All(all) => all.iter().all(|cond| self.holds(id, worn, cond, state)),
            Cond::Any(any) => any.iter().any(|cond| self.holds(id, worn, cond, state)),
        }
    }

    /// The values that an element has in a state, by chapter 10 of the specification: later rules win over earlier ones, and a call over what it calls.
    pub fn resolved(&self, id: usize, state: &State) -> Style {
        let mut values: HashMap<PropId, Expr> = HashMap::new();
        for worn in &self.shown[id].worn {
            let mut add = |(prop, value): &(PropId, StyleValue)| {
                let value = match value {
                    StyleValue::Const(constant) => constant.expr().clone(),
                    StyleValue::Token(token) => self.token(*token, self.theme(id, state)),
                    StyleValue::Slot(slot) => self.slot(id, worn, *slot, state).0,
                };
                if !matches!(value.kind, ExprKind::None) {
                    values.insert(*prop, value);
                }
            };
            worn.style.base.iter().for_each(&mut add);
            for rule in &worn.style.rules {
                if self.holds(id, worn, &rule.cond, state) {
                    rule.values.iter().for_each(&mut add);
                }
            }
        }
        let mut base: Vec<(PropId, StyleValue)> = values
            .into_iter()
            .map(|(prop, e)| {
                (
                    prop,
                    StyleValue::Const(Constant::new(&e).expect("a constant")),
                )
            })
            .collect();
        base.sort_by_key(|(prop, _)| *prop);
        Style {
            base,
            rules: Vec::new(),
        }
    }

    /// The page in one state, as something that never changes.
    pub fn frozen(&self, id: usize, state: &State) -> Static {
        let shown = &self.shown[id];
        let mut style = self.resolved(id, state);
        // Only what can change has a motion, so there is something that would, in a window without a width.
        if style.base.iter().any(|(prop, _)| *prop == PropId::Animate) {
            let clear = Constant::new(&color(0)).expect("a constant");
            style.rules.push(StyleRule {
                cond: Cond::WindowWidth(Widths::new(None, Some(1.0))),
                values: vec![(PropId::Color, StyleValue::Const(clear))],
            });
        }
        Static {
            kind: shown.node.kind,
            style,
            attributes: self.attributes(id),
            content: content(shown.node.kind).into(),
            children: shown
                .children
                .iter()
                .map(|child| self.frozen(*child, state))
                .collect(),
            uses_size: self.uses_size(id),
        }
    }

    /// Which of its own sizes a component uses that has this view as its root.
    fn uses_size(&self, id: usize) -> Sides {
        let mut sides = Sides::default();
        for instance in self.instances.iter().filter(|instance| instance.root == id) {
            let uses = self.made.program.comps[instance.comp].uses_size;
            let uses = uses.unwrap_or_default();
            sides.width |= uses.width;
            sides.height |= uses.height;
        }
        sides
    }

    fn attributes(&self, id: usize) -> String {
        let node = self.shown[id].node;
        let mut out = format!("data-v={id} data-k={}", node.kind.name());
        if has_attr(node, PropId::Focusable) && node.kind != NodeKind::TextInput {
            out += " tabindex=0";
        }
        if node.kind == NodeKind::Layer {
            out += " popover=manual";
        }
        out
    }

    /// The HTML of an element with everything in it.
    pub fn html(&self, id: usize, sheet: &Sheet, out: &mut String) {
        let shown = &self.shown[id];
        let all: Vec<&ViewCss> = shown
            .worn
            .iter()
            .map(|worn| &sheet.views[worn.view])
            .collect();
        // The one that a call makes knows where the view is.
        let around = shown
            .worn
            .last()
            .and_then(|worn| sheet.views[worn.view].around.as_ref());
        if let Some(classes) = around {
            let _ = write!(out, "<div class=\"{classes}\">");
        }
        let names = all[0].form.elements(shown.node.kind);
        let content = content(shown.node.kind);
        let last = names.len() - 1;
        let is_empty = matches!(names[last], "img" | "svg" | "canvas" | "input");
        for (i, name) in names.iter().enumerate() {
            let classes = all.iter().filter_map(|view| view.classes.get(i));
            let classes: Vec<&str> = classes
                .map(String::as_str)
                .filter(|c| !c.is_empty())
                .collect();
            let _ = write!(out, "<{name} class=\"{}\"", classes.join(" "));
            if i == 0 {
                let _ = write!(out, " {}", self.attributes(id));
                if self.made.nights.contains(&number(shown.node)) {
                    out.push_str(" data-theme=Night");
                }
            }
            if i == last && is_empty {
                let _ = write!(out, " {content}");
            }
            out.push('>');
            if i == 0 && all[0].has_gradient {
                out.push_str("<i class=g></i>");
            }
        }
        if !is_empty {
            out.push_str(content);
        }
        for child in &shown.children {
            self.html(*child, sheet, out);
        }
        for name in names
            .iter()
            .rev()
            .filter(|name| !matches!(**name, "img" | "input"))
        {
            let _ = write!(out, "</{name}>");
        }
        if around.is_some() {
            out.push_str("</div>");
        }
    }

    /// What the script gets for a state: for each element and each of its styles the values in the slots, each with the number of the end that it comes from.
    pub fn slots(&self, state: &State) -> String {
        let mut out = String::from("[");
        for (id, shown) in self.shown.iter().enumerate() {
            out.push('[');
            for worn in &shown.worn {
                out.push('{');
                for slot in &worn.slots {
                    if matches!(slot.source, Source::Code { .. }) {
                        let (value, end) = self.slot(id, worn, slot.index, state);
                        let value = literal(&self.made.program, &value);
                        let _ = write!(out, "{}:[{value},{end}],", slot.index);
                    }
                }
                out.push_str("},");
            }
            out.push_str("],");
        }
        out.push(']');
        out
    }

    /// For each element, its styles: which view that is, and the element whose width is `self.width`.
    pub fn elements(&self) -> String {
        let worn =
            |worn: &Worn<'_>| format!("[{},{}]", worn.view.0, self.instances[worn.instance].root);
        let each = |shown: &Shown<'_>| {
            let all: Vec<String> = shown.worn.iter().map(worn).collect();
            format!("[{}]", all.join(","))
        };
        let all: Vec<String> = self.shown.iter().map(each).collect();
        format!("[{}]", all.join(",\n"))
    }
}

/// What the script of a page does for each view.
pub fn script(views: &IndexVec<ViewId, ViewCss>) -> String {
    let mut out = String::from("[\n");
    for view in views {
        out.push_str("{toggles:[");
        for toggle in &view.toggles {
            let leaves: Vec<String> = toggle
                .leaves
                .iter()
                .map(|on| on.map_or("void 0".into(), |on| on.to_string()))
                .collect();
            let class = &toggle.class;
            let _ = match toggle.what {
                What::Slot(slot, test) => {
                    write!(
                        out,
                        "['{class}',{slot},v=>{},[{}]],",
                        test.script("v"),
                        leaves.join(",")
                    )
                }
                What::SelfWidth(range) => {
                    let below = if range.below.is_finite() {
                        range.below
                    } else {
                        f32::MAX
                    };
                    let from = if range.from.is_finite() {
                        range.from
                    } else {
                        0.0
                    };
                    write!(out, "['{class}',-1,w=>w>={from}&&w<{below}],")
                }
            };
        }
        out.push_str("],values:[");
        for value in &view.values {
            let (is_variable, name) = match &value.target {
                Target::Style(name) => (false, name),
                Target::Variable(name) => (true, name),
            };
            let leaves: Vec<String> = value
                .leaves
                .iter()
                .map(|leaf| match leaf {
                    Leaf::Text(text) => quoted(text),
                    Leaf::Unset => "null".into(),
                    Leaf::Computed => "void 0".into(),
                })
                .collect();
            let text = value.reading.script("v", &mut |_| {});
            let unset = value.unset();
            assert!(
                value.can_be_none || !value.leaves.contains(&Leaf::Unset),
                "{value:?}"
            );
            let _ = write!(
                out,
                "[{},v=>{text},'{name}',{is_variable},'{unset}',[{}],{}],",
                value.slot,
                leaves.join(","),
                value.can_be_none
            );
        }
        out.push_str("]},\n");
    }
    out.push(']');
    out
}

const fn content(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Text => "Some words that can be on more than one line.",
        NodeKind::Image => {
            "src=\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='60' height='40'/%3E\""
        }
        NodeKind::Icon => "viewBox=\"0 0 24 24\"",
        _ => "",
    }
}

fn quoted(text: &str) -> String {
    mosaic_base::json::Json::from(text).to_string()
}

/// A constant as the program would have it while it runs.
fn literal(program: &Program, e: &Expr) -> String {
    let all =
        |parts: &[Expr]| -> Vec<String> { parts.iter().map(|e| literal(program, e)).collect() };
    match &e.kind {
        ExprKind::Const(Const::Bool(on)) => on.to_string(),
        ExprKind::Const(Const::Int(n)) => n.to_string(),
        ExprKind::Const(Const::Float(v)) => format!("{v:?}"),
        ExprKind::Const(Const::Color(v)) => v.to_string(),
        ExprKind::Const(Const::Str(text)) => quoted(text.as_str()),
        ExprKind::None => "void 0".into(),
        ExprKind::List(items) => format!("[{}]", all(items).join(",")),
        ExprKind::Struct(parts) => {
            let Ty::Struct(id, _) = program.types.get(e.ty) else {
                unreachable!("a struct has the type of one");
            };
            let fields = program.structs[*id].fields.iter().zip(all(parts));
            let fields = fields.map(|(field, text)| format!("${}:{text}", field.name));
            format!("{{{}}}", fields.collect::<Vec<_>>().join(","))
        }
        ExprKind::Variant(case, parts) => {
            let Ty::Enum(id, _) = program.types.get(e.ty) else {
                unreachable!("a case has the type of its enum");
            };
            if program.enums[*id]
                .cases
                .iter()
                .all(|case| case.payload.is_empty())
            {
                return case.to_string();
            }
            let parts = all(parts)
                .into_iter()
                .enumerate()
                .map(|(i, text)| format!(",_{i}:{text}"));
            format!("{{_tag:{case}{}}}", parts.collect::<String>())
        }
        _ => unreachable!("{e:?} isn't a constant"),
    }
}
