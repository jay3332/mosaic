//! Bringing the views of a frame up to date: components in it, `if`, `match`, `for`, slots, and what it provides.

use mosaic_ir::{BlockId, CellKind, Code, CompKind, HandlerEvent};

use super::frame::Writer;
use super::nodes::{ROOT, When, node_ref};
use super::plan::{
    ChoicePiece, FrameKind, How, NodePiece, On, Piece, ProvidePiece, Provides, SlotPiece, UsePiece,
    Yield, needs_dress, yield_of,
};
use super::reads;
use super::text::{Text, Value};
use crate::code::value::{Fx, Own, Stops, Val, prec};
use crate::code::{Test, tests_of};
use crate::items::{Item, Op};

/// Making views runs any code.
const SHOWS: Fx = Fx {
    stops: Stops::Any,
    acts: true,
    sees: true,
    changes: true,
    ..Fx::NONE
};

/// Where the views in a list go.
#[derive(Clone, Debug)]
pub(super) struct Place {
    /// The node around them.
    pub parent: String,
    /// The node that follows the last of them, while they are made.
    pub end: String,
    /// The one view is the root of an instance, which others know as `f->root`.
    pub is_root: bool,
}

/// The first node that is always there in a list.
fn first_node(views: &[Piece], root: Option<&str>) -> Option<String> {
    views.iter().find_map(|piece| match piece {
        Piece::Node(node) => Some(match root {
            Some(root) => root.to_owned(),
            None => node_ref(&node.name, false),
        }),
        Piece::Provide(provide) => first_node(&provide.views, root),
        _ => None,
    })
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// The place of the outermost views of the frame.
    pub(super) fn top(&self) -> Place {
        Place {
            parent: "f->parent".into(),
            end: ROOT.into(),
            is_root: self.has_root(),
        }
    }

    /// Whether `f->root` is the node that the frame has.
    pub(super) fn has_root(&self) -> bool {
        match self.frame().yields {
            Yield::One => true,
            Yield::Changing => self.is_instance(),
            Yield::Many => false,
        }
    }

    /// Whether the root of the frame can be another one later, which others have to be told.
    fn root_changes(&self) -> bool {
        self.is_instance() && self.frame().yields == Yield::Changing
    }

    /// Brings all views up to date.
    pub(super) fn show(&mut self) -> Text<'v, 'c, 'p> {
        let mut t = Text::new(self.views);
        let frame = self.frame();
        let has_blocks =
            (self.plan.frames.iter()).any(|f| f.kind == FrameKind::Shown && f.up == self.at);
        if has_blocks {
            t.line(&format!(
                "mos_shows_changed(&{}->shows, dirty);",
                frame.var()
            ));
        }
        match &self.plan.comp.kind {
            CompKind::Draw(_) | CompKind::Layout(_) if self.is_instance() => self.look(&mut t),
            _ => {}
        }
        if let Some(block) = frame.block {
            self.lets(&mut t, block);
            let place = self.top();
            self.show_list(&mut t, &frame.views, &place);
        }
        t
    }

    /// Computes the `let`s of a block.
    fn lets(&mut self, t: &mut Text<'v, 'c, 'p>, block: BlockId) {
        for cell in &self.plan.comp.blocks[block].lets {
            let (of, how) = (&self.plan.comp.cells[*cell], &self.plan.cells[*cell].how);
            let (CellKind::Let(code), How::Let) = (&of.kind, how) else {
                continue;
            };
            let bits = self.bits(&reads::of(self.views.cx.program, self.plan.id, &code.expr));
            let site = self.site();
            let views = self.views;
            let place = site.place(*cell);
            let body = t.aside(1, |t| {
                let value = t.value(&site, code, "value");
                let flag = site.flag(*cell);
                let set = views.set_new(&mut t.needs, of.ty, &place, &flag, &value.text);
                t.line(&format!("{set};"));
            });
            self.when(t, bits, false, &body);
        }
    }

    pub(super) fn show_list(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        views: &'v [Piece<'p>],
        place: &Place,
    ) {
        for (i, piece) in views.iter().enumerate() {
            let next = first_node(&views[i + 1..], place.is_root.then_some(ROOT))
                .unwrap_or_else(|| place.end.clone());
            let here = Place {
                end: next,
                ..place.clone()
            };
            match piece {
                Piece::Node(node) => self.show_node(t, node, &here),
                Piece::Comp(usage) => self.show_use(t, usage, &here),
                Piece::Choice(choice) => self.show_choice(t, choice, &here),
                Piece::For(each) => self.show_for(t, each, &here),
                Piece::Slot(slot) => self.show_slot(t, slot, &here),
                Piece::Provide(provide) => self.show_provide(t, provide, &here),
            }
        }
    }

    fn show_node(&mut self, t: &mut Text<'v, 'c, 'p>, node: &'v NodePiece<'p>, place: &Place) {
        let at = if place.is_root {
            ROOT.to_owned()
        } else {
            node_ref(&node.name, false)
        };
        let inside = Place {
            parent: at.clone(),
            end: "0".into(),
            is_root: false,
        };
        if let Some(inner) = &node.inner {
            self.show_use(t, inner, &inside);
        }
        self.slots(t, &node.layer, &at, "0", When::Both);
        for gesture in &node.layer.gestures {
            self.show_use(t, gesture, &inside);
        }
        if place.is_root && self.plan.is_dressed {
            t.line(&format!(
                "if (dirty == UINT32_MAX && self->dress) self->dress(self->cx, f, {ROOT});"
            ));
        }
        self.show_list(t, &node.children, &inside);
    }

    /// The use of a component, a gesture, or what is behind a node.
    pub(super) fn show_use(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        usage: &'v UsePiece<'p>,
        place: &Place,
    ) {
        let views = self.views;
        let of = usage.usage;
        let Some(child) = views.plan_of(of.comp) else {
            return;
        };
        let var = self.frame().var();
        let field = format!("{var}->{}", usage.name);
        t.need(Item::Frame(of.comp, 0));
        // Making it.
        let is_view = matches!(child.comp.kind, CompKind::View);
        let mut args = vec!["f".to_owned(), usage.pos.to_string(), place.parent.clone()];
        if is_view {
            args.push(place.end.clone());
        }
        let has_events = !child.events.is_empty();
        if has_events {
            args.push(self.event_table(t, usage));
        }
        let is_one = yield_of(views.cx, of.comp, &mut Vec::new()) == Yield::One;
        let is_root = place.is_root && is_view;
        let dress = is_view
            && (needs_dress(views.cx, of)
                || is_root && self.root_changes() && (!is_one || self.plan.is_dressed)
                || is_root && self.plan.is_dressed);
        if child.is_dressed {
            args.push(if dress {
                self.dress(t, usage, is_root)
            } else {
                "NULL".into()
            });
        }
        if has_events || child.is_dressed {
            args.push(var.to_owned());
        }
        let body = t.aside(1, |t| {
            let site = self.site();
            args.extend(self.props(t, child, &of.props, &site));
            if is_root && !dress && is_one {
                // The root of the component is that of this one too.
                t.line(&format!("{field} = {}({});", child.new, args.join(", ")));
                t.line(&format!("{ROOT} = {field}->{}.root;", "inst.frame"));
            } else {
                t.line(&format!("{field} = {}({});", child.new, args.join(", ")));
            }
            if is_root && !dress && self.root_changes() {
                self.new_root(t);
            }
            if let (Some(outer), false) = (&usage.outer, dress) {
                let root = format!("{field}->inst.frame.root");
                let number = views.layers_of(of.comp).to_string();
                t.need(Item::Style(outer.made.style));
                let style = &views.style_names[outer.made.style];
                t.line(&format!("mos_node_layer({root}, &{style});"));
                self.slots(t, outer, &root, &number, When::New);
                self.listen(t, outer, &root);
                self.appear(t, outer, &format!("&{field}->inst.frame"), 0);
            }
        });
        t.braces(&format!("if (!{field})"), &body);
        // Changing it.
        let mut bits = 0;
        let mut body = String::new();
        for (cell, code) in &of.props {
            let own = self.bits(&reads::of(views.cx.program, self.plan.id, &code.expr));
            if own == 0 {
                continue;
            }
            bits |= own;
            let site = self.site();
            let set = &child.cells[*cell].set;
            t.need(Item::Setter(of.comp, *cell));
            let one = t.aside(2, |t| {
                let value = t.value(&site, code, child.comp.cells[*cell].name.as_str());
                t.line(&format!("{set}({field}, {});", value.text));
            });
            let one = t.aside(1, |t| {
                let cond = self.changed(own);
                t.braces(&format!("if ({cond})"), &one);
            });
            body.push_str(&one);
        }
        if let Some(outer) = &usage.outer {
            let (own, text) = self.outer_again(t, usage, outer, &field, dress, is_one);
            bits |= own;
            body.push_str(&text);
        }
        if bits == 0 {
            return;
        }
        // One bit needs no test of its own.
        if bits.is_power_of_two() {
            let test = format!("if ({}) ", self.changed(bits));
            body = body.replace(&test, "");
        }
        if child.updates() {
            body.push_str(&t.aside(1, |t| {
                t.line(&format!("mos_frame_update(&{field}->inst.frame);"));
            }));
        }
        let walk = t.aside(1, |t| t.line(&format!("mos_walk(f, {});", usage.pos)));
        t.braces(
            &format!("else if ({})", self.changed(bits)),
            &format!("{walk}{body}"),
        );
    }

    /// The slots that a use has on the root of its component, when they change later: their bits, and the text.
    fn outer_again(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        usage: &'v UsePiece<'p>,
        outer: &'v super::plan::LayerPiece<'p>,
        field: &str,
        dress: bool,
        is_one: bool,
    ) -> (u32, String) {
        let program = self.views.cx.program;
        let mut bits = 0;
        for slot in &outer.made.slots {
            bits |= match slot.source {
                mosaic_ir::style::Source::Code { expr, .. } => {
                    self.bits(&reads::of(program, self.plan.id, expr))
                }
                mosaic_ir::style::Source::SelfWidth(_) => self.size_bits(),
            };
        }
        if let Some(theme) = outer.theme {
            bits |= self.bits(&reads::of(program, self.plan.id, &theme.expr));
        }
        for gesture in &outer.gestures {
            for (_, code) in &gesture.usage.props {
                bits |= self.bits(&reads::of(program, self.plan.id, &code.expr));
            }
        }
        if bits == 0 {
            return (0, String::new());
        }
        let root = format!("{field}->inst.frame.root");
        let number = if dress && !is_one {
            format!("{}->{}_layer", self.frame().var(), usage.name)
        } else {
            self.views.layers_of(usage.usage.comp).to_string()
        };
        // Without a root view there is nothing yet that shows it, and all of it runs when there is.
        let deeper = if is_one { 1 } else { 2 };
        let text = t.aside(deeper, |t| {
            self.slots(t, outer, &root, &number, When::Later);
            let place = Place {
                parent: root.clone(),
                end: "0".into(),
                is_root: false,
            };
            for gesture in &outer.gestures {
                self.update_gesture(t, gesture, &place);
            }
        });
        let text = if is_one {
            text
        } else {
            t.aside(1, |t| t.braces(&format!("if ({root})"), &text))
        };
        (bits, text)
    }

    /// Gives a gesture that is there new values.
    fn update_gesture(&mut self, t: &mut Text<'v, 'c, 'p>, usage: &'v UsePiece<'p>, place: &Place) {
        let whole = t.aside(0, |t| self.show_use(t, usage, place));
        // Only the second part: it is made in the function for new roots.
        if let Some(at) = whole.find("else if (") {
            let start = whole[..at].rfind('\n').map_or(0, |n| n + 1);
            t.out.push_str(&whole[start..].replacen("else if", "if", 1));
        }
    }

    /// The function that puts on a new root view what the use of its component adds, and tells whoever wants to know of this one's root.
    fn dress(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        usage: &'v UsePiece<'p>,
        is_root: bool,
    ) -> String {
        let name = self
            .views
            .global(self.named(&format!("{}_dress", usage.name)));
        let var = self.frame().var();
        let mut body = Text::new(self.views);
        let is_one = yield_of(self.views.cx, usage.usage.comp, &mut Vec::new()) == Yield::One;
        // Taking away what was put on the root before it.
        let mut end = body.aside(1, |t| {
            if let Some(outer) = &usage.outer {
                for gesture in outer.gestures.iter().rev() {
                    self.remove_use(t, gesture, "false", true);
                }
                self.disappear(t, outer);
            }
            if is_root && self.plan.is_dressed {
                t.line("if (self->dress) self->dress(self->cx, f, 0);");
            }
        });
        if !end.is_empty() || self.root_changes() && is_root {
            if self.root_changes() && is_root {
                end.push_str(&format!("    {ROOT} = 0;\n"));
            }
            end.push_str("    return;\n");
            body.braces("if (!root)", &end);
        }
        if is_root {
            body.line(&format!("{ROOT} = root;"));
            if self.plan.uses_size && self.is_instance() {
                body.line(&format!(
                    "mos_node_watch_size(root, self, {});",
                    self.plan.sides
                ));
            }
        }
        if let Some(outer) = &usage.outer {
            body.need(Item::Style(outer.made.style));
            let style = &self.views.style_names[outer.made.style];
            let number = if is_one {
                body.line(&format!("mos_node_layer(root, &{style});"));
                self.views.layers_of(usage.usage.comp).to_string()
            } else {
                let field = format!("{var}->{}_layer", usage.name);
                body.line(&format!("{field} = mos_node_layer(root, &{style});"));
                field
            };
            self.slots(&mut body, outer, "root", &number, When::New);
            let place = Place {
                parent: "root".into(),
                end: "0".into(),
                is_root: false,
            };
            for gesture in &outer.gestures {
                self.show_use(&mut body, gesture, &place);
            }
            self.listen(&mut body, outer, "root");
            self.appear(&mut body, outer, "at", 0);
        }
        if is_root && self.plan.is_dressed {
            body.line("if (self->dress) self->dress(self->cx, f, root);");
        }
        let start = self.start(&mut body, "cx", &["at", "root"]);
        t.needs.extend(&body.needs);
        t.problems.append(&mut body.problems);
        // Its slots say what they need, but the frame around this function is always there.
        self.before.push_str(&format!(
            "static void {name}(void *cx, mos_frame *at, mos_node root) {{\n{start}{}}}\n",
            body.out
        ));
        name
    }

    /// After `f->root` got another node.
    fn new_root(&mut self, t: &mut Text<'v, 'c, 'p>) {
        if self.plan.uses_size {
            t.line(&format!(
                "mos_node_watch_size({ROOT}, self, {});",
                self.plan.sides
            ));
        }
    }

    /// The table with the handlers that a use has for the events of its component.
    fn event_table(&mut self, t: &mut Text<'v, 'c, 'p>, usage: &'v UsePiece<'p>) -> String {
        let views = self.views;
        let Some(child) = views.plan_of(usage.usage.comp) else {
            return "NULL".into();
        };
        let mut entries = Vec::new();
        for handler in &usage.usage.handlers {
            let HandlerEvent::Comp(event) = handler.event else {
                continue;
            };
            let name = &child.events[event as usize];
            let func = views.global(self.named(&format!("{}_{name}", usage.name)));
            let mut body = Text::new(views);
            body.mark(handler.span);
            let mut params = String::new();
            let mut names = Vec::new();
            for (i, (_, ty)) in child.comp.events[event as usize].params.iter().enumerate() {
                let c_type = views.cx.param_ty(&mut body.needs, *ty);
                params.push_str(&format!(", {c_type}a{i}"));
                names.push(format!("a{i}"));
            }
            let given: Vec<_> = names.iter().map(|n| super::nodes::Given::Lent(n)).collect();
            let call = self.call_with(&mut body, handler.func, &given);
            if !call.is_empty() {
                body.line(&format!("{call};"));
            }
            let others: Vec<&str> = names.iter().map(String::as_str).collect();
            let start = self.start(&mut body, "cx", &others);
            t.needs.extend(&body.needs);
            self.before.push_str(&format!(
                "static void {func}(void *cx{params}) {{\n{start}{}}}\n",
                body.out
            ));
            entries.push(format!(".{name} = {func}"));
        }
        if entries.is_empty() {
            return "NULL".into();
        }
        let table = views.global(self.named(&format!("{}_events", usage.name)));
        self.before.push_str(&format!(
            "static const {}_events {table} = {{{}}};\n",
            child.name,
            super::style::wrapped(&entries)
        ));
        table
    }

    /// The values for the properties of a new instance, in the order of its parameters. They are evaluated in the order of the source.
    pub(super) fn props(
        &self,
        t: &mut Text<'v, 'c, 'p>,
        child: &super::plan::Plan<'p>,
        props: &'p [(mosaic_ir::CellId, Code)],
        site: &super::site::Site<'v, 'c, 'p>,
    ) -> Vec<String> {
        let all: Vec<_> = (props.iter())
            .map(|(cell, code)| {
                let name = crate::names::local(child.comp.cells[*cell].name.as_str());
                (site, code, name)
            })
            .collect();
        let values: Vec<Value> = t.values(&all);
        child.arguments(self.views, t, |cell| {
            let at = props.iter().position(|(c, _)| *c == cell)?;
            values.get(at).map(|v| v.text.clone())
        })
    }

    // `if` and `match` ---------------------------------------------------------------------------------------------------

    fn show_choice(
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
        self.remove_choice(choice, &inner);
        let program = self.views.cx.program;
        let mut bits = match choice.on {
            On::If(cond) => self.bits(&reads::of(program, self.plan.id, &cond.expr)),
            On::Match(value, arms) => {
                let mut all = self.bits(&reads::of(program, self.plan.id, &value.expr));
                for guard in arms.iter().filter_map(|a| a.guard.as_ref()) {
                    all |= self.bits(&reads::of(program, self.plan.id, &guard.expr));
                }
                all
            }
            On::Size => self.size_bits(),
        };
        if choice.waits {
            bits |= self.size_bits();
        }
        let mut body = Text::new(self.views);
        let decide = body.aside(1, |t| self.decide(t, choice, &inner));
        let has_before = decide.contains("before");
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
        let uses_before = crate::code::function::mentions(&arms, "before");
        if has_before || uses_before {
            body.line("mos_node before = 0;");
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
        self.function(&head, body, &["dirty"]);
        let all = bits | contents;
        if all == 0 {
            t.line(&format!("if (dirty == UINT32_MAX) {name}({var}, dirty);"));
        } else {
            t.line(&format!("if ({}) {name}({var}, dirty);", self.changed(all)));
        }
    }

    /// The bits that anything in the branches looks at.
    fn contents_bits(&self, choice: &ChoicePiece<'p>) -> u32 {
        let mut all = 0;
        for branch in &choice.branches {
            all |= self.bits_of(&branch.views);
            if let Some(block) = branch.block {
                for cell in &self.plan.comp.blocks[block].lets {
                    if let CellKind::Let(code) = &self.plan.comp.cells[*cell].kind {
                        let read = reads::of(self.views.cx.program, self.plan.id, &code.expr);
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
        super::codes::each_piece(views, &mut |code| {
            all |= match code {
                Some(code) => self.bits(&reads::of(cx.program, plan.id, &code.expr)),
                None => self.size_bits(),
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
    fn decide(&mut self, t: &mut Text<'v, 'c, 'p>, choice: &'v ChoicePiece<'p>, place: &Place) {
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
                if waiting != 0 && !matches!(choice.on, On::Size) {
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
    fn simple_condition(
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
    fn arms(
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
    fn bound_cells(&self, choice: &ChoicePiece) -> Vec<(mosaic_ir::CellId, String)> {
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
                t.line(&format!("{dirty} |= {};", self.plan.bit_names(bits)));
            }
            if stales != 0 {
                t.line(&format!(
                    "self->inst.frame.stale |= {};",
                    self.plan.bit_names(stales)
                ));
            }
        });
        let same = cx.op(&mut t.needs, Op::Same, ty, &place, from);
        t.braces(&format!("if (!{same})"), &body);
        body = t.aside(1, |t| {
            if let Some(drop) = cx.drop(&mut t.needs, ty, from) {
                t.line(&format!("{drop};"));
            }
        });
        t.braces("else", &body);
    }

    /// Computed cells that depend on what a branch has.
    fn stales_of(&self, choice: &ChoicePiece<'p>, branch: usize) -> u32 {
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
    fn make_branch(&mut self, t: &mut Text<'v, 'c, 'p>, views: &'v [Piece<'p>], place: &Place) {
        self.make_list(t, views, &place.parent, &place.end, place.is_root);
        if place.is_root && matches!(root_piece(views), Some(Piece::Node(_))) {
            self.new_root(t);
        }
    }

    /// Makes the box that is there while the size isn't known.
    fn make_stand_in(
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
        if self.plan.is_dressed {
            t.line(&format!(
                "if (self->dress) self->dress(self->cx, f, {ROOT});"
            ));
        }
    }

    /// The function that takes the branch away.
    fn remove_choice(&mut self, choice: &'v ChoicePiece<'p>, place: &Place) {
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
    fn undress(&mut self, t: &mut Text<'v, 'c, 'p>) {
        if self.plan.is_dressed {
            t.line("if (self->dress) self->dress(self->cx, f, 0);");
        }
    }

    // Slots --------------------------------------------------------------------------------------------------------------

    fn show_slot(&mut self, t: &mut Text<'v, 'c, 'p>, slot: &'v SlotPiece<'p>, place: &Place) {
        let program = self.views.cx.program;
        let mut bits = self.bits(&reads::of(program, self.plan.id, &slot.value.expr));
        if slot.waits {
            bits |= self.size_bits();
        }
        let var = self.frame().var();
        let site = self.site();
        let cx = self.views.cx;
        let body = t.aside(1, |t| {
            t.line(&format!("mos_walk(f, {});", slot.pos));
            let deeper = usize::from(slot.waits);
            let text = t.aside(deeper, |t| {
                t.code(&site, slot.value, &mut |f| {
                    let val = f.wanted(&slot.value.expr, crate::code::args::Want::Lent);
                    // The core keeps it while the view is made, which can change what lends it.
                    let text = &val.text;
                    f.stmt(
                        &format!(
                            "mos_slot_change(&{var}->{}, {text}, f, {}, {})",
                            slot.name, slot.pos, place.parent
                        ),
                        SHOWS.and(val.fx),
                    );
                });
            });
            if slot.waits {
                t.braces("if (self->has_size)", &text);
            } else {
                t.out.push_str(&text);
            }
            _ = cx;
        });
        self.when(t, bits, false, &body);
    }

    // `provide` ----------------------------------------------------------------------------------------------------------

    fn show_provide(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        provide: &'v ProvidePiece<'p>,
        place: &Place,
    ) {
        let var = self.frame().var();
        let field = format!("{var}->{}", provide.name);
        match provide.what {
            Provides::Context(context, code) => {
                t.need(Item::Context(context));
                let get = self.views.get_context(self.plan, provide.pos);
                let mut body = t.aside(1, |t| {
                    t.line(&format!("{field}.owner = f;"));
                    if self.is_instance() {
                        t.line(&format!("{field}.in = &self->inst;"));
                        t.line(&format!("{field}.get = {get};"));
                    }
                });
                if !self.is_instance() {
                    // The value isn't there before the item is, so it is computed at once.
                    let site = self.site();
                    let bits =
                        self.bits(&reads::of(self.views.cx.program, self.plan.id, &code.expr));
                    let place = format!("{field}.value");
                    let views = self.views;
                    body.push_str(&t.aside(1, |t| {
                        let value = t.value(&site, code, "value");
                        let flag = format!("{field}.has");
                        let set = views.set_new(&mut t.needs, value.ty, &place, &flag, &value.text);
                        t.line(&format!("{set};"));
                    }));
                    t.braces("if (dirty == UINT32_MAX)", &body);
                    if bits != 0 {
                        body = t.aside(1, |t| {
                            t.line(&format!("mos_walk(f, {});", provide.pos));
                            let value = t.value_of(&site, code, &code.expr, "value");
                            let ty = t.ty(value.ty);
                            t.line(&format!("{ty}given = {};", value.text));
                            let cx = views.cx;
                            let same = cx.op(&mut t.needs, Op::Same, value.ty, &place, "given");
                            let set = cx.set(&mut t.needs, value.ty, &place, "given");
                            let drop = cx.drop(&mut t.needs, value.ty, "given");
                            t.line(&format!(
                                "if (!{same}) {{ {set}; mos_source_stale(&{field}.source, 1), mos_source_changed(&{field}.source, 1); }}"
                            ));
                            if let Some(drop) = drop {
                                t.line(&format!("else {drop};"));
                            }
                        });
                        t.braces(&format!("else if ({})", self.changed(bits)), &body);
                    }
                } else {
                    t.braces("if (dirty == UINT32_MAX)", &body);
                }
            }
            Provides::Service(_, provided) => {
                let Some(child) = self.views.plan_of(provided.comp) else {
                    return;
                };
                let mut bits = 0;
                let site = self.site();
                let mut body = String::new();
                for (cell, code) in &provided.props {
                    let own =
                        self.bits(&reads::of(self.views.cx.program, self.plan.id, &code.expr));
                    if own == 0 {
                        continue;
                    }
                    bits |= own;
                    t.need(Item::Setter(provided.comp, *cell));
                    let set = &child.cells[*cell].set;
                    let one = t.aside(2, |t| {
                        let value = t.value(&site, code, child.comp.cells[*cell].name.as_str());
                        t.line(&format!("{set}({field}, {});", value.text));
                    });
                    body.push_str(&t.aside(1, |t| {
                        t.braces(&format!("if ({})", self.changed(own)), &one);
                    }));
                }
                if bits != 0 {
                    body.push_str(&t.aside(1, |t| {
                        t.line(&format!("mos_frame_update(&{field}->inst.frame);"));
                    }));
                    t.braces(
                        &format!("if ({} && {field})", self.changed_part(bits)),
                        &body,
                    );
                }
            }
        }
        self.lets(t, provide.block);
        self.show_list(t, &provide.views, place);
    }

    /// `(dirty & 3)`
    fn changed_part(&self, bits: u32) -> String {
        format!("({})", self.changed(bits))
    }
}

/// The view at the root of a branch.
fn root_piece<'a, 'p>(views: &'a [Piece<'p>]) -> Option<&'a Piece<'p>> {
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
