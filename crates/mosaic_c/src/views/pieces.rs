//! Bringing the views of a frame up to date: components in it, `if`, `match`, `for`, slots, and what it provides.

use mosaic_ir::{BlockId, CellId, CellKind, Code, CompKind, HandlerEvent};

use super::facts::needs_dress;
use super::frame::Writer;
use super::inst::interaction;
use super::nodes::{ROOT, When, node_ref};
use super::plan::{
    FrameKind, How, NodePiece, Piece, ProvidePiece, Provides, SlotPiece, UsePiece, Yield, yield_of,
};
use super::reads;
use super::text::{Text, Value, not};
use crate::code::value::{Fx, Stops};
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

    /// The component whose root view a root of this frame is.
    pub(super) fn root_of(&self, is_root: bool) -> Option<mosaic_ir::CompId> {
        (is_root && self.is_instance()).then_some(self.plan.id)
    }

    /// Whether the user of the component has to be told what the root of this frame is. That of an item isn't the
    /// root of the component.
    pub(super) fn tells_root(&self) -> bool {
        self.is_instance() && self.plan.is_dressed
    }

    /// Whether the root of the frame can be another one later, which others have to be told.
    pub(super) fn root_changes(&self) -> bool {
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

    /// Computes the `let`s of a block, except those that are computed when something looks at them.
    pub(super) fn lets(&mut self, t: &mut Text<'v, 'c, 'p>, block: BlockId) {
        for cell in &self.plan.comp.blocks[block].lets {
            let (of, how) = (&self.plan.comp.cells[*cell], &self.plan.cells[*cell].how);
            let (CellKind::Let(code), How::Let | How::Kept) = (&of.kind, how) else {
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
        let around = self.enter_spot(t, Some(&node.layer), When::Both);
        self.theme(t, &node.layer, &at, When::Both);
        if let Some(inner) = &node.inner {
            self.show_use(t, inner, &inside);
        }
        self.slots(t, &node.layer, &at, "0", When::Both);
        self.carries(t, &node.layer, &at, When::Both);
        for gesture in &node.layer.gestures {
            self.show_use(t, gesture, &inside);
        }
        if place.is_root && self.tells_root() {
            t.line(&format!(
                "if (dirty == UINT32_MAX && self->dress) self->dress(self->cx, f, {ROOT});"
            ));
        }
        self.show_list(t, &node.children, &inside);
        self.spot = around;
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
        let around = self.enter_spot(t, usage.outer.as_ref(), When::Both);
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
            && (needs_dress(views.cx, &views.named, of)
                || is_root && self.root_changes() && (!is_one || self.tells_root())
                || is_root && self.tells_root());
        let is_named = is_view && views.named.usage(of, self.root_of(place.is_root));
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
            if let (Some(outer), false) = (&usage.outer, dress) {
                let root = format!("{field}->inst.frame.root");
                let number = views.layers_of(of.comp).to_string();
                t.need(Item::Style(outer.made.style));
                let style = &views.style_names[outer.made.style];
                self.theme(t, outer, &root, When::New);
                t.line(&format!("mos_node_layer({root}, &{style});"));
                self.slots(t, outer, &root, &number, When::New);
                self.carries(t, outer, &root, When::New);
                self.listen(t, outer, &root);
                self.appear(t, outer, &format!("&{field}->inst.frame"), 0);
            }
            if is_named && !dress {
                t.line(&format!("mos_node_named({field}->inst.frame.root, self);"));
            }
            if is_root && !dress {
                self.new_root(t);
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
        self.spot = around;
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
                    let may_miss = slot.some.is_some();
                    self.bits(&reads::of_slot(program, self.plan.id, expr, may_miss))
                }
                mosaic_ir::style::Source::SelfWidth(_) => self.size_bits(),
            };
        }
        if let Some(theme) = outer.theme {
            bits |= self.bits(&reads::of(program, self.plan.id, &theme.expr));
        }
        bits |= self.carry_bits(outer);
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
            self.theme(t, outer, &root, When::Later);
            self.slots(t, outer, &root, &number, When::Later);
            self.carries(t, outer, &root, When::Later);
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
                self.disappear(t, outer, true);
            }
            if is_root && self.tells_root() {
                t.line("if (self->dress) self->dress(self->cx, f, 0);");
            }
        });
        if !end.is_empty() || self.root_changes() && is_root {
            if self.root_changes() && is_root {
                end.push_str(&body.aside(1, |t| self.lose_root(t)));
            }
            end.push_str("    return;\n");
            body.braces("if (!root)", &end);
        }
        if is_root {
            body.line(&format!("{ROOT} = root;"));
            if self.is_instance() {
                self.watch_root(&mut body, "root", false);
            }
        }
        if self.views.named.usage(usage.usage, self.root_of(is_root)) {
            body.line("mos_node_named(root, self);");
        }
        if let Some(outer) = &usage.outer {
            body.need(Item::Style(outer.made.style));
            let style = &self.views.style_names[outer.made.style];
            self.theme(&mut body, outer, "root", When::New);
            let number = if is_one {
                body.line(&format!("mos_node_layer(root, &{style});"));
                self.views.layers_of(usage.usage.comp).to_string()
            } else {
                let field = format!("{var}->{}_layer", usage.name);
                body.line(&format!("{field} = mos_node_layer(root, &{style});"));
                field
            };
            self.slots(&mut body, outer, "root", &number, When::New);
            self.carries(&mut body, outer, "root", When::New);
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
        if is_root && self.tells_root() {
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
    pub(super) fn new_root(&mut self, t: &mut Text<'v, 'c, 'p>) {
        if self.is_instance() {
            self.watch_root(t, ROOT, false);
        }
    }

    /// `f->root` is gone, and maybe there is no other one. Then nothing is done in it.
    pub(super) fn lose_root(&self, t: &mut Text<'v, 'c, 'p>) {
        t.line(&format!("{ROOT} = 0;"));
        if self.is_instance() && !self.plan.states.is_empty() {
            let cells = self.plan.states.iter();
            let holds: Vec<String> = cells
                .map(|(cell, _)| format!("self->{}", self.plan.cells[*cell].field))
                .collect();
            t.line(&format!("if ({}) mos_root_gone(f);", holds.join(" || ")));
        }
    }

    /// Asks for what the component wants to know of its root view: the size, and whether the pointer, a press or the focus is in it. If the
    /// instance `is_new`, it knows nothing yet. Otherwise it can know that from another root.
    pub(super) fn watch_root(&self, t: &mut Text<'v, 'c, 'p>, root: &str, is_new: bool) {
        let plan = self.plan;
        if plan.uses_size {
            let (width, height) = plan.sides;
            let knows = if is_new {
                "NULL"
            } else {
                "self->has_size ? &self->size : NULL"
            };
            t.line(&format!(
                "mos_node_watch_size({root}, self, {width}, {height}, {knows});"
            ));
        }
        self.watch_states(t, root, is_new);
    }

    /// The same for the pointer, a press and the focus alone.
    pub(super) fn watch_states(&self, t: &mut Text<'v, 'c, 'p>, root: &str, is_new: bool) {
        let plan = self.plan;
        if !plan.states.is_empty() {
            let all = |one: &dyn Fn(CellId, &str) -> String| {
                let all = plan.states.iter();
                all.map(|(cell, what)| one(*cell, &interaction(*what)))
                    .collect::<Vec<_>>()
                    .join(" | ")
            };
            let wants = all(&|_, what| format!("1 << {what}"));
            let holds = if is_new {
                "0".to_owned()
            } else {
                all(&|cell, what| format!("(uint32_t)self->{} << {what}", plan.cells[cell].field))
            };
            t.line(&format!(
                "mos_node_watch_state({root}, self, {wants}, {holds});"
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
        format!("&{table}")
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
                let is_lazy = self.is_instance() && self.plan.gives.contains_key(&provide.pos);
                let mut body = t.aside(1, |t| {
                    t.line(&format!("{field}.owner = f;"));
                    if is_lazy {
                        t.line(&format!("{field}.in = &self->inst;"));
                        t.line(&format!("{field}.get = {get};"));
                        // It is a piece of the views like any other, also if nobody reads it.
                        t.line(&if self.views.value_can_stop(self.plan.id, &code.expr) {
                            let now = self.named(&format!("{}_now", provide.name));
                            format!("{now}(&self->inst, NULL);")
                        } else {
                            format!("{get}(&self->inst);")
                        });
                    }
                });
                if !is_lazy {
                    // The value isn't there before the item or the `let` is, so it is computed at once.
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
                                "if ({}) {{ {set}; mos_source_stale(&{field}.source, 1), mos_source_changed(&{field}.source, 1); }}", not(&same)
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
    pub(super) fn changed_part(&self, bits: u32) -> String {
        format!("({})", self.changed(bits))
    }
}
