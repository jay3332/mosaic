//! What the uses of components in the whole program need of them.

use mosaic_abi::{EventId, PropId};
use mosaic_base::Idx;
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, CompId, CompUse, Component, FuncBody, HandlerEvent, Node,
    Provided, Rule, View,
};

use super::plan::{Yield, yield_of};
use crate::context::Cx;
use crate::exports::Exports;
use crate::maps::HashSet;

/// What the uses of components need of them.
#[derive(Default)]
pub(crate) struct Facts {
    /// Properties that somebody leaves out.
    pub omitted: HashSet<(CompId, CellId)>,
    /// Components whose use wants to know the root view as soon as it is there. See [`is_dressed`].
    pub dressed: HashSet<CompId>,
    /// Code looks at values of the theme, or whether it is a dark one.
    pub sees_theme: bool,
    pub named: Named,
}

/// Which views somebody can look for with `focus.to`. Nothing, when no code does it.
#[derive(Default)]
pub(crate) struct Named {
    is_used: bool,
    /// Components whose root view can get an `id` in their own code, or in that of components that are their root view.
    inside: HashSet<CompId>,
    /// Components that get one from somebody who uses them.
    outside: HashSet<CompId>,
}

fn gives_id(attrs: &[Attr], rules: &[Rule]) -> bool {
    let is_id = |attr: &Attr| attr.prop == PropId::Id;
    attrs.iter().any(is_id) || rules.iter().any(|rule| rule.attrs.iter().any(is_id))
}

impl Named {
    fn of(cx: &Cx) -> Self {
        use mosaic_ir::visit::{Visitor, read};
        let program = cx.program;
        let mut named = Self {
            is_used: program.funcs.iter().any(|func| {
                matches!(&func.body, FuncBody::Intrinsic(name) if mosaic_ir::intrinsics::normalized(name.as_str()) == "focus.to")
            }),
            ..Self::default()
        };
        if !named.is_used {
            return named;
        }
        struct Find(HashSet<CompId>);
        impl Visitor for Find {
            fn comp_use(&mut self, u: &CompUse) {
                if gives_id(&u.outer, &u.outer_rules) {
                    self.0.insert(u.comp);
                }
                read::walk_comp_use(self, u);
            }
        }
        let mut find = Find(HashSet::default());
        read::walk_program(&mut find, program);
        named.outside = find.0;
        loop {
            let before = named.inside.len() + named.outside.len();
            for (id, comp) in program.comps.iter_enumerated() {
                for root in roots(comp) {
                    let has = match root {
                        View::Node(node) => gives_id(&node.attrs, &node.rules),
                        View::Comp(u) => {
                            gives_id(&u.outer, &u.outer_rules) || named.inside.contains(&u.comp)
                        }
                        _ => false,
                    };
                    if has {
                        named.inside.insert(id);
                    }
                    if let View::Comp(u) = root
                        && named.outside.contains(&id)
                    {
                        named.outside.insert(u.comp);
                    }
                }
            }
            if named.inside.len() + named.outside.len() == before {
                return named;
            }
        }
    }

    /// Whether `focus.to` in a component could find this node of its code. `root_of` is the component whose root view it is.
    pub fn node(&self, node: &Node, root_of: Option<CompId>) -> bool {
        self.is_used
            && (gives_id(&node.attrs, &node.rules)
                || root_of.is_some_and(|comp| self.outside.contains(&comp)))
    }

    /// The same for the root view of a component that it uses.
    pub fn usage(&self, usage: &CompUse, root_of: Option<CompId>) -> bool {
        self.is_used
            && (gives_id(&usage.outer, &usage.outer_rules)
                || self.inside.contains(&usage.comp)
                || root_of.is_some_and(|comp| self.outside.contains(&comp)))
    }
}

/// Whether what a use adds to the root view needs a function, because the root view can be another one later, or because something happens in it
/// that has a place in the order.
pub(crate) fn needs_dress(cx: &Cx, named: &Named, usage: &CompUse) -> bool {
    let is_one = yield_of(cx, usage.comp, &mut Vec::new()) == Yield::One;
    let has_outer = !usage.outer.is_empty()
        || !usage.outer_rules.is_empty()
        || !usage.outer_handlers.is_empty()
        || !usage.outer_gestures.is_empty();
    let hears_end =
        (usage.outer_handlers.iter()).any(|h| h.event == HandlerEvent::Scene(EventId::Disappear));
    has_outer && (!is_one || hears_end || !usage.outer_gestures.is_empty())
        || !is_one && named.usage(usage, None)
}

/// Looks at the uses of all components.
pub(crate) fn facts(cx: &Cx, exports: Option<&Exports>) -> Facts {
    use mosaic_ir::visit::{Visitor, read};
    struct Find<'c, 'p>(&'c Cx<'p>, Facts);
    impl Find<'_, '_> {
        fn look(&mut self, comp: CompId, props: impl Iterator<Item = CellId>) {
            let given: Vec<CellId> = props.collect();
            for prop in &self.0.program.comps[comp].props {
                if !given.contains(&prop.cell) {
                    self.1.omitted.insert((comp, prop.cell));
                }
            }
        }
    }
    impl Visitor for Find<'_, '_> {
        fn comp_use(&mut self, u: &CompUse) {
            self.look(u.comp, u.props.iter().map(|(cell, _)| *cell));
            if needs_dress(self.0, &self.1.named, u) {
                self.1.dressed.insert(u.comp);
            }
            read::walk_comp_use(self, u);
        }
        fn provided(&mut self, p: &Provided) {
            self.look(p.comp, p.props.iter().map(|(cell, _)| *cell));
            read::walk_provided(self, p);
        }
        fn expr(&mut self, e: &mosaic_ir::Expr) {
            if let mosaic_ir::ExprKind::MakeService(comp, props) = &e.kind {
                self.look(*comp, props.iter().map(|(cell, _)| *cell));
            }
            read::walk_expr(self, e);
        }
    }
    let program = cx.program;
    let mut find = Find(
        cx,
        Facts {
            named: Named::of(cx),
            ..Facts::default()
        },
    );
    read::walk_program(&mut find, program);
    // Services of the whole program and the main components of windows are made without anyone who gives something.
    for service in &program.services {
        if let Some(comp) = service.default {
            find.look(comp, std::iter::empty());
        }
    }
    // Other programs give what they want.
    for comp in exports.into_iter().flat_map(|exports| &exports.comps) {
        find.look(*comp, std::iter::empty());
    }
    let mut facts = find.1;
    facts.sees_theme = program.comps.iter_enumerated().any(|(id, comp)| {
        let is_dark = |kind: &CellKind| matches!(kind, CellKind::Environment(n) if n == "dark");
        comp.cells.iter().any(|c| is_dark(&c.kind)) || super::codes::uses_of(cx, id).theme
    });
    // The root view of a component can be another component. Whoever is told of the first one has to hear of the second one.
    loop {
        let before = facts.dressed.len();
        for (id, comp) in program.comps.iter_enumerated() {
            if comp.blocks.is_empty() {
                continue;
            }
            let changes = yield_of(cx, id, &mut Vec::new()) == Yield::Changing;
            let is_dressed = facts.dressed.contains(&id);
            for root in roots(comp) {
                let View::Comp(usage) = root else {
                    continue;
                };
                let root = usage.comp;
                let is_one = yield_of(cx, root, &mut Vec::new()) == Yield::One;
                if is_dressed || changes && !is_one {
                    facts.dressed.insert(root);
                }
            }
        }
        if facts.dressed.len() == before {
            return facts;
        }
    }
}

/// What can be the root view of a component.
fn roots(comp: &Component) -> Vec<&View> {
    let mut found = Vec::new();
    let mut blocks = Vec::new();
    if !comp.blocks.is_empty() {
        blocks.push(BlockId::new(0));
    }
    while let Some(block) = blocks.pop() {
        for view in &comp.blocks[block].views {
            match view {
                View::Comp(_) | View::Node(_) => found.push(view),
                View::If { then, or_else, .. } => {
                    blocks.push(*then);
                    blocks.extend(*or_else);
                }
                View::Match { arms, .. } => blocks.extend(arms.iter().map(|a| a.body)),
                View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                    blocks.push(*body);
                }
                _ => {}
            }
        }
    }
    found
}
