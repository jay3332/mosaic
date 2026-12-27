//! `if` and `match` in views, and what waits for a size.

use mosaic_ir::CellKind;

use super::frame::Writer;
use super::nodes::ROOT;
use super::pieces::Place;
use super::plan::{ChoicePiece, FrameKind, On, Piece};
use super::reads;
use super::text::{Text, not};
use crate::code::value::{Fx, Own, Val, prec};
use crate::code::{Test, tests_of};
use crate::items::{Item, Op};

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    pub(super) fn show_choice(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        choice: &'v ChoicePiece<'p>,
        place: &Place,
    ) {
        let name = self.named(&choice.name);
        let (var, ty) = (self.frame().var(), &self.frame().name);
        let inner = Place {
            parent: place.parent.clone(),
            end: "before".into(),
            is_root: place.is_root,
        };
        let cx = self.views.cx;
        let mut bits = match choice.on {
            On::If(cond) => self.bits(&reads::of(cx, self.plan.id, &cond.expr)),
            On::Match(value, arms) => {
                let mut all = self.bits(&reads::of(cx, self.plan.id, &value.expr));
                for guard in arms.iter().filter_map(|a| a.guard.as_ref()) {
                    all |= self.bits(&reads::of(cx, self.plan.id, &guard.expr));
                }
                all
            }
            On::Size => self.size_bits(),
        };
        if choice.waits {
            bits |= self.size_bits();
        }
        let mut body = Text::new(self.views);
        let mut decide = body.aside(1, |t| self.decide(t, choice, &inner));
        let mut arms = String::new();
        for (i, branch) in choice.branches.iter().enumerate() {
            let text = body.aside(2, |t| {
                if let Some(block) = branch.block {
                    self.lets(t, block);
                }
                self.show_list(t, &branch.views, &inner);
            });
            if !text.is_empty() {
                arms.push_str(&format!("    case {}:\n{text}      break;\n", i + 1));
            }
        }
        let mentions = crate::code::function::mentions;
        let find = format!("before = mos_node_after(f, {});\n", choice.pos);
        if let Some(at) = decide.find(&find) {
            let end = at + find.len();
            if mentions(&arms, "before") || mentions(&decide[end..], "before") {
                body.line("mos_node before = 0;");
            } else {
                let start = decide[..at].rfind('\n').map_or(0, |n| n + 1);
                decide.replace_range(start..end, "");
            }
        }
        let cond = self.changed(bits);
        body.braces(
            &format!(
                "if ({})",
                if bits == 0 {
                    "dirty == UINT32_MAX".into()
                } else {
                    cond
                }
            ),
            &decide,
        );
        if !arms.is_empty() {
            body.line(&format!("switch ({var}->{}) {{", choice.name));
            body.out.push_str(&arms);
            body.line("}");
        }
        t.needs.extend(&body.needs);
        let head = format!("void {name}({ty} *{var}, uint32_t dirty)");
        let contents = self.contents_bits(choice);
        self.leave_choice(choice);
        self.remove_choice(choice, &inner);
        self.function(&head, body, &["dirty"]);
        let all = bits | contents;
        if all == 0 {
            t.line(&format!("if (dirty == UINT32_MAX) {name}({var}, dirty);"));
        } else {
            t.line(&format!("if ({}) {name}({var}, dirty);", self.changed(all)));
        }
    }

    /// The bits that anything in the branches looks at.
    pub(super) fn contents_bits(&self, choice: &ChoicePiece<'p>) -> u32 {
        let mut all = 0;
        for branch in &choice.branches {
            all |= self.bits_of(&branch.views);
            if let Some(block) = branch.block {
                for cell in &self.plan.comp.blocks[block].lets {
                    if let CellKind::Let(code) = &self.plan.comp.cells[*cell].kind {
                        let read = reads::of(self.views.cx, self.plan.id, &code.expr);
                        all |= self.bits(&read);
                    }
                }
            }
        }
        all
    }

    /// The bits that these views look at, with the items of lists in them.
    pub(super) fn bits_of(&self, views: &[Piece<'p>]) -> u32 {
        let (cx, plan) = (self.views.cx, self.plan);
        let mut all = 0;
        super::codes::each_piece(views, &mut |of| {
            all |= match of {
                super::codes::Look::Width => self.size_bits(),
                of => self.bits(&of.reads(cx, plan.id)),
            };
        });
        fn frames(views: &[Piece], look: &mut dyn FnMut(usize)) {
            for piece in views {
                match piece {
                    Piece::For(each) => look(each.frame),
                    Piece::Node(node) => frames(&node.children, look),
                    Piece::Choice(choice) => {
                        choice.branches.iter().for_each(|b| frames(&b.views, look));
                    }
                    Piece::Provide(provide) => frames(&provide.views, look),
                    _ => {}
                }
            }
        }
        frames(views, &mut |frame| all |= plan.bits_in(cx, frame));
        all
    }

    /// Finds the branch that there has to be, and makes its nodes if it is another one.
    pub(super) fn decide(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        choice: &'v ChoicePiece<'p>,
        place: &Place,
    ) {
        let (var, name) = (self.frame().var(), self.named(&choice.name));
        let field = format!("{var}->{}", choice.name);
        t.line(&format!("mos_walk(f, {});", choice.pos));
        let stand_in = choice.branches.len() + 1;
        let waiting = if choice.stand_in.is_some() {
            stand_in
        } else {
            0
        };
        let site = self.site();
        let bound = self.bound_cells(choice);
        // Values that patterns give wait here until the old branch is gone.
        for (cell, name) in &bound {
            let ty = t.ty(self.plan.comp.cells[*cell].ty);
            t.line(&format!("{ty}{name};"));
        }
        let write = |t: &mut Text<'v, 'c, 'p>| match choice.on {
            On::Size => t.line("branch = 1;"),
            On::If(cond) => {
                if choice.branches.len() > 1 {
                    t.line("branch = 2;");
                }
                t.code(&site, cond, &mut |f| {
                    let mut tests = Vec::new();
                    tests_of(&cond.expr, &mut tests);
                    let then = |f: &mut crate::code::Fun<'_, 'p>| {
                        store(f, &site, &bound);
                        f.stmt("branch = 1", Fx::NONE);
                    };
                    f.choose(tests, Box::new(then), None);
                });
            }
            On::Match(value, _) => {
                t.code(&site, value, &mut |f| {
                    let ty = value.expr.ty;
                    let val = f.scrutinee(&value.expr);
                    self.arms(f, &site, choice, 0, &val, ty, &bound);
                });
            }
        };
        if choice.waits {
            t.line(&format!("uint8_t branch = {waiting};"));
            let body = t.aside(1, |t| {
                let has_else = matches!(choice.on, On::If(_)) && choice.branches.len() > 1;
                if waiting != 0 && !matches!(choice.on, On::Size) && !has_else {
                    t.line("branch = 0;");
                }
                write(t);
            });
            t.braces("if (self->has_size)", &body);
        } else if let Some(cond) = self.simple_condition(t, choice, &site) {
            t.line(&format!("uint8_t branch = {cond};"));
        } else {
            t.line("uint8_t branch = 0;");
            write(t);
        }
        // Another branch.
        let body = t.aside(1, |t| {
            if self.can_leave(choice) {
                t.line(&format!("{name}_leave({var});"));
            }
            t.line(&format!("{name}_remove({var}, true);"));
            let needs_before = place.end == "before";
            if needs_before {
                t.line(&format!("before = mos_node_after(f, {});", choice.pos));
            }
            t.line(&format!("{field} = branch;"));
            t.line("dirty = UINT32_MAX;");
            let mut cases = Vec::new();
            for (i, branch) in choice.branches.iter().enumerate() {
                let text = t.aside(1, |t| {
                    for (cell, from) in &bound {
                        if self.plan.comp.cells[*cell].block == branch.block {
                            let ty = self.plan.comp.cells[*cell].ty;
                            let place = site.place(*cell);
                            let flag = site.flag(*cell);
                            let set = self.views.set_new(&mut t.needs, ty, &place, &flag, from);
                            t.line(&format!("{set};"));
                        }
                    }
                    let stales = self.stales_of(choice, i);
                    if stales != 0 {
                        t.line(&format!(
                            "self->inst.frame.stale |= {};",
                            self.plan.bit_names(stales)
                        ));
                    }
                    self.make_branch(t, &branch.views, place);
                });
                if !text.is_empty() {
                    cases.push((i + 1, text));
                }
            }
            if let Some(name) = &choice.stand_in {
                let text = t.aside(1, |t| self.make_stand_in(t, choice, name, place));
                cases.push((stand_in, text));
            }
            for (i, (branch, text)) in cases.iter().enumerate() {
                let is_only = choice.branches.len() == 1 && choice.stand_in.is_none();
                let is_last = i + 1 == cases.len() && cases.len() == choice.branches.len();
                let head = match (i, is_only) {
                    (0, true) => "if (branch)".to_owned(),
                    (0, false) => format!("if (branch == {branch})"),
                    _ if is_last && !choice.waits && matches!(choice.on, On::If(_)) => {
                        "else".to_owned()
                    }
                    _ => format!("else if (branch == {branch})"),
                };
                t.braces(&head, text);
            }
        });
        t.braces(&format!("if (branch != {field})"), &body);
        // The same branch with other values.
        for (i, branch) in choice.branches.iter().enumerate() {
            let text = t.aside(1, |t| {
                for (cell, from) in &bound {
                    if self.plan.comp.cells[*cell].block == branch.block {
                        self.set_bound(t, *cell, from, "dirty");
                    }
                }
            });
            t.braces(&format!("else if (branch == {})", i + 1), &text);
        }
    }

    /// `self->draft ? 1 : 2`, if that is all there is to it.
    pub(super) fn simple_condition(
        &self,
        t: &mut Text<'v, 'c, 'p>,
        choice: &ChoicePiece<'p>,
        site: &super::site::Site<'v, 'c, 'p>,
    ) -> Option<String> {
        let On::If(cond) = choice.on else { return None };
        let mut tests = Vec::new();
        tests_of(&cond.expr, &mut tests);
        if !tests.iter().all(|t| matches!(t, Test::Plain(_))) {
            return None;
        }
        let mut found = None;
        let piece = crate::code::function::piece(
            self.views.cx,
            site,
            Some(self.plan.id),
            cond,
            t.indent,
            &mut |f| {
                let ty = cond.expr.ty;
                found =
                    Some(f.complete(ty, |f| f.wanted(&cond.expr, crate::code::args::Want::Lent)));
            },
        );
        if !piece.aside.is_empty() || piece.aside.is_dead {
            return None;
        }
        t.needs.extend(&piece.needs);
        t.problems.extend(piece.problems);
        let other = if choice.branches.len() > 1 { 2 } else { 0 };
        found.map(|val| format!("{} ? 1 : {other}", val.at(prec::OR)))
    }

    /// The arms of a `match` from one on.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn arms(
        &self,
        f: &mut crate::code::Fun<'_, 'p>,
        site: &super::site::Site<'v, 'c, 'p>,
        choice: &ChoicePiece<'p>,
        at: usize,
        val: &Val,
        ty: mosaic_ir::TyId,
        bound: &[(mosaic_ir::CellId, String)],
    ) {
        let On::Match(_, arms) = choice.on else {
            return;
        };
        let Some(arm) = arms.get(at) else { return };
        let mut tests = vec![Test::Known(
            val.clone().owned_by(match val.own {
                Own::Given | Own::Slot(_) => Own::Lent,
                own => own,
            }),
            ty,
            &arm.pattern,
        )];
        // The guard can look at what the pattern gave, which isn't in its cell yet.
        if let Some(guard) = &arm.guard {
            tests_of(&guard.expr, &mut tests);
        }
        let then = |f: &mut crate::code::Fun<'_, 'p>| {
            store(f, site, bound);
            f.stmt(&format!("branch = {}", at + 1), Fx::NONE);
        };
        let other = |f: &mut crate::code::Fun<'_, 'p>| {
            self.arms(f, site, choice, at + 1, val, ty, bound);
        };
        let is_last = at + 1 == arms.len();
        f.choose(
            tests,
            Box::new(then),
            if is_last { None } else { Some(Box::new(other)) },
        );
    }

    /// The cells that patterns of a choice fill, each with a variable for the new value.
    pub(super) fn bound_cells(&self, choice: &ChoicePiece) -> Vec<(mosaic_ir::CellId, String)> {
        let blocks: Vec<_> = choice.branches.iter().filter_map(|b| b.block).collect();
        let mut names = crate::names::Names::default();
        for name in ["branch", "before", "dirty", "f", "self", "b"] {
            names.reserve(name);
        }
        (self.plan.comp.cells.iter_enumerated())
            .filter(|(_, c)| {
                matches!(c.kind, CellKind::Bound) && c.block.is_some_and(|b| blocks.contains(&b))
            })
            .map(|(cell, c)| {
                let name = crate::names::local(c.name.as_str());
                (cell, names.unique(format!("new_{name}")))
            })
            .collect()
    }

    /// Sets a cell to a value that a variable owns, and notes in `dirty` whether it is another one.
    pub(super) fn set_bound(
        &self,
        t: &mut Text<'v, 'c, 'p>,
        cell: mosaic_ir::CellId,
        from: &str,
        dirty: &str,
    ) {
        let cx = self.views.cx;
        let ty = self.plan.comp.cells[cell].ty;
        let source = super::plan::Source::Cell(cell);
        let (bits, stales) = (
            self.plan.dirty.get(&source).copied().unwrap_or(0),
            self.plan.stales(source),
        );
        let place = self.site().place(cell);
        let mut body = t.aside(1, |t| {
            let set = cx.set(&mut t.needs, ty, &place, from);
            t.line(&format!("{set};"));
            if bits != 0 {
                let names = self.plan.bit_names(bits);
                t.line(&format!("{dirty} |= {names};"));
                // Those that others show were told of what is dirty before this has changed.
                let shows = self.plan.frames.iter().enumerate().any(|(at, f)| {
                    f.kind == FrameKind::Shown
                        && f.up == self.at
                        && self.plan.bits_in(cx, at) & bits != 0
                });
                if shows {
                    let var = self.frame().var();
                    t.line(&format!("mos_shows_changed(&{var}->shows, {names});"));
                }
            }
            if stales != 0 {
                t.line(&format!(
                    "self->inst.frame.stale |= {};",
                    self.plan.bit_names(stales)
                ));
            }
            if let Some(told) = self.plan.tell_kept(&[cell]) {
                t.line(&format!("{told};"));
            }
        });
        let same = cx.op(&mut t.needs, Op::Same, ty, &place, from);
        t.braces(&format!("if ({})", not(&same)), &body);
        body = t.aside(1, |t| {
            if let Some(drop) = cx.drop(&mut t.needs, ty, from) {
                t.line(&format!("{drop};"));
            }
        });
        t.braces("else", &body);
    }

    /// Computed cells that depend on what a branch has.
    pub(super) fn stales_of(&self, choice: &ChoicePiece<'p>, branch: usize) -> u32 {
        let of = &choice.branches[branch];
        let mut all = 0;
        for (cell, c) in self.plan.comp.cells.iter_enumerated() {
            if matches!(c.kind, CellKind::Bound) && c.block == of.block && c.block.is_some() {
                all |= self.plan.stales(super::plan::Source::Cell(cell));
            }
        }
        super::codes::each_provided(&of.views, &mut |pos, _| {
            all |= self.plan.gives.get(&pos).copied().unwrap_or(0);
        });
        all
    }

    /// Makes the nodes of a branch.
    pub(super) fn make_branch(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        views: &'v [Piece<'p>],
        place: &Place,
    ) {
        self.make_list(t, views, &place.parent, &place.end, place.is_root);
        if place.is_root && matches!(root_piece(views), Some(Piece::Node(_))) {
            self.new_root(t);
        }
    }

    /// Makes the box that is there while the size isn't known.
    pub(super) fn make_stand_in(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        choice: &ChoicePiece<'p>,
        name: &str,
        place: &Place,
    ) {
        _ = choice;
        let style = self.views.stand_in(self.plan.id);
        t.need(Item::StandIn(self.plan.id));
        _ = name;
        t.line(&format!(
            "{ROOT} = mos_node_new({}, {}, MOS_NODE_BOX, &{style});",
            place.parent, place.end
        ));
        self.new_root(t);
        if self.tells_root() {
            t.line(&format!(
                "if (self->dress) self->dress(self->cx, f, {ROOT});"
            ));
        }
    }

    /// The function that takes the branch away.
    pub(super) fn remove_choice(&mut self, choice: &'v ChoicePiece<'p>, place: &Place) {
        let (var, ty) = (self.frame().var(), self.frame().name.clone());
        let name = self.named(&format!("{}_remove", choice.name));
        let mut t = Text::new(self.views);
        let mut cases = Vec::new();
        for (i, branch) in choice.branches.iter().enumerate() {
            let text = t.aside(1, |t| {
                self.remove_branch(t, &branch.views, place.is_root);
                if place.is_root && matches!(root_piece(&branch.views), Some(Piece::Node(_))) {
                    self.undress(t);
                    t.line(&format!("if (nodes) mos_node_remove({ROOT});"));
                    t.line(&format!("{ROOT} = 0;"));
                }
            });
            cases.push((i + 1, text));
        }
        if choice.stand_in.is_some() {
            let text = t.aside(1, |t| {
                self.undress(t);
                t.line(&format!("if (nodes) mos_node_remove({ROOT});"));
                t.line(&format!("{ROOT} = 0;"));
            });
            cases.push((choice.branches.len() + 1, text));
        }
        let field = format!("{var}->{}", choice.name);
        let mut is_first = true;
        for (branch, text) in cases {
            if text.is_empty() {
                continue;
            }
            let word = if is_first { "if" } else { "else if" };
            t.braces(&format!("{word} ({field} == {branch})"), &text);
            is_first = false;
        }
        t.line(&format!("{field} = 0;"));
        self.function(
            &format!("void {name}({ty} *{var}, bool nodes)"),
            t,
            &["nodes"],
        );
    }

    /// Tells the use that the root is about to go.
    pub(super) fn undress(&mut self, t: &mut Text<'v, 'c, 'p>) {
        if self.tells_root() {
            t.line("if (self->dress) self->dress(self->cx, f, 0);");
        }
    }
}

/// The view at the root of a branch.
pub(super) fn root_piece<'a, 'p>(views: &'a [Piece<'p>]) -> Option<&'a Piece<'p>> {
    match views.first()? {
        Piece::Provide(provide) => root_piece(&provide.views),
        piece => Some(piece),
    }
}

/// Puts the values that a pattern gave into the variables for them.
fn store<'p>(
    f: &mut crate::code::Fun<'_, 'p>,
    site: &super::site::Site,
    bound: &[(mosaic_ir::CellId, String)],
) {
    for (cell, val, ty) in site.take_bound() {
        if let Some((_, name)) = bound.iter().find(|(c, _)| *c == cell) {
            let val = f.owned(val, ty);
            f.stmt(&format!("{name} = {}", val.text), val.fx);
        }
    }
}
