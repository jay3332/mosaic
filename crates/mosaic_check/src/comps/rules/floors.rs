//! A component that fills a `Row` is still at least as wide as its content. So `self.width` can't decide how wide that is: a child
//! with `width: self.width / 2 + 10px` would keep the row's other children from ever getting their space back.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    Attr, CellId, Code, CompId, CompUse, Component, Expr, ExprKind, FuncId, Node, Program, Rule,
    Ty, View,
};

use super::labels::roots;
use super::sizes::{Axis, Layer, call_layer, cond_needs_size, fills, leads_to, needs_size};
use super::walk::{Look, Steps, blocks_of, parts};
use crate::checker::Checker;
use crate::hash::{Map, Set};

/// What makes the content of a view wider, besides its children and its limits.
const WIDENS: [PropId; 9] = [
    PropId::PadStart,
    PropId::PadEnd,
    PropId::BorderStart,
    PropId::BorderEnd,
    PropId::Gap,
    PropId::Columns,
    PropId::Font,
    PropId::Text,
    PropId::Overflow,
];

/// The names of the cases that a value can be, as far as it says. Others are left out.
fn cases(program: &Program, e: &Expr, found: &mut Vec<&'static str>) {
    match &e.kind {
        ExprKind::Variant(case, _) => {
            if let Ty::Enum(id, _) = program.types.get(e.ty) {
                found.push(program.enums[*id].cases[*case as usize].name.as_str());
            }
        }
        ExprKind::If(_, then, or_else) => {
            cases(program, then, found);
            or_else.iter().for_each(|e| cases(program, e, found));
        }
        ExprKind::Match(_, arms) => arms.iter().for_each(|arm| cases(program, &arm.body, found)),
        ExprKind::Block(_, Some(e)) | ExprKind::Some(e) | ExprKind::Convert(_, e) => {
            cases(program, e, found);
        }
        ExprKind::Global(id) => cases(program, &program.globals[*id].value.expr, found),
        _ => {}
    }
}

/// The value of a property, and whether it is always one of these cases.
fn is_always(program: &Program, attrs: &[Attr], prop: PropId, names: &[&str]) -> bool {
    let Some(attr) = attrs.iter().find(|a| a.prop == prop) else {
        return false;
    };
    let mut found = Vec::new();
    cases(program, &attr.value.expr, &mut found);
    !found.is_empty() && found.iter().all(|name| names.contains(name))
}

/// Whether a view says itself how narrow it can get, without asking its content.
fn has_least(program: &Program, attrs: &[Attr], rules: &[Rule]) -> bool {
    let is_set = attrs.iter().any(|a| a.prop == PropId::MinWidth);
    let mut all = attrs.iter().chain(rules.iter().flat_map(|r| &r.attrs));
    is_set
        && all.all(|a| {
            a.prop != PropId::MinWidthSize
                || is_always(
                    program,
                    std::slice::from_ref(a),
                    a.prop,
                    &["length", "part"],
                )
        })
}

/// Looks for something in the content of a component that needs its width, and decides the least width of the content.
struct Content<'p> {
    program: &'p Program,
    comp: &'p Component,
    /// The functions whose views were looked at for this root view. They can show each other.
    followed: Set<FuncId>,
}

/// What a view says about its least width by itself.
enum Own {
    /// It needs `self.width` here.
    Needs(Span),
    /// It doesn't, and what is inside doesn't matter.
    Fixed,
    /// What is inside matters.
    Open,
}

impl Content<'_> {
    fn needs(&self, code: &Code) -> bool {
        needs_size(self.comp, code, Axis::X)
    }

    /// The value for one of these properties that needs the width, or that only holds for some widths.
    fn value(&self, attrs: &[Attr], rules: &[Rule], props: &[PropId]) -> Option<Span> {
        let is_one = |a: &&Attr| props.contains(&a.prop);
        let mut plain = attrs.iter().filter(is_one);
        let of_rules = rules.iter().flat_map(|rule| {
            let depends = cond_needs_size(self.comp, &rule.cond, Axis::X);
            let set = rule.attrs.iter().filter(is_one);
            set.filter(move |a| depends || self.needs(&a.value))
        });
        plain
            .find(|a| self.needs(&a.value))
            .or_else(|| of_rules.into_iter().next())
            .map(|a| a.value.expr.span)
    }

    fn own(&self, attrs: &[Attr], rules: &[Rule], in_box: bool) -> Own {
        let has = |prop| attrs.iter().any(|a| a.prop == prop);
        // Where a child has a cell for itself, a least width that is written wins over the content.
        if in_box && has_least(self.program, attrs, rules) && !has(PropId::Width) {
            return match self.value(attrs, rules, &[PropId::MinWidth]) {
                Some(span) => Own::Needs(span),
                None => Own::Fixed,
            };
        }
        let limits = [PropId::Width, PropId::MinWidth, PropId::MaxWidth];
        if let Some(span) = self.value(attrs, rules, &limits) {
            return Own::Needs(span);
        }
        let changes = rules
            .iter()
            .any(|r| r.attrs.iter().any(|a| a.prop == PropId::Width));
        if !changes && is_always(self.program, attrs, PropId::Width, &["length"]) {
            return Own::Fixed;
        }
        Own::Open
    }

    fn views(&mut self, views: &[View], in_box: bool) -> Option<Span> {
        views.iter().find_map(|view| self.view(view, in_box))
    }

    fn view(&mut self, view: &View, in_box: bool) -> Option<Span> {
        let choice = match view {
            View::Node(node) => return self.node(node, in_box),
            View::Comp(usage) => {
                return match self.own(&usage.outer, &usage.outer_rules, in_box) {
                    Own::Needs(span) => Some(span),
                    Own::Fixed => None,
                    Own::Open => self.inside_call(usage),
                };
            }
            View::Slot { value, .. } | View::If { cond: value, .. } | View::Match { value, .. } => {
                Some(value)
            }
            View::For { iter, .. } => Some(iter),
            View::ProvideContext { .. } | View::ProvideService { .. } => None,
        };
        if let Some(choice) = choice.filter(|choice| self.needs(choice)) {
            return Some(choice.expr.span);
        }
        let mut found = None;
        blocks_of(view, &mut |block, _| {
            if found.is_none() {
                found = self.views(&self.comp.blocks[block].views, in_box);
            }
        });
        found
    }

    fn node(&mut self, node: &Node, in_box: bool) -> Option<Span> {
        // It isn't in the layout of what it stands in.
        if node.kind == NodeKind::Layer {
            return None;
        }
        match self.own(&node.attrs, &node.rules, in_box) {
            Own::Needs(span) => Some(span),
            Own::Fixed => None,
            Own::Open => self.inside(node),
        }
    }

    /// The same for what is in the box of a node.
    fn inside(&mut self, node: &Node) -> Option<Span> {
        let (attrs, rules) = (&node.attrs, &node.rules);
        let always = |prop, names: &[&str]| {
            let changes = rules.iter().any(|r| r.attrs.iter().any(|a| a.prop == prop));
            !changes && is_always(self.program, attrs, prop, names)
        };
        // What scrolls sideways or is cut takes no space.
        if node.kind == NodeKind::Scroll && always(PropId::Axis, &["horizontal", "both"]) {
            return self.value(attrs, rules, &[PropId::BorderStart, PropId::BorderEnd]);
        }
        let is_cut =
            matches!(node.kind, NodeKind::Text) && always(PropId::Overflow, &["ellipsis", "clip"]);
        let widens = match is_cut {
            true => &WIDENS[..4],
            false => &WIDENS[..],
        };
        if let Some(span) = self.value(attrs, rules, widens) {
            return Some(span);
        }
        match node.kind {
            NodeKind::Text | NodeKind::Canvas => return None,
            // Equal columns are as wide as there is room for.
            NodeKind::Grid if always(PropId::Columns, &["count"]) => return None,
            _ => {}
        }
        let in_call = node.comp.as_ref().and_then(|usage| self.inside_call(usage));
        let in_box = matches!(node.kind, NodeKind::Box | NodeKind::Grid);
        in_call.or_else(|| self.views(&node.children, in_box))
    }

    /// The same for what a component is given.
    fn inside_call(&mut self, usage: &CompUse) -> Option<Span> {
        if let Some(span) = self.value(&usage.outer, &usage.outer_rules, &WIDENS) {
            return Some(span);
        }
        usage.props.iter().find_map(|(_, code)| {
            if self.needs(code) {
                return Some(code.expr.span);
            }
            let look = Look::onward(self.program, &code.expr, &mut self.followed);
            let mut blocks = look.blocks.iter();
            blocks.find_map(|block| self.views(&self.comp.blocks.get(*block)?.views, false))
        })
    }

    /// The same for the whole content, with the root view that it is in. One with a least width of its own doesn't ask its content.
    fn whole(&mut self) -> Vec<(Span, Span)> {
        let program = self.program;
        let has_least = |attrs: &[Attr], rules: &[Rule]| has_least(program, attrs, rules);
        let views = roots(self.comp);
        let needs = |view: &View| {
            self.followed.clear();
            match view {
                View::Node(node) if !has_least(&node.attrs, &node.rules) => {
                    Some((self.inside(node)?, node.span))
                }
                View::Comp(usage) if !has_least(&usage.outer, &usage.outer_rules) => {
                    Some((self.inside_call(usage)?, usage.span))
                }
                _ => None,
            }
        };
        let mut found: Vec<_> = views.into_iter().filter_map(needs).collect();
        found.sort_by_key(|(at, _)| at.start);
        found
    }
}

/// Finds the components that stand in a row.
struct Rows<'p> {
    program: &'p Program,
    found: Vec<(&'p Component, &'p CompUse)>,
    slots: Set<(CompId, CellId)>,
    /// The calls of each component, with the one that they are in, if somebody has asked.
    calls: Option<Map<CompId, Calls<'p>>>,
}

type Calls<'p> = Vec<(CompId, &'p CompUse)>;

impl<'p> Rows<'p> {
    fn children(&mut self, id: CompId, views: &'p [View]) {
        let comp = &self.program.comps[id];
        for view in views {
            match view {
                View::Comp(usage) => self.found.push((comp, usage)),
                View::Slot { value, .. } => {
                    if let ExprKind::Cell(cell) = value.expr.kind
                        && self.slots.insert((id, cell))
                    {
                        self.given(id, cell);
                    }
                }
                _ => blocks_of(view, &mut |block, _| {
                    self.children(id, &comp.blocks[block].views);
                }),
            }
        }
    }

    /// The views that calls of a component pass for one of its properties.
    fn given(&mut self, id: CompId, cell: CellId) {
        let program = self.program;
        let calls = self.calls.get_or_insert_with(|| calls_of_each(program));
        for (user, usage) in calls.get(&id).cloned().unwrap_or_default() {
            for (_, code) in usage.props.iter().filter(|(of, _)| *of == cell) {
                let mut look = Look::new(program);
                look.view(&code.expr);
                for block in look.blocks {
                    if let Some(block) = program.comps[user].blocks.get(block) {
                        self.children(user, &block.views);
                    }
                }
            }
        }
    }
}

fn calls_of_each(program: &Program) -> Map<CompId, Calls<'_>> {
    let mut calls: Map<CompId, Calls<'_>> = Map::default();
    for (user, comp) in program.comps.iter_enumerated() {
        let blocks: Vec<_> = comp.blocks.indices().collect();
        for usage in parts(comp, &blocks).comps {
            calls.entry(usage.comp).or_default().push((user, usage));
        }
    }
    calls
}

/// Whether a call shares the space of its row without saying how narrow it can get, and shows `of`. `layers` are the calls that lead to
/// `id`, the outermost first.
fn is_open<'p>(
    program: &'p Program,
    id: CompId,
    of: CompId,
    is_shown: bool,
    layers: &mut Vec<Layer<'p>>,
    steps: &Steps,
) -> bool {
    let comp = &program.comps[id];
    let is_shown = is_shown || id == of;
    // One that shows itself without end has another message.
    if layers.len() > program.comps.len() + 1 || !steps.next() {
        return false;
    }
    roots(comp).into_iter().any(|view| {
        let is_found = match view {
            View::Node(node) => {
                layers.push(Layer {
                    comp,
                    attrs: &node.attrs,
                    rules: &node.rules,
                    span: node.span,
                });
                is_shown && shares(program, layers)
            }
            View::Comp(usage) => {
                layers.push(call_layer(comp, usage));
                is_open(program, usage.comp, of, is_shown, layers, steps)
            }
            _ => return false,
        };
        layers.pop();
        is_found
    })
}

fn shares(program: &Program, layers: &[Layer<'_>]) -> bool {
    if layers.iter().any(|l| has_least(program, l.attrs, l.rules)) {
        return false;
    }
    // The outermost one that says something wins.
    for layer in layers {
        let is_weight = |a: &Attr| {
            let mut found = Vec::new();
            cases(program, &a.value.expr, &mut found);
            found.contains(&"weight")
        };
        let mut own = layer
            .attrs
            .iter()
            .chain(layer.rules.iter().flat_map(|r| &r.attrs));
        if own.any(|a| {
            a.prop == PropId::Fill && fills(&a.value) || a.prop == PropId::Width && is_weight(a)
        }) {
            return true;
        }
        if layer.attrs.iter().any(|a| a.prop == PropId::Width) {
            return false;
        }
    }
    false
}

impl Checker<'_> {
    /// Reports components that use `self.width` for something that makes them wider in a `Row`.
    pub(super) fn floors(&mut self) {
        let mut wide = Vec::new();
        for of in self.comps.indices() {
            let info = &self.comps[of];
            let mut sizes = info.sizes.iter();
            let used = sizes.find(|(name, _)| name.as_str().ends_with(Axis::X.word()));
            let Some((_, at)) = used.filter(|_| !info.is_broken) else {
                continue;
            };
            let mut content = Content {
                program: &self.program,
                comp: &self.program.comps[of],
                followed: Set::default(),
            };
            let is_reported = |at: Span| {
                self.diagnostics
                    .iter()
                    .any(|d| d.code == "layout.cyclic" && d.span == at)
            };
            let needs = content.whole();
            if !needs.is_empty() && !is_reported(*at) {
                wide.push((of, *at, needs));
            }
        }
        if wide.is_empty() {
            return;
        }
        let program = &self.program;
        let mut rows = Rows {
            program,
            found: Vec::new(),
            slots: Set::default(),
            calls: None,
        };
        for (id, comp) in program.comps.iter_enumerated() {
            let blocks: Vec<_> = comp.blocks.indices().collect();
            for node in parts(comp, &blocks).nodes {
                if matches!(node.kind, NodeKind::Row | NodeKind::Flow) {
                    rows.children(id, &node.children);
                }
            }
        }
        let mut found = Vec::new();
        for (of, at, needs) in wide {
            let mut calls = rows.found.iter();
            let call = calls.find(|(comp, usage)| {
                let mut layers = vec![call_layer(comp, usage)];
                leads_to(program, usage.comp, of)
                    && is_open(program, usage.comp, of, false, &mut layers, &Steps::new())
            });
            if let Some((_, usage)) = call {
                found.push(self.widens(of, at, &needs, usage.span));
            }
        }
        found
            .into_iter()
            .for_each(|diagnostic| self.report(diagnostic));
    }

    fn widens(&self, of: CompId, at: Span, needs: &[(Span, Span)], call: Span) -> Diagnostic {
        let name = self.comps[of].name;
        let edits = needs
            .iter()
            .map(|(_, root)| self.one_more_argument(*root, "min_width: 0px"));
        Diagnostic::error(
            "layout.cyclic",
            at,
            format!("`self.width` is only known if the width of `{name}` doesn't depend on what it shows"),
        )
        .label(needs[0].0, "this needs `self.width`, and decides how much space the content takes")
        .label(
            self.name_at(call),
            "this shares a line with others, and gets at least the space that its content takes",
        )
        .fix_edits(FixStatus::Likely, "let it be narrower than its content", edits.collect())
    }
}
