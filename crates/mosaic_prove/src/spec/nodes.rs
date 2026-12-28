//! Lists of views: `children`, `descendants`, `texts`, `images`, `controls`.

use std::rc::Rc;

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_solver::{Formula, Term};

use crate::boxes::{Child, NodeId, RestId};
use crate::exec::Machine;
use crate::math::{Range, is_false, is_true};
use crate::scene::Foreign;
use crate::value::Value;

/// Views in tree order, as far as they are known.
#[derive(Debug, Default)]
pub struct NodeList {
    /// Views that stand for themselves, with when they are in the list.
    pub ones: Vec<(Formula, NodeId)>,
    /// Views that are only known as a whole.
    pub groups: Vec<Group>,
}

/// Any number of views of which only an example is known.
#[derive(Debug)]
pub struct Group {
    /// When there are any.
    pub some: Formula,
    /// How many items there are, if each has the same views.
    pub count: Option<Term>,
    /// The views of one item, with when they are in the list.
    pub like: Vec<(Formula, NodeId)>,
}

/// Which views a list has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Which {
    All,
    Texts,
    Images,
    Controls,
}

impl Machine<'_> {
    /// Whether a node is there if the node around it is.
    fn presence(&mut self, id: NodeId, around: NodeId) -> Formula {
        self.g.node(id).when.clone() & self.is_shown(id, around)
    }

    /// Whether a node that is there is on the screen: a `layout` can hide its children, and a layer can be closed.
    fn is_shown(&mut self, id: NodeId, around: NodeId) -> Formula {
        let mut when = Formula::TRUE;
        if self.g.node(around).kind == NodeKind::Custom {
            let placed = self.g.is_placed(id, around);
            when = placed.unwrap_or_else(|| {
                let why = self.g.cx.note("which children a `layout` shows");
                self.g.cx.loose_truth(why)
            });
        }
        if self.g.node(id).kind == NodeKind::Layer {
            when = when & self.layer_is_open(id);
        }
        when
    }

    /// Whether a layer with `hover_only` is open. Others always are.
    fn layer_is_open(&mut self, id: NodeId) -> Formula {
        let settings = self.scene.nodes[id.0 as usize].settings.clone();
        let hover_only = self.flag(&settings, PropId::HoverOnly);
        if is_false(&hover_only) {
            return Formula::TRUE;
        }
        let path = format!("{}.open", self.scene.nodes[id.0 as usize].path);
        let open = self.outside_value(&path, mosaic_ir::TypeTable::BOOL);
        !hover_only | self.truth(&open)
    }

    /// The nodes directly in a node.
    pub(super) fn children_of(&mut self, id: NodeId) -> NodeList {
        let mut list = NodeList::default();
        for child in self.g.node(id).children.clone() {
            match child {
                Child::One(child) => {
                    if self.g.node(child).kind == NodeKind::Span {
                        continue;
                    }
                    let when = self.presence(child, id);
                    if !is_false(&when) {
                        list.ones.push((when, child));
                    }
                }
                Child::Rest(rest) => {
                    let mut group = self.empty_group(rest);
                    for (node, when) in self.g.rest(rest).like.clone() {
                        let shown = self.is_shown(node, id);
                        group.like.push((when & shown, node));
                    }
                    if group.like.iter().all(|(when, _)| is_true(when)) {
                        let each = group.like.len() as i64;
                        group.count = Some(self.g.rest(rest).count.clone() * each);
                    }
                    list.groups.push(group);
                }
            }
        }
        list
    }

    fn empty_group(&mut self, rest: RestId) -> Group {
        let count = self.g.rest(rest).count.clone();
        Group {
            some: self.g.cx.le(&1.into(), &count),
            count: None,
            like: Vec::new(),
        }
    }

    /// The nodes in a node at any depth.
    pub(super) fn descendants_of(&mut self, id: NodeId, which: Which) -> NodeList {
        let mut list = NodeList::default();
        if which != Which::All {
            // The smallest components are a text or a control themselves.
            self.add(id, &Formula::TRUE, which, None, &mut list);
        }
        self.collect(id, &Formula::TRUE, which, None, &mut list);
        list
    }

    fn collect(
        &mut self,
        id: NodeId,
        when: &Formula,
        which: Which,
        mut group: Option<&mut Vec<(Formula, NodeId)>>,
        list: &mut NodeList,
    ) {
        let direct = self.children_of(id);
        for (there, child) in direct.ones {
            let there = when.clone() & there;
            self.add(child, &there, which, group.as_deref_mut(), list);
            self.collect(child, &there, which, group.as_deref_mut(), list);
        }
        for inner in direct.groups {
            if let Some(group) = &mut group {
                // A group in an item of a group: one of its items is part of what one item is like.
                for (there, child) in inner.like {
                    let there = when.clone() & &inner.some & there;
                    self.add(child, &there, which, Some(group), list);
                    self.collect(child, &there, which, Some(group), list);
                }
                continue;
            }
            let some = when.clone() & inner.some;
            let mut like = Vec::new();
            for (there, child) in inner.like {
                self.add(child, &there, which, Some(&mut like), list);
                self.collect(child, &there, which, Some(&mut like), list);
            }
            if !like.is_empty() {
                list.groups.push(Group {
                    some,
                    count: None,
                    like,
                });
            }
        }
    }

    fn add(
        &mut self,
        id: NodeId,
        there: &Formula,
        which: Which,
        group: Option<&mut Vec<(Formula, NodeId)>>,
        list: &mut NodeList,
    ) {
        let seen = &self.scene.nodes[id.0 as usize];
        if seen.foreign == Foreign::NotFollowed {
            let what = "what is in a component that is too deep inside";
            self.outside_if(there.clone(), what);
        }
        let is_text = self.scene.nodes[id.0 as usize].foreign == Foreign::No;
        let kind = self.g.node(id).kind;
        let belongs = match which {
            Which::All => Formula::TRUE,
            Which::Texts => Formula::from(is_text && kind == NodeKind::Text),
            Which::Images => {
                Formula::from(is_text && matches!(kind, NodeKind::Image | NodeKind::Icon))
            }
            Which::Controls => self.is_control(id),
        };
        let when = there.clone() & belongs;
        if is_false(&when) {
            return;
        }
        match group {
            Some(group) => group.push((when, id)),
            None => list.ones.push((when, id)),
        }
    }

    /// A `TextInput`, or something with a handler for `click` or a `href`.
    pub(super) fn is_control(&mut self, id: NodeId) -> Formula {
        let seen = &self.scene.nodes[id.0 as usize];
        if seen.foreign != Foreign::No {
            return Formula::FALSE;
        }
        let clicks = seen.handlers.iter().any(|h| h.0 == EventId::Click);
        if clicks || self.g.node(id).kind == NodeKind::TextInput {
            return Formula::TRUE;
        }
        self.has_href(id)
    }

    pub(super) fn has_href(&mut self, id: NodeId) -> Formula {
        self.scene.nodes[id.0 as usize]
            .settings
            .is_set(PropId::Href)
    }

    /// A list as a value: an ordinary one if it is known.
    pub(super) fn node_list(&mut self, nodes: NodeList) -> Value {
        if nodes.groups.is_empty() && nodes.ones.iter().all(|(when, _)| is_true(when)) {
            return Value::list(nodes.ones.iter().map(|(_, id)| Value::Node(*id)).collect());
        }
        Value::Nodes(Rc::new(nodes))
    }

    /// How many views a list has.
    pub(crate) fn count_nodes(&mut self, nodes: &NodeList) -> Term {
        let mut count = Term::zero();
        for (when, _) in &nodes.ones {
            count += self.g.cx.only_if(when, 1.into());
        }
        for group in &nodes.groups {
            count += match &group.count {
                Some(count) => self.g.cx.only_if(&group.some, count.clone()),
                None => {
                    let why = self.g.cx.note("how many views the items of a list have");
                    let count = self.g.cx.loose_int(why, Range::from(0));
                    self.g.cx.only_if(&group.some, count)
                }
            };
        }
        count
    }

    /// The view at a position of a list that has it.
    pub(crate) fn node_at(&mut self, nodes: &NodeList, at: &Term) -> Value {
        // Groups are between the others, and how many views they have isn't always known.
        let mut before = Term::zero();
        let mut found = Vec::new();
        for (when, id) in &nodes.ones {
            let index = before.clone() + self.in_groups_before(nodes, *id);
            let here = when.clone() & self.g.cx.eq(&index, at);
            if !is_false(&here) {
                found.push((here, *id));
            }
            before += self.g.cx.only_if(when, 1.into());
        }
        let mut result = Value::Void;
        for group in &nodes.groups {
            for (when, id) in &group.like {
                // Any of them, as far as is known.
                let why = self.g.cx.note("which item of a list this is");
                let this = group.some.clone() & when & self.g.cx.loose_truth(why);
                result = self.join(&this, Value::Node(*id), result);
            }
        }
        for (here, id) in found.into_iter().rev() {
            result = self.join(&here, Value::Node(id), result);
        }
        result
    }

    /// How many views of the groups of a list come before a view.
    fn in_groups_before(&mut self, nodes: &NodeList, id: NodeId) -> Term {
        let mut before = Term::zero();
        for group in &nodes.groups {
            // Nodes are numbered in tree order.
            if group.like.first().is_some_and(|(_, first)| *first < id) {
                before += self.count_nodes(&NodeList {
                    ones: Vec::new(),
                    groups: vec![Group {
                        some: group.some.clone(),
                        count: group.count.clone(),
                        like: Vec::new(),
                    }],
                });
            }
        }
        before
    }

    /// Position among the children of the node around it.
    pub(super) fn index_of(&mut self, id: NodeId) -> Term {
        let Some(parent) = self.g.node(id).parent else {
            return Term::zero();
        };
        let mut before = Term::zero();
        for child in self.g.node(parent).children.clone() {
            match child {
                Child::One(child) if child == id => return before,
                Child::One(child) => {
                    if self.g.node(child).kind == NodeKind::Span {
                        continue;
                    }
                    let when = self.presence(child, parent);
                    before += self.g.cx.only_if(&when, 1.into());
                }
                Child::Rest(rest) => {
                    let like = self.g.rest(rest).like.clone();
                    let mut group = self.empty_group(rest);
                    if like.iter().any(|(node, _)| *node == id) {
                        let why = self.g.cx.note("the `index` of an item in between");
                        return before + self.g.cx.loose_int(why, Range::from(0));
                    }
                    if like.iter().all(|(_, when)| is_true(when)) {
                        group.count = Some(self.g.rest(rest).count.clone() * like.len() as i64);
                    }
                    let nodes = NodeList {
                        ones: Vec::new(),
                        groups: vec![group],
                    };
                    before += self.count_nodes(&nodes);
                }
            }
        }
        before
    }
}
