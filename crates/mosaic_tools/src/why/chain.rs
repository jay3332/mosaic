//! Which of all that is said about a property counts for a view that is shown.
//!
//! The scene knows for each entry in the styles of a node whether it applies now, but not where it is from. The program knows where, but
//! only as code. Both have the entries in the same order, so one is laid next to the other. What the checker has left out, because
//! something stronger hides it in any case, comes from the [source](super::said).

use mosaic_abi::PropId;
use mosaic_base::{Span, Symbol};
use mosaic_interp::data::Data;
use mosaic_interp::tools::HIDDEN;
use mosaic_ir::style::Styles;
use mosaic_ir::view::CellKind;
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{
    Attr, BlockId, CellId, CompId, CompUse, Component, Const, Dim, Expr, ExprKind, Node, Program,
    Rule, StyleCond, TokenId, Ty, TyId,
};
use mosaic_scene::{NodeId, Value};

use super::said::{self, Called, Written};
use super::value::{number_of, written};
use super::{Now, Origin, Reason, Said, Used, names};
use crate::stage::Stage;
use crate::workspace::Workspace;

/// Something that gives a view a style: a call of a component whose outermost view it is, or the view itself.
pub(super) struct Layer {
    pub span: Span,
    /// What is called there.
    pub name: Symbol,
    /// The component that is called. Views of the language have none.
    pub comp: Option<CompId>,
    /// The component in whose code it is written.
    pub home: CompId,
    /// It is the outermost view of the component that is one layer further out.
    pub is_root: bool,
    what: What,
}

enum What {
    Node(Box<Node>),
    Call(Box<CompUse>),
}

impl Layer {
    fn attrs(&self) -> &[Attr] {
        match &self.what {
            What::Node(node) => &node.attrs,
            What::Call(call) => &call.outer,
        }
    }

    fn rules(&self) -> &[Rule] {
        match &self.what {
            What::Node(node) => &node.rules,
            What::Call(call) => &call.outer_rules,
        }
    }

    /// The code for a property of the component that is called.
    pub fn given(&self, cell: CellId) -> Option<&Expr> {
        let What::Call(call) = &self.what else {
            return None;
        };
        let (_, code) = call.props.iter().find(|(prop, _)| *prop == cell)?;
        Some(&code.expr)
    }

    /// Every property that it says something about, but for the mark that the compiler gives to calls of text fields.
    pub fn props(&self) -> impl Iterator<Item = PropId> {
        let rules = self.rules().iter().flat_map(|rule| &rule.attrs);
        let props = self.attrs().iter().chain(rules).map(|attr| attr.prop);
        props.filter(|prop| *prop != PropId::FieldKeys)
    }

    /// How many entries its style has for a property, if it says only this about it, or everything.
    fn count(
        &self,
        program: &Program,
        styles: &mut Styles,
        prop: PropId,
        only: Option<(Option<&Rule>, &Attr)>,
    ) -> usize {
        let (attrs, rules) = match only {
            None => (self.attrs().to_vec(), self.rules().to_vec()),
            Some((None, attr)) => (vec![attr.clone()], Vec::new()),
            Some((Some(rule), attr)) => {
                let rule = Rule {
                    cond: rule.cond.clone(),
                    attrs: vec![attr.clone()],
                };
                (Vec::new(), vec![rule])
            }
        };
        let layer = match &self.what {
            What::Node(node) => {
                let node = Node {
                    attrs,
                    rules,
                    ..(**node).clone()
                };
                styles.node(program, &node).map(|layer| Some(layer.style))
            }
            What::Call(call) => {
                let call = CompUse {
                    outer: attrs,
                    outer_rules: rules,
                    ..(**call).clone()
                };
                styles
                    .outer(program, &call)
                    .map(|layer| layer.map(|layer| layer.style))
            }
        };
        let Ok(Some(style)) = layer else {
            return 0;
        };
        let style = &styles[style];
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        style
            .base
            .iter()
            .chain(rules)
            .filter(|(of, _)| *of == prop)
            .count()
    }
}

/// An entry of a layer for one property.
pub(super) struct Entry<'a> {
    value: &'a Expr,
    /// The condition of a rule.
    cond: Option<&'a StyleCond>,
    /// Whether it applies, and what it is now. Nothing for what never counts.
    now: Option<(bool, Value)>,
}

/// What is asked while a view is explained.
pub(super) struct Looker<'a> {
    pub workspace: &'a Workspace,
    pub stage: &'a mut Stage,
    pub program: std::rc::Rc<Program>,
    pub styles: Styles,
    /// The theme of the window.
    pub theme: Option<mosaic_ir::ThemeId>,
}

impl<'a> Looker<'a> {
    pub fn new(workspace: &'a Workspace, stage: &'a mut Stage) -> Self {
        let program = stage.session().program().clone();
        let play = stage.play();
        let stacks = mosaic_ir::stacks::Stacks::of(&program);
        let window = mosaic_ir::stacks::Window::new(play.is_in_cells(), play.around.dark);
        let theme = stacks.top(stacks.window(window));
        Self {
            workspace,
            stage,
            styles: Styles::new(&program),
            theme: program.themes.get(theme).map(|_| theme),
            program,
        }
    }

    /// Everything that gives a view a style, the strongest first.
    pub fn layers(&mut self, node: NodeId) -> Vec<Layer> {
        let window = self.stage.session().window();
        let (calls, own) = self.stage.session().runtime().calls_of(window, node);
        let kind = self.stage.session().scene().kind(node);
        let mut layers = Vec::new();
        // A component that is shown by itself isn't called anywhere.
        let scene = self.stage.session().scene();
        let is_outermost = scene.parent(node) == Some(scene.root());
        let is_alone = is_outermost && self.stage.session().component().is_some();
        for (comp, span) in calls.iter().rev() {
            let mut find = Find::new(*span);
            find.comp = Some(*comp);
            find.all(&self.program);
            if let Some((home, call)) = find.call {
                layers.push(Layer {
                    span: *span,
                    name: self.name_of(*comp),
                    comp: Some(*comp),
                    home,
                    is_root: is_alone || !layers.is_empty(),
                    what: What::Call(Box::new(call)),
                });
            }
        }
        if let Some(span) = own {
            let mut find = Find::new(span);
            find.kind = kind;
            // The same code can be in several components after what they have in common was written out.
            find.home = calls.first().map(|(comp, _)| *comp);
            find.all(&self.program);
            if let Some((home, node)) = find.node {
                layers.push(Layer {
                    span,
                    name: Symbol::new(node.kind.name()),
                    comp: None,
                    home,
                    is_root: is_alone || !layers.is_empty(),
                    what: What::Node(Box::new(node)),
                });
            }
        }
        layers
    }

    /// Its name in the source. A copy for some types has these in its name.
    pub fn name_of(&self, comp: CompId) -> Symbol {
        let name = self.program.comps[comp].name;
        match name.as_str().split_once('<') {
            Some((name, _)) => Symbol::new(name),
            None => name,
        }
    }

    /// A value of a property. What is selected in a field for passwords says how long they are, so nobody hears of it.
    fn written(&mut self, node: NodeId, prop: PropId, value: &Value) -> String {
        let is_selection = matches!(
            prop,
            PropId::SelectionStart | PropId::SelectionEnd | PropId::CaretFirst
        );
        match is_selection && *value != Value::Unset && self.stage.session().is_secret(node) {
            true => HIDDEN.to_owned(),
            false => written(prop, value),
        }
    }

    /// Why a view has its value for a property that every view has.
    pub fn reason(&mut self, node: NodeId, layers: &[Layer], prop: PropId) -> Reason {
        let mut said = self.stage.session().scene().said(node, prop).into_iter();
        let mut chain = Vec::new();
        let mut decides: Option<(usize, Expr)> = None;
        for (at, layer) in layers.iter().enumerate() {
            let entries = entries(&self.program, &mut self.styles, layer, prop, &mut said);
            let theme = self.theme.map(|theme| self.program.themes[theme].name);
            let found = said::at_call(
                self.workspace,
                Called {
                    span: layer.span,
                    name: layer.name.as_str(),
                    first: self.first(layer),
                    theme: theme.as_ref().map(|theme| theme.as_str()),
                },
                &|name| self.is_about(layer, name, prop),
            );
            let mut left: Vec<Option<Entry>> = entries.into_iter().map(Some).collect();
            let mut matched = Vec::new();
            for one in found {
                let place = left.iter().position(|entry| {
                    entry.as_ref().is_some_and(|entry| {
                        entry.cond.is_some() == (!one.when.is_empty() || by_theme(&one))
                            && is_from(&one, entry.value.span)
                    })
                });
                let entry = place.and_then(|place| left[place].take());
                matched.push((Some(one), entry));
            }
            // What the source doesn't show at this place, such as what a component says about itself with `role`.
            let others = left.into_iter().flatten();
            let others = others.filter(|entry| !self.is_of_another_theme(entry.cond));
            let mut all: Vec<_> = others.map(|entry| (None, Some(entry))).collect();
            all.extend(matched);
            for (one, entry) in all {
                let now = match &entry {
                    Some(Entry {
                        now: Some((true, value)),
                        ..
                    }) if *value != Value::Unset => match decides {
                        None => {
                            let value = entry.as_ref().map(|entry| entry.value.clone());
                            decides = value.map(|value| (at, value));
                            Now::Decides
                        }
                        Some(_) => Now::Weaker,
                    },
                    Some(Entry { now: Some(_), .. }) => Now::No,
                    _ if decides.is_none() => Now::No,
                    _ => Now::Weaker,
                };
                let value = entry.as_ref().and_then(|entry| entry.now.as_ref());
                let value = value.map(|(_, value)| self.written(node, prop, value));
                chain.push(self.said(layer, one, entry.as_ref(), now, value));
            }
        }
        let value = self.stage.session().scene().prop(node, prop);
        let mut reason = Reason {
            property: prop.name().to_owned(),
            value: self.written(node, prop, &value),
            chain,
            ..Reason::default()
        };
        match decides {
            Some((at, value)) => reason.uses = self.uses(node, layers[at].home, &value),
            None if prop.inherited() => {
                let around = self.stage.session().scene().parent(node);
                if let Some(around) = around {
                    let layers = self.layers(around);
                    let theirs = self.reason(around, &layers, prop);
                    if theirs.around.is_some() || theirs.decides().is_some() {
                        reason.around = Some(
                            theirs
                                .around
                                .unwrap_or_else(|| self.called(around, &layers)),
                        );
                        reason
                            .chain
                            .extend(theirs.chain.into_iter().filter(|said| said.now != Now::No));
                        reason.uses = theirs.uses;
                    }
                }
            }
            None => {}
        }
        reason
    }

    /// Whether this is a rule for the `use` of a theme that isn't the one in force. Nobody who looks at this theme asks about it.
    fn is_of_another_theme(&self, cond: Option<&StyleCond>) -> bool {
        match cond {
            Some(StyleCond::Code(code)) => match code.expr.kind {
                ExprKind::Token(token) if is_hidden(&self.program, token) => {
                    let theme = self.theme.map(|theme| &self.program.themes[theme]);
                    let value = theme.and_then(|theme| theme.values.get(token));
                    value.is_some_and(|value| {
                        matches!(value.kind, ExprKind::Const(Const::Bool(false)))
                    })
                }
                _ => false,
            },
            Some(StyleCond::All(parts)) => {
                let mut parts = parts.iter();
                parts.any(|part| self.is_of_another_theme(Some(part)))
            }
            _ => false,
        }
    }

    /// Whether a name in a call is about a property of its outermost view. The component can have a property of its own with this name.
    fn is_about(&self, layer: &Layer, name: &str, prop: PropId) -> bool {
        let own = layer
            .comp
            .is_some_and(|comp| property(&self.program.comps[comp], name).is_some());
        !own && names::props(name).contains(&prop)
    }

    /// The property that an argument without a name is for.
    pub fn first(&self, layer: &Layer) -> Option<Symbol> {
        match layer.comp {
            Some(comp) => {
                let comp = &self.program.comps[comp];
                comp.props.first().map(|prop| comp.cells[prop.cell].name)
            }
            None => Some(Symbol::new(match layer.name.as_str() {
                "Text" | "Span" => "text",
                "Image" => "source",
                "Icon" => "data",
                "TextInput" => "value",
                _ => return None,
            })),
        }
    }

    /// What to call a view that is only named: `Card #one`.
    pub fn called(&mut self, node: NodeId, layers: &[Layer]) -> String {
        let name = layers
            .first()
            .map_or("the window", |layer| layer.name.as_str())
            .to_owned();
        match self.stage.session().scene().prop(node, PropId::Id) {
            Value::Str(id) if !id.is_empty() => format!("{name} #{id}"),
            _ => name,
        }
    }

    /// One line of a chain.
    pub fn said(
        &self,
        layer: &Layer,
        one: Option<Written>,
        entry: Option<&Entry>,
        now: Now,
        value: Option<String>,
    ) -> Said {
        let slice = |span: Span| {
            let text = self.workspace.sources().slice(span);
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let when = match (&one, entry.and_then(|entry| entry.cond)) {
            (Some(one), _) if !one.when.is_empty() => Some(
                one.when
                    .iter()
                    .map(|when| slice(*when))
                    .collect::<Vec<_>>()
                    .join(" && "),
            ),
            (None, Some(cond)) => Some(self.condition(cond)).filter(|text| !text.is_empty()),
            _ => None,
        };
        let place = one
            .as_ref()
            .map(|one| one.value)
            .or(entry.map(|entry| entry.value.span));
        let place = place.unwrap_or(layer.span);
        let raw = if one.as_ref().is_some_and(|one| one.raw) {
            "raw "
        } else {
            ""
        };
        let origin = match one.and_then(|one| one.template) {
            Some(template) => Origin::Template {
                name: template.name.to_string(),
                theme: template.theme.map(|theme| theme.to_string()),
                of: layer.name.to_string(),
            },
            None if layer.is_root => Origin::Root(self.name_of(layer.home).to_string()),
            None => Origin::Argument(layer.name.to_string()),
        };
        Said {
            now,
            text: raw.to_owned() + &slice(place),
            value,
            origin,
            when,
            place,
        }
    }

    /// A condition of the program, for one that the source doesn't show.
    fn condition(&self, cond: &StyleCond) -> String {
        let width = |name: &str, from: &Option<f64>, below: &Option<f64>| {
            let from = from.map(|from| format!("{name} >= {from}px"));
            let below = below.map(|below| format!("{name} < {below}px"));
            from.into_iter()
                .chain(below)
                .collect::<Vec<_>>()
                .join(" && ")
        };
        let list = |parts: &[StyleCond], between: &str| {
            let parts: Vec<_> = parts
                .iter()
                .map(|part| self.condition(part))
                .filter(|text| !text.is_empty())
                .collect();
            parts.join(between)
        };
        match cond {
            StyleCond::Interaction(what) => what.name().to_owned(),
            StyleCond::Dark => "dark".to_owned(),
            StyleCond::ReducedMotion => "reduced_motion".to_owned(),
            StyleCond::CanHover => "can_hover".to_owned(),
            StyleCond::SelfWidth(from, below) => width("self.width", from, below),
            StyleCond::WindowWidth(from, below) => width("window.width", from, below),
            StyleCond::Code(code) if matches!(code.expr.kind, ExprKind::Token(_)) => String::new(),
            StyleCond::Code(code) => self.workspace.sources().slice(code.expr.span).to_owned(),
            StyleCond::Not(inner) => format!("!({})", self.condition(inner)),
            StyleCond::All(parts) => list(parts, " && "),
            StyleCond::Any(parts) => list(parts, " || "),
        }
    }

    /// The tokens, properties and states that a value is made from, with what they are now.
    pub fn uses(&mut self, node: NodeId, home: CompId, value: &Expr) -> Vec<Used> {
        let mut tokens: Vec<TokenId> = Vec::new();
        let mut cells: Vec<CellId> = Vec::new();
        read_from(&self.program, value, &mut tokens, &mut cells);
        let mut used: Vec<Used> = cells
            .into_iter()
            .filter_map(|cell| self.cell(node, home, cell))
            .collect();
        used.extend(tokens.into_iter().filter_map(|token| self.token(token)));
        used
    }

    fn token(&mut self, token: TokenId) -> Option<Used> {
        let program = self.program.clone();
        let name = program.tokens[token].name;
        if is_hidden(&program, token) {
            return None;
        }
        let theme = &program.themes[self.theme?];
        let value = self.stage.session().token(name.as_str());
        let place = theme
            .spans
            .get(token)
            .copied()
            .filter(|span| *span != Span::default());
        Some(Used {
            kind: "token",
            name: name.to_string(),
            value: value.map(|value| told(&program, program.tokens[token].ty, &value)),
            of: format!("the theme {}", theme.name),
            text: place.and_then(|place| self.text(place)),
            place,
        })
    }

    /// A cell of a component that a view reads: where a property has its value from, or where a state is declared.
    fn cell(&mut self, node: NodeId, home: CompId, id: CellId) -> Option<Used> {
        let program = self.program.clone();
        let cell = program.comps[home].cells.get(id)?;
        let kind = match &cell.kind {
            CellKind::Prop => "property",
            CellKind::State(_) => "state",
            CellKind::Computed(_) | CellKind::Let(_) => "computed",
            CellKind::Async { .. } | CellKind::LastValue(_) => "loaded value",
            CellKind::Context(_) => "context",
            CellKind::Service(..) => "state of a service",
            CellKind::Item | CellKind::Bound | CellKind::SlotParam => "item",
            CellKind::SelfWidth => "width",
            CellKind::SelfHeight => "height",
            CellKind::SelfIs(_) => "interaction",
            CellKind::Environment(_) => "fact",
        };
        let window = self.stage.session().window();
        let value = self
            .stage
            .session()
            .runtime()
            .cell_for(window, node, home, id);
        let is_fact = kind == "fact";
        let mut place = Some(cell.span).filter(|span| !is_fact && *span != Span::default());
        let mut text = None;
        let name = cell.name;
        if matches!(cell.kind, CellKind::Prop)
            && let Some(call) = self.call_around(node, home)
        {
            let written = self.own(&call, name);
            match written.first() {
                Some(written) => {
                    place = Some(written.value);
                    text = self.text(written.value);
                }
                None => text = Some("not given".to_owned()),
            }
        }
        Some(Used {
            kind,
            name: name.to_string(),
            value: value.and_then(|value| self.told(cell.ty, &value)),
            of: match is_fact {
                true => "the window".to_owned(),
                false => self.name_of(home).to_string(),
            },
            text,
            place,
        })
    }

    /// A value of the program as it would be written there, if it has a form outside.
    pub fn told(&self, ty: TyId, value: &mosaic_interp::Value) -> Option<String> {
        Data::of(&self.program, ty, value).map(|value| told(&self.program, ty, &value))
    }

    /// What is written about a property of a component at a call of it.
    pub fn own(&self, call: &Layer, name: Symbol) -> Vec<Written> {
        let theme = self.theme.map(|theme| self.program.themes[theme].name);
        let called = Called {
            span: call.span,
            name: call.name.as_str(),
            first: self.first(call),
            theme: theme.as_ref().map(|theme| theme.as_str()),
        };
        said::at_call(self.workspace, called, &|given| name == given)
    }

    /// The call of the component in whose code a view is: that of the nearest view around it that is the outermost one of it.
    fn call_around(&mut self, node: NodeId, comp: CompId) -> Option<Layer> {
        let mut at = Some(node);
        while let Some(node) = at {
            let mut layers = self.layers(node).into_iter();
            if let Some(found) = layers.find(|layer| layer.comp == Some(comp)) {
                return Some(found);
            }
            at = self.stage.session().scene().parent(node);
        }
        None
    }

    /// What is written at a place, in one line, if it isn't long.
    pub fn text(&self, place: Span) -> Option<String> {
        let text = self.workspace.sources().slice(place);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty() && text.chars().count() <= 80).then_some(text)
    }
}

/// The property of a component with this name.
pub(super) fn property(comp: &Component, name: &str) -> Option<CellId> {
    let mut props = comp.props.iter().map(|prop| prop.cell);
    props.find(|cell| comp.cells[*cell].name == name)
}

/// The entries of a layer for a property, the strongest first, with what the scene says about each.
fn entries<'l>(
    program: &Program,
    styles: &mut Styles,
    layer: &'l Layer,
    prop: PropId,
    said: &mut dyn Iterator<Item = (bool, Value)>,
) -> Vec<Entry<'l>> {
    let base = layer.attrs().iter().map(|attr| (None, attr));
    let rules = layer
        .rules()
        .iter()
        .flat_map(|rule| rule.attrs.iter().map(move |attr| (Some(rule), attr)));
    let all: Vec<_> = base
        .chain(rules)
        .filter(|(_, attr)| attr.prop == prop)
        .collect();
    if all.is_empty() {
        return Vec::new();
    }
    let mut left = layer.count(program, styles, prop, None);
    let mut entries = Vec::with_capacity(all.len());
    for (rule, attr) in all.into_iter().rev() {
        // A value that is always `none`, or a condition that never holds, isn't in the style.
        let is_there = left > 0 && layer.count(program, styles, prop, Some((rule, attr))) > 0;
        let now = if is_there {
            left -= 1;
            said.next()
        } else {
            None
        };
        entries.push(Entry {
            value: &attr.value.expr,
            cond: rule.map(|rule| &rule.cond),
            now,
        });
    }
    // Should there be more than were found, the layers below still have to get their own.
    said.take(left).for_each(drop);
    entries
}

/// The tokens and cells that code reads itself. A token that the checker has made from others stands for its code.
fn read_from(program: &Program, code: &Expr, tokens: &mut Vec<TokenId>, cells: &mut Vec<CellId>) {
    each_expr(code, &mut |expr| match expr.kind {
        ExprKind::Token(token) => match &program.tokens[token].derived {
            Some(derived) => read_from(program, derived, tokens, cells),
            None if !tokens.contains(&token) => tokens.push(token),
            None => {}
        },
        ExprKind::Cell(cell) if !cells.contains(&cell) => cells.push(cell),
        _ => {}
    });
}

/// Whether a token stands for what a theme says with `use`. Nobody can write its name.
fn is_hidden(program: &Program, token: TokenId) -> bool {
    program.tokens[token].name.as_str().starts_with("use.")
}

/// A value as it would be written, with the unit that its type has.
fn told(program: &Program, ty: TyId, value: &Data) -> String {
    let mut ty = program.types.get(ty);
    while let Ty::Optional(inner) = ty {
        ty = program.types.get(*inner);
    }
    let mut value = value;
    while let Data::Some(inner) = value {
        value = inner;
    }
    match (ty, value) {
        (Ty::Dim(Dim::Ratio), Data::Float(part)) => number_of((part * 100.0) as f32) + "%",
        (Ty::Dim(Dim::Duration), Data::Float(time)) => number_of(*time as f32) + "ms",
        (Ty::Dim(dim), Data::Float(size)) => number_of(*size as f32) + dim.name(),
        // Something hidden stands there as a text.
        (Ty::Struct(..), Data::Str(hidden)) => hidden.to_string(),
        _ => value.to_string(),
    }
}

fn by_theme(written: &Written) -> bool {
    written
        .template
        .as_ref()
        .is_some_and(|used| used.theme.is_some())
}

/// Whether a value in the program is from here: the same place, or the argument or default of a parameter of the template.
fn is_from(written: &Written, value: Span) -> bool {
    let inside = |outer: Span| {
        outer.file == value.file && outer.start <= value.start && value.end <= outer.end
    };
    inside(written.value)
        || written
            .template
            .as_ref()
            .is_some_and(|used| inside(used.at) || inside(used.declared))
}

/// Looks for the call or the view at a place of the source.
struct Find {
    span: Span,
    comp: Option<CompId>,
    kind: Option<mosaic_abi::NodeKind>,
    home: Option<CompId>,
    at: Option<CompId>,
    call: Option<(CompId, CompUse)>,
    node: Option<(CompId, Node)>,
}

impl Find {
    fn new(span: Span) -> Self {
        Self {
            span,
            comp: None,
            kind: None,
            home: None,
            at: None,
            call: None,
            node: None,
        }
    }

    fn all(&mut self, program: &Program) {
        for (id, comp) in program.comps.iter_enumerated() {
            self.at = Some(id);
            self.component(comp);
        }
    }

    /// Whether what was found before can stay.
    fn is_known(&self, known: Option<CompId>) -> bool {
        known.is_some() && (known == self.home || self.at != self.home)
    }
}

impl Visitor for Find {
    fn node(&mut self, block: BlockId, node: &Node) {
        let is_it = node.span == self.span && self.kind == Some(node.kind);
        if is_it
            && !self.is_known(self.node.as_ref().map(|(home, _)| *home))
            && let Some(at) = self.at
        {
            let node = Node {
                kind: node.kind,
                comp: None,
                attrs: node.attrs.clone(),
                rules: node.rules.clone(),
                handlers: Vec::new(),
                gestures: Vec::new(),
                is_root: node.is_root,
                children: Vec::new(),
                span: node.span,
            };
            self.node = Some((at, node));
        }
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        if usage.span == self.span
            && self.comp == Some(usage.comp)
            && self.call.is_none()
            && let Some(at) = self.at
        {
            let call = CompUse {
                handlers: Vec::new(),
                outer_handlers: Vec::new(),
                outer_gestures: Vec::new(),
                ..usage.clone()
            };
            self.call = Some((at, call));
        }
        read::walk_comp_use(self, usage);
    }
}
