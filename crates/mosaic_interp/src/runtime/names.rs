//! Names for instances that stay the same when the program is changed: paths of components, such as `App/List/["a"]/Row`.
//!
//! Views and blocks around a component aren't part of its path, so wrapping it in a `Column` or an `if` doesn't rename it. If a component has
//! several calls of another one, they are numbered from the second on, in the order of the source: `Row#2`. Items of a `for` go by their key,
//! or by their position if there is none. A service has the name of the service, not that of the implementation: `service clock`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use mosaic_ir::CompId;

use super::Runtime;
use crate::Value;
use crate::instance::Scope;
use crate::plan::{CompPlan, NodePlan, UsePlan, ViewPlan};
use crate::views::NodeView;

/// Remembers what names need.
#[derive(Default)]
pub(crate) struct Names {
    /// Calls that aren't the first one of a component, by component and address of the call.
    calls: RefCell<HashMap<CompId, Numbers<UsePlan>>>,
    /// The same for views of the scene, by their kind.
    nodes: RefCell<HashMap<CompId, Numbers<NodePlan>>>,
}

type Numbers<T> = HashMap<*const T, usize>;

/// What a block of a `for` keeps, once somebody wants names.
#[derive(Default)]
struct ItemName(String);

impl Runtime {
    /// From now on, items know their names. What is already there has none.
    pub(crate) fn want_names(&mut self) {
        self.names.get_or_insert_default();
    }

    /// Notes which item a new block of a `for` shows.
    #[inline]
    pub(super) fn name_item(&self, block: &Rc<Scope>, at: usize, key: Option<&Value>) {
        if self.names.is_some() {
            block.native(|name: &mut ItemName| {
                name.0 = match key {
                    Some(key) => format!("{key:?}"),
                    None => at.to_string(),
                }
            });
        }
    }

    /// The path of an instance: its component and everything that it is shown in.
    pub(crate) fn path_of(&self, instance: &Rc<Scope>) -> String {
        let mut steps = Vec::new();
        let mut at = Some(instance.clone());
        while let Some(scope) = at {
            steps.extend(match &scope.inst {
                Some(_) => Some(self.name_of(&scope)),
                None => item_name(&scope),
            });
            at = scope.above.borrow().upgrade();
        }
        steps.reverse();
        steps.join("/")
    }

    /// The path of the instance whose code a block has, and which items the block is about.
    pub(crate) fn home_of(&self, block: &Rc<Scope>) -> String {
        let mut items = Vec::new();
        let mut at = Some(block);
        while let Some(scope) = at.filter(|scope| scope.inst.is_none()) {
            items.extend(item_name(scope));
            at = scope.outer.as_ref();
        }
        items.push(self.path_of(block.instance()));
        items.reverse();
        items.join("/")
    }

    /// The last step of the path of an instance.
    fn name_of(&self, instance: &Scope) -> String {
        let comp = &self.program.comps[instance.plan.comp];
        if let Some(service) = instance.plan.implements {
            return format!("service {}", self.program.services[service].name);
        }
        let name = comp.name.as_str();
        let root = instance.inst().root.as_ref();
        let number = root.and_then(|root| {
            // Views that functions give have no place in the source of the component.
            let (usage, site) = (root.usage.as_ref()?, root.site.as_ref()?);
            self.number_of(&site.plan, usage)
        });
        match number {
            Some(number) => format!("{name}#{number}"),
            None => name.to_owned(),
        }
    }

    /// Which call it is, if it isn't the first one of its component in the component that has it.
    fn number_of(&self, plan: &Rc<CompPlan>, usage: &Rc<UsePlan>) -> Option<usize> {
        let mut calls = self.names.as_ref()?.calls.borrow_mut();
        let calls = calls.entry(plan.comp).or_insert_with(|| {
            let (mut found, mut rest) = (Vec::new(), Vec::new());
            each_view(plan, &mut |view| calls_in(view, &mut found, &mut rest));
            found.sort_by_key(|usage| (usage.span.file, usage.span.start));
            numbers(found, |usage| self.program.comps[usage.comp].name)
        });
        calls.get(&Rc::as_ptr(usage)).copied()
    }

    /// A name for a view of the scene that stays the same in the same way: the component whose code has it, and which one it is there.
    pub(crate) fn node_path(&self, view: &NodeView) -> Option<String> {
        let plan = view.plan.as_ref()?;
        let comp = &view.scope.plan;
        let mut nodes = self.names.as_ref()?.nodes.borrow_mut();
        let nodes = nodes.entry(comp.comp).or_insert_with(|| {
            let (mut found, mut rest) = (Vec::new(), Vec::new());
            each_view(comp, &mut |view| calls_in(view, &mut rest, &mut found));
            found.sort_by_key(|node| (node.span.file, node.span.start));
            numbers(found, |node| node.kind)
        });
        let (home, kind) = (self.home_of(&view.scope), plan.kind.name());
        Some(match nodes.get(&Rc::as_ptr(plan)) {
            Some(number) => format!("{home}/{kind}#{number}"),
            None => format!("{home}/{kind}"),
        })
    }
}

/// The step for a block of a `for`.
fn item_name(block: &Scope) -> Option<String> {
    let name = block.native(|name: &mut ItemName| name.0.clone());
    (!name.is_empty()).then(|| format!("[{name}]"))
}

fn each_view<'a>(plan: &'a CompPlan, f: &mut impl FnMut(&'a ViewPlan)) {
    for block in &plan.blocks {
        block.views.iter().for_each(&mut *f);
    }
}

/// Counts what has the same name, in this order. The first one of each isn't in the result.
fn numbers<T, N: Eq + Hash>(found: Vec<&Rc<T>>, name: impl Fn(&T) -> N) -> Numbers<T> {
    let mut counts: HashMap<N, usize> = HashMap::new();
    let mut numbers = HashMap::new();
    for one in found {
        let count = counts.entry(name(one)).or_default();
        *count += 1;
        if *count > 1 {
            numbers.insert(Rc::as_ptr(one), *count);
        }
    }
    numbers
}

/// The calls of components and the nodes in a view, but not in blocks inside of it.
fn calls_in<'a>(
    view: &'a ViewPlan,
    calls: &mut Vec<&'a Rc<UsePlan>>,
    nodes: &mut Vec<&'a Rc<NodePlan>>,
) {
    match view {
        ViewPlan::Comp(usage) => {
            calls.push(usage);
            calls.extend(usage.outer.iter().flat_map(|outer| &outer.gestures));
        }
        ViewPlan::Node(node) => {
            nodes.push(node);
            calls.extend(&node.inner);
            calls.extend(&node.layer.gestures);
            for child in &node.children {
                calls_in(child, calls, nodes);
            }
        }
        _ => {}
    }
}
