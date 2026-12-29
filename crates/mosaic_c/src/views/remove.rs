//! Taking away what a frame has, and finding the places of its nodes.

use std::fmt::Write;

use super::frame::Writer;
use super::nodes::{ROOT, node_ref};
use super::plan::{
    ChoicePiece, FrameKind, NodePiece, Piece, ProvidePiece, Provides, UsePiece, Yield,
};
use super::text::Text;

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Takes the contents away, last to first.
    pub(super) fn remove(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        if frame.kind == FrameKind::Shown {
            t.line(&format!("mos_shown_unlink(&{}->shown);", frame.var()));
        }
        if !self.plan.events.is_empty() && self.is_instance() {
            t.line("self->on = NULL;");
        }
        self.remove_contents(&mut t, &frame.views, None);
        t
    }

    /// `on disappear` of the nodes that are always there, last to first.
    pub(super) fn disappears(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        self.nodes_disappear(&mut t, &frame.views, false);
        t
    }

    /// Tells the use that the root is gone, if it is always the same.
    pub(super) fn undressed(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        if self.is_instance() && self.plan.is_dressed && self.frame().yields == Yield::One {
            t.line("if (self->dress) self->dress(self->cx, f, 0);");
        }
        t
    }

    /// Takes a branch away. Its fields are 0 afterwards.
    pub(super) fn remove_branch(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        views: &'v [Piece<'p>],
        is_root: bool,
    ) {
        self.remove_contents(t, views, Some("nodes"));
        self.nodes_disappear(t, views, true);
        if is_root {
            return;
        }
        let nodes = top_nodes(views);
        let text = t.aside(1, |t| {
            for node in nodes {
                t.line(&format!(
                    "mos_node_remove({});",
                    node_ref(&node.name, false)
                ));
            }
        });
        t.braces("if (nodes)", &text);
    }

    /// Takes away everything that is a frame of its own. `nodes` says for a branch whether outermost nodes have to be removed too.
    fn remove_contents(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        views: &'v [Piece<'p>],
        nodes: Option<&str>,
    ) {
        let var = self.frame().var();
        let in_branch = nodes.is_some();
        let with_nodes = nodes.unwrap_or("false");
        for piece in views.iter().rev() {
            match piece {
                Piece::Node(node) => {
                    self.remove_contents(t, &node.children, nodes.map(|_| "false"));
                    for usage in node.layer.gestures.iter().rev().chain(&node.inner) {
                        self.remove_use(t, usage, "false", in_branch);
                    }
                    if in_branch {
                        self.end_spot(t, &node.layer);
                    }
                }
                Piece::Comp(usage) => self.remove_use(t, usage, with_nodes, in_branch),
                Piece::Choice(choice) => {
                    let name = self.named(&format!("{}_remove", choice.name));
                    t.line(&format!("{name}({var}, {with_nodes});"));
                }
                Piece::For(each) => {
                    self.forget_items(t, each);
                    let kind = if each.lazy { "lazy" } else { "each" };
                    t.line(&format!(
                        "mos_{kind}_remove(&{var}->{}, {with_nodes});",
                        each.name
                    ));
                    if each.lazy {
                        self.end_list(t, each);
                    }
                }
                Piece::Slot(slot) => t.line(&format!(
                    "mos_slot_remove(&{var}->{}, {with_nodes});",
                    slot.name
                )),
                Piece::Provide(provide) => {
                    self.remove_contents(t, &provide.views, nodes);
                    self.nodes_disappear(t, &provide.views, true);
                    self.remove_provided(t, provide, in_branch);
                }
            }
        }
    }

    /// `on disappear` for the nodes of these views that aren't in anything that comes and goes by itself.
    fn nodes_disappear(&mut self, t: &mut Text<'v, 'c, 'p>, views: &'v [Piece<'p>], waits: bool) {
        for piece in views.iter().rev() {
            if let Piece::Node(node) = piece {
                self.nodes_disappear(t, &node.children, waits);
                self.disappear(t, &node.layer, waits);
            }
        }
    }

    pub(super) fn remove_use(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        usage: &'v UsePiece<'p>,
        nodes: &str,
        in_branch: bool,
    ) {
        let field = format!("{}->{}", self.frame().var(), usage.name);
        if let Some(outer) = &usage.outer {
            for gesture in outer.gestures.iter().rev() {
                self.remove_use(t, gesture, "false", true);
            }
        }
        let remove = format!("mos_frame_remove((mos_frame *){field}, {nodes})");
        if in_branch {
            t.line(&format!("{remove}, {field} = NULL;"));
            if let Some(outer) = &usage.outer {
                self.end_spot(t, outer);
            }
        } else {
            t.line(&format!("{remove};"));
        }
    }

    fn remove_provided(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        provide: &ProvidePiece<'p>,
        in_branch: bool,
    ) {
        let field = format!("{}->{}", self.frame().var(), provide.name);
        if let Provides::Service(..) = provide.what {
            let remove = format!("mos_frame_remove((mos_frame *){field}, false)");
            if in_branch {
                t.line(&format!("{remove}, {field} = NULL;"));
            } else {
                t.line(&format!("{remove};"));
            }
        }
    }

    // Places -------------------------------------------------------------------------------------------------------------

    /// `at`, the function that finds the first node from a position on.
    pub(super) fn places(&mut self) -> Option<(String, String)> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        let var = frame.var();
        let mut cases = String::new();
        // Lists of nodes come after the one that they are in, each with an end of its own.
        let mut lists: Vec<(&'v [Piece<'p>], String)> = Vec::new();
        let is_top_known = self.is_instance() && frame.yields == Yield::Changing;
        if !is_top_known {
            lists.push((&frame.views, "return MOS_END;".into()));
        }
        nested(&frame.views, &mut lists);
        let mut goes_on = false;
        for (at, (views, end)) in lists.iter().enumerate() {
            let is_outer = at == 0 && !is_top_known;
            if !is_outer && !has_places(views) {
                continue;
            }
            if is_outer {
                cases.push_str("    case 0:\n");
            }
            if !self.cases(views, var, !is_outer, &mut cases) {
                jump(&mut cases, end);
            }
            // Branches are lists too, which go on behind their `if`.
            self.branch_cases(views, var, &mut cases, &mut goes_on);
        }
        let uses_index = cases.contains("index");
        let text = if cases.is_empty() {
            "  return MOS_END;\n".to_owned()
        } else if goes_on || cases.contains("continue;") {
            format!("  for (;;) switch (pos) {{\n{cases}    default: return MOS_END;\n  }}\n")
        } else {
            format!("  switch (pos) {{\n{cases}  }}\n  return MOS_END;\n")
        };
        t.out = text;
        let mut others = vec!["pos"];
        if !uses_index {
            others.push("index");
        }
        let name = self.named("at");
        let start = self.start(&mut t, "f", &others);
        self.add(
            &format!("static mos_node {name}(mos_frame *f, uint32_t pos, uint32_t index)"),
            &start,
            t,
        );
        Some(("at".into(), name))
    }

    /// The cases for the views in a list, each falling through to the next. Ends after the first node, behind which nobody asks.
    /// `is_ended` is whether something ended before the list, so that only a `case` gets into it.
    fn cases(&self, views: &[Piece<'p>], var: &str, mut is_ended: bool, out: &mut String) -> bool {
        for piece in views {
            match piece {
                Piece::Node(node) => {
                    let place = self.node_text(node);
                    if !is_ended {
                        jump(out, &format!("return {place};"));
                        is_ended = true;
                    }
                }
                Piece::Comp(usage) => {
                    out.push_str(&format!("    case {}:\n", usage.pos));
                    is_ended = false;
                    let field = format!("{var}->{}", usage.name);
                    out.push_str(&format!(
                        "      if ({field}) {{\n        mos_node node = mos_node_first(&{field}->inst.frame);\n        if (node) return node;\n      }}\n"
                    ));
                    out.push_str("      MOS_FALLTHROUGH;\n");
                    if super::plan::yield_of(self.views.cx, usage.usage.comp, &mut Vec::new())
                        != Yield::One
                    {
                        out.push_str(&format!("    case {}:\n", usage.pos + 1));
                    }
                }
                Piece::Choice(choice) => {
                    out.push_str(&format!("    case {}:\n", choice.pos));
                    is_ended = false;
                    self.choice_case(choice, var, out);
                    out.push_str(&format!(
                        "      MOS_FALLTHROUGH;\n    case {}:\n",
                        choice.pos + 1
                    ));
                }
                Piece::For(each) => {
                    let list = if each.lazy { ".each" } else { "" };
                    out.push_str(&format!(
                        "    case {}: {{\n      mos_node node = mos_each_at(&{var}->{}{list}, index);\n      if (node) return node;\n      index = 0; // of another list\n      MOS_FALLTHROUGH;\n    }}\n    case {}:\n",
                        each.pos, each.name, each.pos + 1
                    ));
                    is_ended = false;
                }
                Piece::Slot(slot) => {
                    out.push_str(&format!(
                        "    case {}: {{\n      mos_node node = mos_node_first({var}->{}.shown);\n      if (node) return node;\n      MOS_FALLTHROUGH;\n    }}\n    case {}:\n",
                        slot.pos, slot.name, slot.pos + 1
                    ));
                    is_ended = false;
                }
                Piece::Provide(provide) => {
                    if is_ended && has_places(&provide.views) || !is_ended {
                        is_ended = self.cases(&provide.views, var, is_ended, out);
                    }
                }
            }
        }
        is_ended
    }

    /// What an `if` or `match` shows first, if anything.
    fn choice_case(&self, choice: &ChoicePiece<'p>, var: &str, out: &mut String) {
        for (i, branch) in choice.branches.iter().enumerate() {
            let test = format!("      if ({var}->{} == {}) ", choice.name, i + 1);
            match first(&branch.views) {
                None => {}
                Some(First::Node(node)) => {
                    out.push_str(&format!("{test}return {};\n", self.node_text(node)));
                }
                Some(First::At(pos)) => {
                    out.push_str(&format!("{test}{{ pos = {pos}; continue; }}\n"));
                }
            }
        }
    }

    /// Where a node is kept.
    pub(super) fn node_text(&self, node: &NodePiece<'p>) -> String {
        if self.has_root() && self.is_top(node) {
            ROOT.to_owned()
        } else {
            node_ref(&node.name, false)
        }
    }

    /// The cases for what is in the branches of these views.
    fn branch_cases(&self, views: &[Piece<'p>], var: &str, out: &mut String, goes_on: &mut bool) {
        for piece in views {
            match piece {
                Piece::Choice(choice) => {
                    for branch in &choice.branches {
                        if has_places(&branch.views) {
                            *goes_on = true;
                            if !self.cases(&branch.views, var, true, out) {
                                jump(out, &format!("pos = {}; continue;", choice.pos + 1));
                            }
                        }
                        self.branch_cases(&branch.views, var, out, goes_on);
                    }
                }
                Piece::Provide(provide) => self.branch_cases(&provide.views, var, out, goes_on),
                _ => {}
            }
        }
    }

    /// Whether a node is the outermost one of the frame, always or in one of the branches.
    fn is_top(&self, node: &NodePiece<'p>) -> bool {
        fn has(views: &[Piece], name: &str) -> bool {
            views.iter().any(|piece| match piece {
                Piece::Node(top) => top.name == name,
                Piece::Provide(provide) => has(&provide.views, name),
                Piece::Choice(choice) => choice.branches.iter().any(|b| has(&b.views, name)),
                _ => false,
            })
        }
        has(&self.frame().views, &node.name)
    }

    /// `nodes`, which goes through the outermost nodes.
    pub(super) fn outermost(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        self.each_node(&mut t, &frame.views);
        if t.out.is_empty() {
            t.line("MOS_UNUSED(each);");
        }
        t
    }

    fn each_node(&self, t: &mut Text<'v, 'c, 'p>, views: &[Piece<'p>]) {
        let var = self.frame().var();
        for piece in views {
            match piece {
                Piece::Node(node) => t.line(&format!("each({});", self.node_text(node))),
                Piece::Comp(usage) => t.line(&format!(
                    "mos_frame_nodes((mos_frame *){var}->{}, each);",
                    usage.name
                )),
                Piece::Choice(choice) => {
                    let mut is_first = true;
                    for (i, branch) in choice.branches.iter().enumerate() {
                        let text = t.aside(1, |t| self.each_node(t, &branch.views));
                        if text.is_empty() {
                            continue;
                        }
                        let word = if is_first { "if" } else { "else if" };
                        is_first = false;
                        t.braces(
                            &format!("{word} ({var}->{} == {})", choice.name, i + 1),
                            &text,
                        );
                    }
                }
                Piece::For(each) => {
                    let list = if each.lazy { ".each" } else { "" };
                    t.line(&format!(
                        "mos_each_nodes(&{var}->{}{list}, each);",
                        each.name
                    ));
                }
                Piece::Slot(slot) => t.line(&format!(
                    "mos_frame_nodes({var}->{}.shown, each);",
                    slot.name
                )),
                Piece::Provide(provide) => self.each_node(t, &provide.views),
            }
        }
    }
}

/// Ends a list of cases with a statement that leaves it.
fn jump(cases: &mut String, how: &str) {
    if let Some(rest) = cases.strip_suffix("      MOS_FALLTHROUGH;\n") {
        cases.truncate(rest.len());
    }
    _ = writeln!(cases, "      {how}");
}

/// The first thing in a list that can have a node.
enum First<'a, 'p> {
    Node(&'a NodePiece<'p>),
    At(u32),
}

fn first<'a, 'p>(views: &'a [Piece<'p>]) -> Option<First<'a, 'p>> {
    views.iter().find_map(|piece| match piece {
        Piece::Node(node) => Some(First::Node(node)),
        Piece::Comp(usage) => Some(First::At(usage.pos)),
        Piece::Choice(choice) => Some(First::At(choice.pos)),
        Piece::For(each) => Some(First::At(each.pos)),
        Piece::Slot(slot) => Some(First::At(slot.pos)),
        Piece::Provide(provide) => first(&provide.views),
    })
}

/// Whether somebody can ask for a place in this list.
fn has_places(views: &[Piece]) -> bool {
    views.iter().any(|piece| match piece {
        Piece::Node(_) => false,
        Piece::Provide(provide) => has_places(&provide.views),
        _ => true,
    })
}

/// The lists in nodes, also in those of branches.
fn nested<'a, 'p>(views: &'a [Piece<'p>], out: &mut Vec<(&'a [Piece<'p>], String)>) {
    for piece in views {
        match piece {
            Piece::Node(node) => {
                out.push((&node.children, "return 0;".into()));
                nested(&node.children, out);
            }
            Piece::Choice(choice) => {
                for branch in &choice.branches {
                    nested(&branch.views, out);
                }
            }
            Piece::Provide(provide) => nested(&provide.views, out),
            _ => {}
        }
    }
}

/// The outermost nodes that are there as long as these views are.
fn top_nodes<'a, 'p>(views: &'a [Piece<'p>]) -> Vec<&'a NodePiece<'p>> {
    let mut found = Vec::new();
    for piece in views {
        match piece {
            Piece::Node(node) => found.push(node),
            Piece::Provide(provide) => found.extend(top_nodes(&provide.views)),
            _ => {}
        }
    }
    found
}
