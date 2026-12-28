//! Controls that nobody can name: a button with only a picture, and a list to choose from, without a `label`.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Const, Expr, ExprKind,
    FuncId, Handler, HandlerEvent, Node, Program, Rule, TypeTable, View,
};

use super::lists::{is_unnamed_call, is_unnamed_node};
use super::walk::{Look, attr, blocks_of, parts};
use crate::checker::Checker;
use crate::hash::{Map, Set};

/// Where the name of a control can come from.
#[derive(Clone, PartialEq, Default, Debug)]
struct Name {
    /// There is something that is or can be a name.
    has_one: bool,
    /// Properties of the component that have it, in order.
    props: Vec<CellId>,
}

impl Name {
    const FOUND: Self = Self {
        has_one: true,
        props: Vec::new(),
    };
    fn add(&mut self, other: Self) {
        self.has_one |= other.has_one;
        for prop in other.props {
            if let Err(at) = self.props.binary_search(&prop) {
                self.props.insert(at, prop);
            }
        }
    }
    fn is_empty(&self) -> bool {
        !self.has_one && self.props.is_empty()
    }
}

/// What users of a component see of its names.
#[derive(Clone, Default, Debug)]
struct Seen {
    /// The different names of controls that can be its root view.
    roots: Vec<Name>,
    /// All text in it.
    text: Name,
}

/// Adds a name if it isn't there. Components that show the same one in two ways would double the names with each step.
fn add_new(names: &mut Vec<Name>, name: Name) {
    if !names.contains(&name) {
        names.push(name);
    }
}

/// The names in all components.
struct Names<'p> {
    program: &'p Program,
    seen: Map<CompId, Seen>,
    /// The functions that were followed for the value that is looked at. One in itself adds nothing.
    followed: Set<FuncId>,
    /// The defaults around what is looked at. One in itself adds nothing either.
    defaults: Vec<*const Code>,
}

/// Whether a component can be a picture for whoever uses it, so that its label is a part of a name around it.
fn can_be_picture(program: &Program, id: CompId, seen: &mut Set<CompId>) -> bool {
    if !seen.insert(id) {
        return false;
    }
    roots(&program.comps[id])
        .into_iter()
        .any(|view| match view {
            View::Node(node) => matches!(node.kind, NodeKind::Image | NodeKind::Icon),
            View::Comp(usage) => can_be_picture(program, usage.comp, seen),
            _ => true,
        })
}

/// What a value of a text or label says.
fn words(comp: &Component, e: &Expr) -> Name {
    match &e.kind {
        ExprKind::Const(Const::Str(text)) if text.as_str().trim().is_empty() => Name::default(),
        ExprKind::None => Name::default(),
        ExprKind::Cell(cell) if matches!(comp.cells[*cell].kind, CellKind::Prop) => Name {
            has_one: false,
            props: vec![*cell],
        },
        ExprKind::Some(e) | ExprKind::Convert(_, e) | ExprKind::Field(e, 0) => words(comp, e),
        ExprKind::Struct(parts) => match parts.first() {
            Some(first) => words(comp, first),
            None => Name::default(),
        },
        ExprKind::If(_, then, Some(or_else)) => {
            let mut name = words(comp, then);
            name.add(words(comp, or_else));
            name
        }
        _ => Name::FOUND,
    }
}

fn is_control(kind: Option<NodeKind>, attrs: &[Attr], rules: &[Rule], on: &[Handler]) -> bool {
    let has_link = attr(attrs, rules, PropId::Href);
    kind == Some(NodeKind::TextInput)
        || on
            .iter()
            .any(|h| h.event == HandlerEvent::Scene(EventId::Click))
        || has_link.is_some_and(|code| !matches!(code.expr.kind, ExprKind::None))
}

/// Whether nobody hears of something that Tab still goes to.
fn is_decorative(attrs: &[Attr]) -> bool {
    let has = |prop, value: &dyn Fn(&Const) -> bool| {
        let mut all = attrs.iter().filter(|a| a.prop == prop);
        all.any(|a| matches!(&a.value.expr.kind, ExprKind::Const(c) if value(c)))
    };
    let yes = |c: &Const| *c == Const::Bool(true);
    has(PropId::Hidden, &yes)
        && !has(PropId::Inert, &yes)
        && !has(PropId::TabIndex, &|c| matches!(c, Const::Int(n) if *n < 0))
}

/// Whether people who only hear the program never hear of it.
fn is_hidden(attrs: &[Attr]) -> bool {
    let is_true = |a: &Attr| matches!(a.value.expr.kind, ExprKind::Const(Const::Bool(true)));
    let mut out = attrs
        .iter()
        .filter(|a| matches!(a.prop, PropId::Hidden | PropId::Inert));
    out.any(is_true)
}

/// What stands inside of views that are hidden from people who only hear the program.
#[derive(Default)]
struct Unheard {
    /// How many such views are around what is looked at.
    depth: usize,
    blocks: Set<BlockId>,
    nodes: Set<*const Node>,
    comps: Set<*const CompUse>,
}

impl Unheard {
    fn of(comp: &Component) -> Self {
        let mut found = Self::default();
        // A block comes after the one that it is in.
        for (id, block) in comp.blocks.iter_enumerated() {
            found.depth = usize::from(found.blocks.contains(&id));
            for view in &block.views {
                found.view(id, view);
            }
        }
        found
    }
}

impl Visitor for Unheard {
    fn node(&mut self, block: BlockId, node: &Node) {
        if self.depth > 0 {
            self.nodes.insert(node);
        }
        let hides = usize::from(is_hidden(&node.attrs));
        self.depth += hides;
        read::walk_node(self, block, node);
        self.depth -= hides;
    }

    fn comp_use(&mut self, usage: &CompUse) {
        if self.depth > 0 {
            self.comps.insert(usage);
        }
        let hides = usize::from(is_hidden(&usage.outer));
        self.depth += hides;
        read::walk_comp_use(self, usage);
        self.depth -= hides;
    }

    fn block_id(&mut self, id: &BlockId) {
        if self.depth > 0 {
            self.blocks.insert(*id);
        }
    }
}

/// The views that can be the root of a component.
pub(super) fn roots(comp: &Component) -> Vec<&View> {
    let mut found = Vec::new();
    let mut open = vec![BlockId(0)];
    while let Some(block) = open.pop() {
        let Some(block) = comp.blocks.get(block) else {
            continue;
        };
        for view in &block.views {
            match view {
                View::Node(_) | View::Comp(_) => found.push(view),
                View::For { .. } | View::Slot { .. } => {}
                _ => blocks_of(view, &mut |block, _| open.push(block)),
            }
        }
    }
    found
}

impl Names<'_> {
    fn comp(&mut self, id: CompId) -> Seen {
        if let Some(seen) = self.seen.get(&id) {
            return seen.clone();
        }
        // A component in itself adds nothing.
        self.seen.insert(id, Seen::default());
        // What it shows doesn't depend on where somebody asked first.
        let followed = std::mem::take(&mut self.followed);
        let defaults = std::mem::take(&mut self.defaults);
        let program = self.program;
        let comp = &program.comps[id];
        let mut seen = Seen::default();
        if !comp.blocks.is_empty() {
            seen.text = self.block(comp, BlockId(0));
        }
        for view in roots(comp) {
            match view {
                View::Node(node) => {
                    if is_control(Some(node.kind), &node.attrs, &node.rules, &node.handlers) {
                        let name = self.node(comp, node);
                        add_new(&mut seen.roots, name);
                    }
                }
                View::Comp(usage) => {
                    for name in self.controls(comp, usage) {
                        add_new(&mut seen.roots, name);
                    }
                }
                _ => {}
            }
        }
        (self.followed, self.defaults) = (followed, defaults);
        self.seen.insert(id, seen.clone());
        seen
    }

    /// The names of the controls that a call of a component can make at its root.
    fn controls(&mut self, around: &Component, usage: &CompUse) -> Vec<Name> {
        let label = attr(&usage.outer, &usage.outer_rules, PropId::Label);
        let label = label.map(|code| words(around, &code.expr));
        let is_one = is_control(
            None,
            &usage.outer,
            &usage.outer_rules,
            &usage.outer_handlers,
        );
        let inner = self.comp(usage.comp);
        if is_hidden(&usage.outer) {
            return Vec::new();
        }
        let mut names = Vec::new();
        for root in &inner.roots {
            let name = match &label {
                Some(label) => label.clone(),
                None => self.given(around, usage, root),
            };
            add_new(&mut names, name);
        }
        if is_one && names.is_empty() {
            names.push(match label {
                Some(label) => label,
                None => self.given(around, usage, &inner.text),
            });
        }
        names
    }

    /// What a name in a component is for a call, with its arguments.
    fn given(&mut self, around: &Component, usage: &CompUse, name: &Name) -> Name {
        let mut found = Name {
            has_one: name.has_one,
            props: Vec::new(),
        };
        let program = self.program;
        for prop in &name.props {
            if found.has_one {
                break;
            }
            if let Some((_, code)) = usage.props.iter().find(|(cell, _)| cell == prop) {
                let value = self.value(around, code);
                found.add(value);
                continue;
            }
            let of = &program.comps[usage.comp];
            let default = of.props.iter().find(|p| p.cell == *prop);
            if let Some(code) = default.and_then(|p| p.default.as_ref())
                && !self.defaults.contains(&std::ptr::from_ref(code))
            {
                self.defaults.push(code);
                let value = self.value(of, code);
                self.defaults.pop();
                found.has_one |= !value.is_empty();
            }
        }
        found
    }

    /// The text in the value of a property: a view, a string or a label.
    fn value(&mut self, comp: &Component, code: &Code) -> Name {
        let ty = &self.program.types;
        let is_view = |ty| {
            matches!(ty, mosaic_ir::Ty::View)
                || matches!(ty, mosaic_ir::Ty::Func { ret, .. } if ret == TypeTable::VIEW)
        };
        let of = ty.get(code.expr.ty);
        let below = match of {
            mosaic_ir::Ty::Optional(inner) => ty.get(*inner),
            other => other,
        };
        if is_view(below.clone()) {
            return self.shown(comp, &code.expr);
        }
        words(comp, &code.expr)
    }

    /// The text in what an expression shows.
    fn shown(&mut self, comp: &Component, e: &Expr) -> Name {
        if let ExprKind::Cell(cell) = &e.kind
            && matches!(comp.cells[*cell].kind, CellKind::Prop)
        {
            return Name {
                has_one: false,
                props: vec![*cell],
            };
        }
        let is_outermost = self.followed.is_empty();
        let look = Look::onward(self.program, e, &mut self.followed);
        let mut name = Name {
            has_one: look.passed,
            props: Vec::new(),
        };
        if !look.passed {
            for block in look.blocks {
                name.add(self.block(comp, block));
            }
            for usage in &look.comps {
                name.add(self.usage(comp, usage));
            }
        }
        if is_outermost {
            self.followed.clear();
        }
        name
    }

    fn block(&mut self, comp: &Component, block: BlockId) -> Name {
        let mut name = Name::default();
        for view in &comp.blocks[block].views {
            name.add(self.view(comp, view));
        }
        name
    }

    fn view(&mut self, comp: &Component, view: &View) -> Name {
        match view {
            // What is in a layer, like a tooltip, isn't the name of what the layer is attached to.
            View::Node(node) if is_hidden(&node.attrs) || node.kind == NodeKind::Layer => {
                Name::default()
            }
            View::Node(node) => self.inside(comp, node),
            View::Comp(usage) => self.usage(comp, usage),
            View::Slot { value, .. } => self.shown(comp, &value.expr),
            _ => {
                let mut name = Name::default();
                blocks_of(view, &mut |block, _| name.add(self.block(comp, block)));
                name
            }
        }
    }

    /// The label of a node, or the text in it.
    fn node(&mut self, comp: &Component, node: &Node) -> Name {
        let mut name = self.inside(comp, node);
        if let Some(code) = attr(&node.attrs, &node.rules, PropId::Label) {
            name.add(words(comp, &code.expr));
        }
        name
    }

    /// What a node adds to the name of a control around it: its text. The label counts for pictures alone.
    fn inside(&mut self, comp: &Component, node: &Node) -> Name {
        let mut name = Name::default();
        let is_picture = matches!(node.kind, NodeKind::Image | NodeKind::Icon);
        for prop in [PropId::Label, PropId::Text] {
            if (prop == PropId::Text || is_picture)
                && let Some(code) = attr(&node.attrs, &node.rules, prop)
            {
                name.add(words(comp, &code.expr));
            }
        }
        // What somebody types is no name.
        if node.kind != NodeKind::TextInput {
            for child in &node.children {
                name.add(self.view(comp, child));
            }
        }
        if let Some(usage) = &node.comp {
            name.add(self.usage(comp, usage));
        }
        name
    }

    fn usage(&mut self, comp: &Component, usage: &CompUse) -> Name {
        if is_hidden(&usage.outer) {
            return Name::default();
        }
        if let Some(label) = attr(&usage.outer, &usage.outer_rules, PropId::Label)
            && can_be_picture(self.program, usage.comp, &mut Set::default())
        {
            return words(comp, &label.expr);
        }
        let inner = self.comp(usage.comp).text;
        self.given(comp, usage, &inner)
    }
}

/// What has no name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Control,
    /// The texts in it are those of its rows.
    List,
}

/// A call without a name for the control that it makes.
struct Bare {
    of: CompId,
    what: What,
    /// The component with the call, if the call is its root.
    root_of: Option<CompId>,
    span: Span,
}

impl Checker<'_> {
    pub(super) fn labels(&mut self) {
        let program = &self.program;
        let mut names = Names {
            program,
            seen: Map::default(),
            followed: Set::default(),
            defaults: Vec::new(),
        };
        let mut wrong: Vec<(What, Span)> = Vec::new();
        let mut decorative: Vec<Span> = Vec::new();
        // Controls at the root of a component can also get their label where it is used.
        let mut bare_roots: Vec<(CompId, What, Span)> = Vec::new();
        let mut bare: Vec<Bare> = Vec::new();
        let mut labeled: Set<CompId> = Set::default();
        let mut under: Vec<(CompId, CompId)> = Vec::new();
        for (id, comp) in program.comps.iter_enumerated() {
            let info = &self.comps[id];
            if info.is_broken || self.is_known_right(info.module) {
                continue;
            }
            let blocks: Vec<BlockId> = comp.blocks.indices().collect();
            let all = parts(comp, &blocks);
            let unheard = Unheard::of(comp);
            // What is missing in a copy is missing in the component that it was made from.
            let copy_of = self.comps[id].copy_of;
            for node in all.nodes {
                if node.is_root && attr(&node.attrs, &node.rules, PropId::Label).is_some() {
                    labeled.extend(copy_of);
                }
                if copy_of.is_none()
                    && is_control(Some(node.kind), &node.attrs, &node.rules, &node.handlers)
                    && is_decorative(&node.attrs)
                {
                    decorative.push(node.span);
                }
                if copy_of.is_some()
                    || is_hidden(&node.attrs)
                    || unheard.nodes.contains(&std::ptr::from_ref(node))
                {
                    continue;
                }
                let what = if is_unnamed_node(comp, node) {
                    What::List
                } else if is_control(Some(node.kind), &node.attrs, &node.rules, &node.handlers)
                    && names.node(comp, node).is_empty()
                {
                    What::Control
                } else {
                    continue;
                };
                match node.is_root {
                    true => bare_roots.push((id, what, node.span)),
                    false => wrong.push((what, node.span)),
                }
            }
            let at_root = roots(comp);
            for usage in all.comps {
                let is_root = at_root
                    .iter()
                    .any(|v| matches!(v, View::Comp(u) if std::ptr::eq(&**u, usage)));
                let of = self.comps[usage.comp].copy_of.unwrap_or(usage.comp);
                if is_root {
                    under.push((id, of));
                }
                if attr(&usage.outer, &usage.outer_rules, PropId::Label).is_some() {
                    labeled.insert(of);
                } else if copy_of.is_none()
                    && !is_hidden(&usage.outer)
                    && !unheard.comps.contains(&std::ptr::from_ref(usage))
                {
                    let what = if is_unnamed_call(program, comp, usage) {
                        What::List
                    } else if names.controls(comp, usage).iter().any(Name::is_empty) {
                        What::Control
                    } else {
                        continue;
                    };
                    bare.push(Bare {
                        of,
                        what,
                        root_of: is_root.then_some(id),
                        span: usage.span,
                    });
                }
            }
        }
        // A label for a component is one for the component at its root.
        loop {
            let before = labeled.len();
            for (outer, inner) in &under {
                if labeled.contains(outer) {
                    labeled.insert(*inner);
                }
            }
            if labeled.len() == before {
                break;
            }
        }
        let mut blamed: Set<CompId> = Set::default();
        for (comp, what, span) in bare_roots {
            if !labeled.contains(&comp) {
                blamed.insert(comp);
                wrong.push((what, span));
            }
        }
        // A list of the library that is the root of a component is wrong there, and not at each place where that is used.
        let is_library = |comp: CompId| self.project.is_std(program.comps[comp].span.file);
        bare.retain(|bare| {
            let Some(comp) = bare.root_of.filter(|comp| !labeled.contains(comp)) else {
                return true;
            };
            if bare.what == What::Control || !is_library(bare.of) || is_library(comp) {
                return true;
            }
            blamed.insert(comp);
            wrong.push((bare.what, bare.span));
            false
        });
        loop {
            let before = blamed.len();
            for (outer, inner) in &under {
                if blamed.contains(inner) {
                    blamed.insert(*outer);
                }
            }
            if blamed.len() == before {
                break;
            }
        }
        for of in bare {
            let others_say_it = of.root_of.is_some_and(|comp| labeled.contains(&comp));
            if !blamed.contains(&of.of) && !others_say_it {
                wrong.push((of.what, of.span));
            }
        }
        let not_heard = "this can be used, so it isn't decorative: people who only hear the program would stop at it and hear nothing";
        let label = "put a text inside, or say what it is with `label: \"…\"`";
        let wrong = wrong.into_iter().map(|(what, span)| {
            let (message, note) = match what {
                What::Control => (
                    "this can be used, and has no name for people who only hear the program",
                    label,
                ),
                What::List => (
                    "this list can be used, and has no name for people who only hear the program",
                    "say what is in it with `label: \"…\"`",
                ),
            };
            (span, message, note)
        });
        let decorative = decorative.into_iter().map(|span| (span, not_heard, label));
        for (span, message, note) in wrong.chain(decorative) {
            let name = self.text(span).split(|c: char| !c.is_alphanumeric()).next();
            let name = name.unwrap_or("").to_string();
            let name = Span::new(span.file, span.start, span.start + name.len() as u32);
            self.report(Diagnostic::error("access.no_label", name, message).note(note));
        }
    }
}
