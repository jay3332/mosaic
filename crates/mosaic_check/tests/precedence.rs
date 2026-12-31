//! Which value counts when several places give one: the algorithm of the specification, written down a second time in the
//! simplest way, against what the checker makes of the same program. The programs are made at random.
//!
//! `ROUNDS=100000 SEED=7 cargo test -p mosaic_check --test precedence` looks further.

mod common;

use std::collections::HashMap;
use std::fmt::Write as _;

use common::dice::{Dice, number};
use common::{check_all, project};
use mosaic_abi::{Interaction, PropId};
use mosaic_base::{Idx, Severity, Symbol};
use mosaic_ir::{
    BinaryOp, CellId, CellKind, CompKind, CompUse, Const, Expr, ExprKind, Program, StyleCond, View,
};

/// What can be true while the program runs, each a bit of a number.
const FACTS: [&str; 5] = [
    "hovered",
    "pressed",
    "focused",
    "window.width >= 600px",
    "dark",
];
/// How many of them are only known of the view at the end of a rule.
const OF_VIEWS: usize = 3;

/// Properties, and which names give them a value, the most specific one first.
const PROPS: [(&str, PropId, &[&str]); 8] = [
    (
        "pad_start",
        PropId::PadStart,
        &["pad_start", "pad_x", "pad"],
    ),
    ("pad_end", PropId::PadEnd, &["pad_end", "pad_x", "pad"]),
    ("pad_top", PropId::PadTop, &["pad_top", "pad_y", "pad"]),
    (
        "pad_bottom",
        PropId::PadBottom,
        &["pad_bottom", "pad_y", "pad"],
    ),
    ("width", PropId::Width, &["width", "size"]),
    ("height", PropId::Height, &["height", "size"]),
    ("min_width", PropId::MinWidth, &["min_width"]),
    ("max_width", PropId::MaxWidth, &["max_width"]),
];

const NAMES: [&str; 12] = [
    "pad",
    "pad_x",
    "pad_y",
    "pad_start",
    "pad_end",
    "pad_top",
    "pad_bottom",
    "size",
    "width",
    "height",
    "min_width",
    "max_width",
];

/// A universal argument that some components take for themselves.
const TAKEN: &str = "min_width";
/// A property that only components have. They hand it to their root view as this one.
const OWN: (&str, &str) = ("inner", "max_width");

#[derive(Clone, Debug)]
enum Cond {
    Fact(usize),
    Not(Box<Cond>),
    Both(Box<Cond>, Box<Cond>),
    One(Box<Cond>, Box<Cond>),
}

impl Cond {
    fn make(dice: &mut Dice, depth: usize) -> Self {
        let part = |dice: &mut Dice| Box::new(Self::make(dice, depth - 1));
        match if depth == 0 { 9 } else { dice.below(10) } {
            0 | 1 => Self::Not(part(dice)),
            2 => Self::Both(part(dice), part(dice)),
            3 => Self::One(part(dice), part(dice)),
            _ => Self::Fact(dice.below(FACTS.len())),
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Fact(i) => FACTS[*i].to_owned(),
            Self::Not(a) => format!("!({})", a.text()),
            Self::Both(a, b) => format!("({}) && ({})", a.text(), b.text()),
            Self::One(a, b) => format!("({}) || ({})", a.text(), b.text()),
        }
    }

    fn holds(&self, facts: usize) -> bool {
        match self {
            Self::Fact(i) => facts >> i & 1 == 1,
            Self::Not(a) => !a.holds(facts),
            Self::Both(a, b) => a.holds(facts) && b.holds(facts),
            Self::One(a, b) => a.holds(facts) || b.holds(facts),
        }
    }

    fn is_of_view(&self) -> bool {
        match self {
            Self::Fact(i) => *i < OF_VIEWS,
            Self::Not(a) => a.is_of_view(),
            Self::Both(a, b) | Self::One(a, b) => a.is_of_view() || b.is_of_view(),
        }
    }
}

/// What stands in arguments, templates and rules.
#[derive(Clone, Debug)]
enum Item {
    Set(&'static str, u32),
    /// Hands on a property of the component around it.
    Pass(&'static str, &'static str),
    When(Cond, Vec<Item>),
    Use(usize),
}

/// For whom a template is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum For {
    Comp(usize),
    View,
}

/// Which values count for a property.
#[derive(Clone, Copy)]
enum Counts {
    All,
    /// For the property that a component takes for itself: what templates for `View` set is for its root view.
    ForComp,
    /// For the root view of such a component: only what templates for `View` set.
    ForView,
}

struct Template {
    name: usize,
    target: For,
    body: Vec<Item>,
}

/// A component. Its root view is the one before it, and that of the first is a `Box`.
struct Comp {
    /// Has a property `min_width` of its own, with this value where nobody gives one.
    takes: Option<u32>,
    /// Same for `inner`.
    own: Option<u32>,
    args: Vec<Item>,
    /// `theme:` in the call of the root view.
    theme: Option<usize>,
}

struct Theme {
    /// The theme that it extends.
    of: Option<usize>,
    /// Which templates it uses for which component. Of several for the same one, the last one is the strongest.
    uses: Vec<(usize, usize)>,
}

struct World {
    templates: Vec<Template>,
    comps: Vec<Comp>,
    themes: Vec<Theme>,
    last: u32,
}

/// Calls `change` for each `use` in some settings.
fn each_use(items: &mut [Item], change: &mut impl FnMut(&mut usize)) {
    for item in items {
        match item {
            Item::Use(template) => change(template),
            Item::When(_, body) => each_use(body, change),
            Item::Set(..) | Item::Pass(..) => {}
        }
    }
}

impl World {
    fn make(dice: &mut Dice) -> Self {
        let mut world = Self {
            templates: Vec::new(),
            comps: Vec::new(),
            themes: Vec::new(),
            last: 0,
        };
        for _ in 0..1 + dice.below(3) {
            let takes = dice.one_in(4).then(|| world.value());
            let own = dice.one_in(3).then(|| world.value());
            world.comps.push(Comp {
                takes,
                own,
                args: Vec::new(),
                theme: None,
            });
        }
        // Templates only use earlier ones, so none uses itself.
        for _ in 0..dice.below(7) {
            let target = match dice.below(3) {
                0 => For::View,
                _ => For::Comp(dice.below(world.comps.len() + 1)),
            };
            let name = dice.below(4);
            let is_new = |t: &Template| t.name != name || t.target != target;
            if world.templates.iter().all(is_new) {
                let body = world.items(dice, target, None, 2, false);
                world.templates.push(Template { name, target, body });
            }
        }
        // One for the same component that was made later is nearer than one for every view.
        let nearer = world.nearer();
        for template in &mut world.templates {
            let target = template.target;
            each_use(&mut template.body, &mut |used| {
                *used = nearer.get(&(*used, target)).copied().unwrap_or(*used);
            });
        }
        for i in 0..dice.below(3) {
            let mut uses = Vec::new();
            for on in 0..world.comps.len() {
                for _ in 0..dice.below(3) {
                    let found = world.fitting(dice, For::Comp(on + 1));
                    let is_new = |t: &usize| !uses.contains(&(on + 1, *t));
                    if let Some(template) = found.filter(is_new) {
                        uses.push((on + 1, template));
                    }
                }
            }
            let of = (i > 0 && dice.one_in(2)).then_some(0);
            world.themes.push(Theme { of, uses });
        }
        for i in 0..world.comps.len() {
            let comp = &world.comps[i];
            let mut passes = Vec::new();
            if comp.takes.is_some() {
                passes.push(Item::Pass(TAKEN, TAKEN));
            }
            if comp.own.is_some() {
                passes.push(Item::Pass(OWN.1, OWN.0));
            }
            world.comps[i].args = world.items(dice, For::Comp(i), Some(passes), 2, false);
            if !world.themes.is_empty() && dice.one_in(5) {
                world.comps[i].theme = Some(dice.below(world.themes.len()));
            }
        }
        world
    }

    /// For each template and component, the template with the same name that is made for this component.
    fn nearer(&self) -> HashMap<(usize, For), usize> {
        let mut all = HashMap::new();
        for (i, template) in self.templates.iter().enumerate() {
            for (j, other) in self.templates.iter().enumerate() {
                if other.name == template.name && other.target != For::View {
                    all.insert((i, other.target), j);
                }
            }
        }
        all
    }

    /// A number that is nowhere else.
    fn value(&mut self) -> u32 {
        self.last += 1;
        self.last
    }

    /// Settings for a component, by its number, where 0 is a `Box`. In arguments, with what they begin with.
    fn items(
        &mut self,
        dice: &mut Dice,
        target: For,
        first: Option<Vec<Item>>,
        depth: usize,
        is_of_view: bool,
    ) -> Vec<Item> {
        let mut items = first.unwrap_or_default();
        let taken = |items: &[Item], name: &str| {
            let is_it =
                |item: &Item| matches!(item, Item::Set(n, _) | Item::Pass(n, _) if *n == name);
            items.iter().any(is_it)
        };
        let mut can_set = NAMES.to_vec();
        match target {
            For::View | For::Comp(0) => {}
            For::Comp(comp) => {
                let comp = &self.comps[comp - 1];
                if comp.takes.is_some() && is_of_view {
                    can_set.retain(|name| *name != TAKEN);
                }
                if comp.own.is_some() && !is_of_view {
                    can_set.extend([OWN.0; 3]);
                }
            }
        }
        for _ in 0..dice.below(5) {
            match dice.below(6) {
                0 if depth > 0 => {
                    let cond = Cond::make(dice, 2);
                    let inside = is_of_view || cond.is_of_view();
                    let body = self.items(dice, target, None, depth - 1, inside);
                    if !body.is_empty() {
                        items.push(Item::When(cond, body));
                    }
                }
                1 | 2 => {
                    if let Some(template) = self.fitting(dice, target)
                        && !items
                            .iter()
                            .any(|item| matches!(item, Item::Use(t) if *t == template))
                    {
                        items.push(Item::Use(template));
                    }
                }
                _ => {
                    let name = can_set[dice.below(can_set.len())];
                    if !taken(&items, name) {
                        let value = self.value();
                        items.push(Item::Set(name, value));
                    }
                }
            }
        }
        items
    }

    /// A template that can be used on a component.
    fn fitting(&self, dice: &mut Dice, target: For) -> Option<usize> {
        let name = dice.below(4);
        let find = |target| {
            let is_it = |t: &Template| t.name == name && t.target == target;
            self.templates.iter().position(is_it)
        };
        find(target).or_else(|| find(For::View))
    }

    fn text(&self) -> String {
        let name = |comp: usize| match comp {
            0 => "Box".to_owned(),
            comp => format!("C{comp}"),
        };
        let mut out = String::new();
        for template in &self.templates {
            let target = match template.target {
                For::View => "View".to_owned(),
                For::Comp(comp) => name(comp),
            };
            let body = self.body(&template.body);
            writeln!(out, "template T{} for {target} {{ {body} }}", template.name).unwrap();
        }
        for (i, theme) in self.themes.iter().enumerate() {
            let of = theme.of.map_or(String::new(), |of| format!(": L{of}"));
            write!(out, "theme L{i}{of} {{").unwrap();
            for (on, template) in &theme.uses {
                let template = self.templates[*template].name;
                write!(out, " use T{template} for {} ", name(*on)).unwrap();
            }
            writeln!(out, "}}").unwrap();
        }
        for (i, comp) in self.comps.iter().enumerate() {
            write!(out, "component {} {{", name(i + 1)).unwrap();
            if let Some(value) = comp.takes {
                write!(out, "\n  property {TAKEN}: px = {value}px").unwrap();
            }
            if let Some(value) = comp.own {
                write!(out, "\n  property {}: px = {value}px", OWN.0).unwrap();
            }
            let mut args: Vec<String> = comp.args.iter().map(|item| self.arg(item)).collect();
            if let Some(theme) = comp.theme {
                args.insert(0, format!("theme: L{theme}"));
            }
            writeln!(out, "\n  {}({})\n}}", name(i), args.join(", ")).unwrap();
        }
        let theme = if self.themes.is_empty() {
            ""
        } else {
            "theme = L0"
        };
        writeln!(
            out,
            "app Main {{\n  {theme}\n  window Main {{ C{}() }}\n}}",
            self.comps.len()
        )
        .unwrap();
        out
    }

    fn arg(&self, item: &Item) -> String {
        match item {
            Item::Set(name, value) => format!("{name}: raw {value}px"),
            Item::Pass(name, from) => format!("{name}: {from}"),
            Item::When(cond, body) => format!("when {} {{ {} }}", cond.text(), self.body(body)),
            Item::Use(template) => format!("use T{}", self.templates[*template].name),
        }
    }

    fn body(&self, items: &[Item]) -> String {
        let line = |item: &Item| match item {
            Item::Set(name, value) => format!("set {name} = raw {value}px"),
            other => self.arg(other),
        };
        items.iter().map(line).collect::<Vec<_>>().join("; ")
    }

    /// "Value of a property" for the outermost view, from the call of the last component inward.
    fn value_of(&self, names: &[&str], facts: usize) -> Option<u32> {
        // The theme in force at each call, from the outermost one. The theme of a call counts for its own arguments.
        let mut theme = (!self.themes.is_empty()).then_some(0);
        // What each component was given for its own properties.
        let mut found = None;
        let mut given: HashMap<&str, u32> = HashMap::new();
        for comp in (0..=self.comps.len()).rev() {
            // The call of `comp` stands in the component after it, and the last one is in the app without arguments.
            let around = self.comps.get(comp);
            theme = around.and_then(|c| c.theme).or(theme);
            let args = around.map_or(&[][..], |c| &c.args);
            let of_theme = self.of_theme(theme, comp);
            let look = |names: &[&str], counts: Counts| {
                let look = Look {
                    names,
                    facts,
                    given: &given,
                    counts,
                };
                let mut of_theme = of_theme.iter().rev();
                self.in_items(args, false, look)
                    .or_else(|| of_theme.find_map(|template| self.in_template(*template, look)))
            };
            let declared = comp.checked_sub(1).map(|i| &self.comps[i]);
            let is_taken = declared.is_some_and(|c| c.takes.is_some()) && names == [TAKEN];
            let counts = match is_taken {
                true => Counts::ForView,
                false => Counts::All,
            };
            found = found.or_else(|| look(names, counts));
            let mut next = HashMap::new();
            if let Some(declared) = declared {
                for (name, default) in [(TAKEN, declared.takes), (OWN.0, declared.own)] {
                    if let Some(default) = default {
                        next.insert(name, look(&[name], Counts::ForComp).unwrap_or(default));
                    }
                }
            }
            given = next;
        }
        found
    }

    /// The templates that a theme uses for a component: the nearest theme with some counts.
    fn of_theme(&self, theme: Option<usize>, comp: usize) -> Vec<usize> {
        let Some(theme) = theme.map(|theme| &self.themes[theme]) else {
            return Vec::new();
        };
        let uses = theme.uses.iter().filter(|(on, _)| *on == comp);
        let found: Vec<usize> = uses.map(|(_, template)| *template).collect();
        if found.is_empty() {
            return self.of_theme(theme.of, comp);
        }
        found
    }

    fn in_template(&self, template: usize, look: Look<'_>) -> Option<u32> {
        let template = &self.templates[template];
        self.in_items(&template.body, template.target == For::View, look)
    }

    /// "Value in a call" and "Value in a body or block", which are the same. `is_for_view` says that they stand in a
    /// template for `View`.
    fn in_items(&self, items: &[Item], is_for_view: bool, look: Look<'_>) -> Option<u32> {
        let in_rule = |item: &Item| match item {
            Item::When(cond, body) if cond.holds(look.facts) => {
                self.in_items(body, is_for_view, look)
            }
            _ => None,
        };
        let in_template = |item: &Item| match item {
            Item::Use(template) => self.in_template(*template, look),
            _ => None,
        };
        let own = |name: &&str| {
            items.iter().find_map(|item| match item {
                Item::Set(n, value) if n == name => Some(*value),
                Item::Pass(n, from) if n == name => Some(look.given[from]),
                _ => None,
            })
        };
        let own_count = match look.counts {
            Counts::All => true,
            Counts::ForComp => !is_for_view,
            Counts::ForView => is_for_view,
        };
        let names = if own_count { look.names } else { &[] };
        items
            .iter()
            .rev()
            .find_map(in_rule)
            .or_else(|| names.iter().find_map(own))
            .or_else(|| items.iter().rev().find_map(in_template))
    }
}

/// What is looked for in a call.
#[derive(Clone, Copy)]
struct Look<'a> {
    names: &'a [&'a str],
    facts: usize,
    /// What the component around it was given for its own properties.
    given: &'a HashMap<&'a str, u32>,
    counts: Counts,
}

/// What the checker's program does.
struct Made<'a> {
    program: &'a Program,
    facts: usize,
}

type Values = HashMap<CellId, f64>;

impl Made<'_> {
    /// The value of each property of the outermost view.
    fn values(&self) -> HashMap<PropId, f64> {
        let app = self.program.app.as_ref().unwrap();
        // The window shows the outermost component, so the theme can use templates for it there.
        let window = &self.program.comps[app.windows[0].comp];
        self.inside(window, app.theme.index(), &Values::new())
    }

    /// What the root view of a component has, from inside out.
    fn inside(
        &self,
        comp: &mosaic_ir::Component,
        theme: usize,
        cells: &Values,
    ) -> HashMap<PropId, f64> {
        assert!(matches!(comp.kind, CompKind::View));
        let mut cells = cells.clone();
        for (id, cell) in comp.cells.iter_enumerated() {
            let CellKind::Environment(fact) = &cell.kind else {
                continue;
            };
            let value = match (fact.as_str(), self.facts) {
                // The width of the window, on either side of the boundary.
                ("window.width", facts) if facts >> 3 & 1 == 1 => 700.0,
                ("window.width", _) => 500.0,
                ("dark", facts) => f64::from(facts >> 4 & 1 == 1),
                (other, _) => panic!("{other}"),
            };
            cells.insert(id, value);
        }
        let cells = &cells;
        let views = &comp.blocks.raw[0].views;
        assert_eq!(views.len(), 1);
        let (mut all, attrs, rules, theme) = match &views[0] {
            View::Node(node) => {
                let theme = self.theme(&node.attrs, theme);
                (HashMap::new(), &node.attrs, &node.rules, theme)
            }
            View::Comp(call) => {
                let theme = self.theme(&call.outer, theme);
                let inner = self.call(call, theme, cells);
                (inner, &call.outer, &call.outer_rules, theme)
            }
            other => panic!("{other:?}"),
        };
        let mut give = |attrs: &[mosaic_ir::Attr]| {
            for attr in attrs.iter().filter(|a| a.prop != PropId::Theme) {
                all.insert(attr.prop, self.number(&attr.value.expr, theme, cells));
            }
        };
        give(attrs);
        for rule in rules {
            if self.holds(&rule.cond, theme, cells) {
                give(&rule.attrs);
            }
        }
        all
    }

    fn theme(&self, attrs: &[mosaic_ir::Attr], around: usize) -> usize {
        match attrs.iter().find(|a| a.prop == PropId::Theme) {
            Some(attr) => self.number(&attr.value.expr, around, &Values::new()) as usize,
            None => around,
        }
    }

    fn call(&self, call: &CompUse, theme: usize, cells: &Values) -> HashMap<PropId, f64> {
        let comp = &self.program.comps[call.comp];
        let mut props = Values::new();
        for (cell, code) in &call.props {
            props.insert(*cell, self.number(&code.expr, theme, cells));
        }
        let props = self.with_defaults(comp, props, theme);
        self.inside(comp, theme, &props)
    }

    /// The properties that the parent leaves out have their own values.
    fn with_defaults(
        &self,
        comp: &mosaic_ir::Component,
        mut given: Values,
        theme: usize,
    ) -> Values {
        for prop in &comp.props {
            if let (false, Some(default)) = (given.contains_key(&prop.cell), &prop.default) {
                let value = self.number(&default.expr, theme, &Values::new());
                given.insert(prop.cell, value);
            }
        }
        given
    }

    fn holds(&self, cond: &StyleCond, theme: usize, cells: &Values) -> bool {
        let fact = |i: usize| self.facts >> i & 1 == 1;
        let all = |conds: &[StyleCond]| conds.iter().all(|c| self.holds(c, theme, cells));
        match cond {
            StyleCond::Interaction(Interaction::Hovered) => fact(0),
            StyleCond::Interaction(Interaction::Pressed) => fact(1),
            StyleCond::Interaction(Interaction::Focused) => fact(2),
            StyleCond::WindowWidth(Some(600.0), None) => fact(3),
            StyleCond::WindowWidth(None, Some(600.0)) => !fact(3),
            StyleCond::Dark => fact(4),
            StyleCond::Code(code) => self.number(&code.expr, theme, cells) != 0.0,
            StyleCond::Not(cond) => !self.holds(cond, theme, cells),
            StyleCond::All(conds) => all(conds),
            StyleCond::Any(conds) => conds.iter().any(|c| self.holds(c, theme, cells)),
            other => panic!("{other:?}"),
        }
    }

    /// The value of code that only chooses between numbers.
    fn number(&self, e: &Expr, theme: usize, cells: &Values) -> f64 {
        let number = |e: &Expr| self.number(e, theme, cells);
        match &e.kind {
            ExprKind::Const(Const::Bool(is)) => f64::from(*is),
            ExprKind::Const(Const::Int(n)) => *n as f64,
            ExprKind::Const(Const::Float(n)) => *n,
            ExprKind::Cell(cell) => cells[cell],
            ExprKind::Token(token) => {
                if self.program.tokens[*token].name == Symbol::new("dark") {
                    return f64::from(self.facts >> 4 & 1 == 1);
                }
                number(&self.program.themes.raw[theme].values[*token])
            }
            ExprKind::If(c, a, Some(b)) => match number(c) != 0.0 {
                true => number(a),
                false => number(b),
            },
            ExprKind::And(a, b) => f64::from(number(a) != 0.0 && number(b) != 0.0),
            ExprKind::Or(a, b) => f64::from(number(a) != 0.0 || number(b) != 0.0),
            ExprKind::Unary(_, a) => f64::from(number(a) == 0.0),
            ExprKind::Binary(BinaryOp::Ge, a, b) => f64::from(number(a) >= number(b)),
            // `.length(20px)`, and an optional that has something.
            ExprKind::Variant(_, parts) if parts.len() == 1 => number(&parts[0]),
            ExprKind::Some(a) | ExprKind::Convert(_, a) => number(a),
            // One side of a `pad` that is the same on all sides.
            ExprKind::Field(whole, _) => number(whole),
            ExprKind::Call(_, _, args) if args.len() == 1 => number(&args[0]),
            other => panic!("{other:?}"),
        }
    }
}

/// The components and the app of the printed program, without the library.
fn ours(program: &str) -> &str {
    let start = program.find("\ncomponent main.").unwrap_or(0);
    let rest = &program[start..];
    &rest[..rest.find("\ncomponent core.").unwrap_or(rest.len())]
}

/// Compares both for a program, in all situations, and says whether there was something to compare.
fn compare(world: &World) -> bool {
    let text = world.text();
    let project = project(&text);
    let checked = check_all(&project);
    let errors = checked.diagnostics.iter();
    // Themes lie in each other here without a thought for what is lost, and the rules hold all the same.
    let errors = errors.filter(|d| d.code != "theme.lost_tokens");
    let errors: Vec<_> = errors.filter(|d| d.severity == Severity::Error).collect();
    // By accident, a template that sets a property of the component can be used in a rule about the pointer, or itself.
    let is_accident = |code: &str| matches!(code, "style.rule_property" | "template.cycle");
    if errors.iter().any(|d| is_accident(d.code)) {
        return false;
    }
    assert!(errors.is_empty(), "{errors:#?}\n{text}");
    for facts in 0..1 << FACTS.len() {
        let made = Made {
            program: &checked.program,
            facts,
        };
        let values = made.values();
        for (name, prop, names) in PROPS {
            let wanted = world.value_of(names, facts).map(f64::from);
            let found = values.get(&prop).copied();
            assert!(
                wanted == found,
                "`{name}` is {found:?} instead of {wanted:?} while {:?} hold in\n{text}\n{}",
                (0..FACTS.len())
                    .filter(|i| facts >> i & 1 == 1)
                    .map(|i| FACTS[i])
                    .collect::<Vec<_>>(),
                ours(&mosaic_ir::print::program(&checked.program)),
            );
        }
    }
    true
}

#[test]
fn the_value_that_the_specification_says() {
    let (rounds, seed) = (number("ROUNDS", 150), number("SEED", 1));
    let mut compared = 0;
    for round in 0..rounds {
        let mut dice = Dice::new(seed + round);
        compared += u64::from(compare(&World::make(&mut dice)));
    }
    assert!(
        compared * 2 > rounds,
        "only {compared} of {rounds} could be compared"
    );
}
