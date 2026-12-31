//! Nodes: making them, the values of their slots, and their handlers.

use mosaic_abi::{EventId, NodeKind, ValueKind};
use mosaic_ir::style::{Slot, Source as From, Widths};
use mosaic_ir::{Code, CompKind, Expr, ExprKind, FuncId, Handler, HandlerEvent, Ty, TyId};

use super::build::{FACTS, THEME};
use super::frame::Writer;
use super::plan::{LayerPiece, NodePiece, Piece, Yield};
use super::reads;
use super::site::Site;
use super::text::Text;
use crate::code::Fun;
use crate::code::args::Want;
use crate::code::constant::float32;
use crate::code::value::{Fx, Val, prec};
use crate::context::Param;
use crate::items::Item;
use crate::types::layout::Repr;

/// Where the root of a frame is.
pub(super) const ROOT: &str = "f->root";

/// A node in the text of a frame, until it is known whether it needs a field. In the block that makes it, a variable is enough.
pub(super) fn node_ref(name: &str, is_made_here: bool) -> String {
    let start = if is_made_here { '\u{5}' } else { '\u{2}' };
    format!("{start}{name}\u{3}")
}

/// When the values of slots are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum When {
    /// The node was made right before it: all of them.
    New,
    /// It has been there: those that can change.
    Later,
    /// In both cases.
    Both,
}

/// A value that somebody gives to a function of the program.
#[derive(Clone, Copy, Debug)]
pub(super) enum Given<'a> {
    /// A parameter with this name, as functions get what they borrow.
    Lent(&'a str),
    /// A pointer to it, but of another type.
    Pointer(&'a str),
    /// A variable that has it.
    Here(&'a str),
}

/// `MOS_NODE_TEXT_INPUT`
pub(super) fn kind_name(kind: NodeKind) -> String {
    format!("MOS_NODE_{}", constant(kind))
}

/// The name of a case as `abi.h` writes it: `TextInput` is `TEXT_INPUT`.
pub(super) fn constant(case: impl std::fmt::Debug) -> String {
    let mut out = String::new();
    for c in format!("{case:?}").chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

pub(super) fn event_name(event: EventId) -> String {
    format!("MOS_ON_{}", constant(event))
}

/// The setter for a kind of value that is given by a pointer, and its type.
pub(super) fn by_pointer(kind: ValueKind, repr: &Repr) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        ValueKind::Motion if matches!(repr, Repr::Struct(_)) => ("motions", "mos_motions"),
        ValueKind::Font => ("font", "mos_font"),
        ValueKind::Paint => ("paint", "mos_paint"),
        ValueKind::Shadow => ("shadow", "mos_shadow"),
        ValueKind::Motion => ("motion", "mos_motion"),
        ValueKind::Transition => ("transition", "mos_transition"),
        ValueKind::Tracks => ("tracks", "mos_tracks"),
        ValueKind::Icon => ("icon", "mos_icon"),
        _ => return None,
    })
}

impl<'c, 'p> super::Views<'c, 'p> {
    /// Sets a slot of a node to a value.
    pub(super) fn set_slot(
        &self,
        f: &mut Fun<'_, 'p>,
        node: &str,
        layer: &str,
        slot: &Slot<'p>,
        e: &'p Expr,
    ) {
        let at = |index: u8| format!("MOS_AT_SLOT({layer}, {index})");
        let place = at(slot.index);
        match &e.kind {
            ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => {
                return self.set_slot(f, node, layer, slot, value);
            }
            ExprKind::If(cond, then, Some(or_else))
                if reads::chooses_token(cond, then, or_else, slot.some.is_some()) =>
            {
                let cond = f.complete(cond.ty, |f| f.wanted(cond, Want::Lent));
                let ((), then) = f.inside(|f| self.set_slot(f, node, layer, slot, then));
                let ((), or_else) = f.inside(|f| self.set_slot(f, node, layer, slot, or_else));
                let set = format!("mos_set_token({node}, {place}, ");
                let token = |text: &str| {
                    let text = text.trim().strip_prefix(&set)?.strip_suffix(");")?;
                    (!text.contains('\n')).then(|| text.to_owned())
                };
                if let (Some(a), Some(b)) = (token(&then.text), token(&or_else.text)) {
                    f.stmt(&format!("{set}{} ? {a} : {b})", cond.at(prec::OR)), cond.fx);
                    return;
                }
                f.braces(&format!("if ({})", cond.text), &then);
                f.braces("else", &or_else);
                return;
            }
            _ => {}
        }
        if let Some(token) = reads::token_of(e) {
            let token = (self.sheet).entry((token, slot.kind == ValueKind::Numbers));
            f.need(Item::Tokens);
            if let Some(some) = slot.some {
                f.stmt(
                    &format!("mos_set_bool({node}, {}, true)", at(some)),
                    Fx::NONE,
                );
            }
            f.stmt(
                &format!("mos_set_token({node}, {place}, {token})"),
                Fx::NONE,
            );
            return;
        }
        let val = f.expr(e);
        let mut ty = self.cx.layouts.base(e.ty);
        let Ty::Optional(inner) = *self.cx.program.types.get(ty) else {
            self.set_value(f, node, &place, slot.kind, val, ty);
            return;
        };
        let val = f.settled(val, ty);
        let has = f.has_value(&val, ty, true);
        if let Some(some) = slot.some {
            f.stmt(
                &format!("mos_set_bool({node}, {}, {})", at(some), has.text),
                has.fx,
            );
        }
        let inside = f.inside_some(&val, ty);
        ty = self.cx.layouts.base(inner);
        let ((), set) = f.inside(|f| {
            f.enter();
            self.set_value(f, node, &place, slot.kind, inside, ty);
            f.leave();
        });
        f.braces(&format!("if ({})", has.text), &set);
        if slot.some.is_none() {
            let ((), unset) =
                f.inside(|f| f.stmt(&format!("mos_set_unset({node}, {place})"), Fx::NONE));
            f.braces("else", &unset);
        }
    }

    fn set_value(
        &self,
        f: &mut Fun<'_, 'p>,
        node: &str,
        place: &str,
        kind: ValueKind,
        val: Val,
        ty: TyId,
    ) {
        if kind == ValueKind::Numbers {
            let val = f.placed(val, ty);
            let numbers = self.cx.numbers_place(&mut f.needs, ty, &val.text);
            f.stmt(&numbers, val.fx);
            f.stmt(&format!("mos_set_numbers({node}, {place})"), Fx::NONE);
            return;
        }
        let repr = self.cx.layouts.get(ty).repr.clone();
        if let Some((name, c_type)) = by_pointer(kind, &repr) {
            if repr == Repr::Color {
                f.stmt(
                    &format!("mos_set_color({node}, {place}, {})", val.text),
                    val.fx,
                );
                return;
            }
            let val = f.placed(val, ty);
            let pointer = crate::types::owners::address(&val.text);
            f.stmt(
                &format!("mos_set_{name}({node}, {place}, (const {c_type} *){pointer})"),
                val.fx,
            );
            return;
        }
        let (name, text, fx) = match kind {
            ValueKind::Str => {
                let val = f.owned(val, ty);
                ("str", val.text, val.fx)
            }
            ValueKind::Extent if matches!(repr, Repr::Enum(_)) => {
                let val = f.placed(val, ty);
                let pointer = crate::types::owners::address(&val.text);
                ("extent", format!("*(const mos_extent *){pointer}"), val.fx)
            }
            ValueKind::Extent => {
                let text = format!("(mos_extent){{MOS_EXTENT_LENGTH, {}}}", val.text);
                ("extent", text, val.fx)
            }
            ValueKind::F32 => ("f32", val.text, val.fx),
            ValueKind::I32 => {
                let is_wide = matches!(repr, Repr::Int(int) if int.bits() > 32 || int == mosaic_ir::IntTy::U32);
                let text = if is_wide {
                    format!("mos_near_i32({})", val.text)
                } else {
                    val.text
                };
                ("i32", text, val.fx)
            }
            ValueKind::Bool => ("bool", val.text, val.fx),
            ValueKind::Color => ("color", val.text, val.fx),
            ValueKind::Image => {
                let val = f.lent(val, ty);
                ("image", val.text, val.fx)
            }
            _ => ("enum", val.text, val.fx),
        };
        f.stmt(&format!("mos_set_{name}({node}, {place}, {text})"), fx);
    }
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Makes a node with everything in it that never changes.
    pub(super) fn make_node(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        piece: &'v NodePiece<'p>,
        parent: &str,
        before: &str,
        is_root: bool,
    ) {
        let node = piece.node;
        let place = if is_root {
            ROOT.to_owned()
        } else {
            node_ref(&piece.name, true)
        };
        t.need(Item::Style(piece.layer.made.style));
        let style = &self.views.style_names[piece.layer.made.style];
        let to = if is_root {
            format!("{ROOT} = ")
        } else {
            format!("\u{4}{}\u{3}", piece.name)
        };
        t.mark(node.span);
        if node.kind == NodeKind::SceneView {
            t.line("mos_space_use();");
        }
        t.line(&format!(
            "{to}mos_node_new({parent}, {before}, {}, &{style});",
            kind_name(node.kind)
        ));
        if self.views.named.node(node, self.root_of(is_root)) {
            t.line(&format!("mos_node_named({place}, self);"));
        }
        self.listen(t, &piece.layer, &place);
        if let [Piece::For(each)] = piece.children.as_slice()
            && each.lazy
        {
            self.ask(t, each, &place);
        }
        self.appear(t, &piece.layer, "f", piece.pos);
        self.make_list(t, &piece.children, &place, "0", false);
    }

    /// Adds the handlers of a layer to a node.
    pub(super) fn listen(&mut self, t: &mut Text<'v, 'c, 'p>, layer: &LayerPiece<'p>, place: &str) {
        self.takes(t, layer, place);
        let mut entries = Vec::new();
        for handler in layer.handlers {
            let HandlerEvent::Scene(event) = handler.event else {
                continue;
            };
            if matches!(event, EventId::Appear | EventId::Disappear | EventId::Drop) {
                continue;
            }
            if event == EventId::Paste {
                t.line("mos_takes_paste();");
            }
            let name = self.handler(t, &layer.name, handler, event);
            entries.push(format!("{{{}, {name}}}", event_name(event)));
        }
        if entries.is_empty() {
            return;
        }
        let table = format!("{}_on", layer.name);
        self.before.push_str(&format!(
            "static const mos_handler {table}[] = {{{}}};\n",
            super::style::wrapped(&entries)
        ));
        let var = self.frame().var();
        t.line(&format!(
            "mos_node_on({place}, {table}, {}, {var});",
            entries.len()
        ));
    }

    /// The function that the scene calls for an event of a node.
    fn handler(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        start: &str,
        handler: &Handler,
        event: EventId,
    ) -> String {
        let name = self.views.global(format!("{start}_{}", event.name()));
        let func = handler.func;
        let ret = self.views.cx.program.funcs[func].ret;
        let is_answer = event.is_answered()
            && matches!(self.views.cx.program.types.get(ret), Ty::Bool)
            && !self.views.cx.program.funcs[func].is_async;
        let mut body = Text::new(self.views);
        body.mark(handler.span);
        let call = self.call_with(&mut body, func, &[Given::Pointer("data")]);
        if is_answer {
            body.line(&format!("return {call};"));
        } else {
            if !call.is_empty() {
                body.line(&format!("{call};"));
            }
            body.line(if event.is_answered() && !event.is_used_silently() {
                "return false;"
            } else {
                "return true;"
            });
        }
        let start = self.start(&mut body, "cx", &["data"]);
        t.needs.extend(&body.needs);
        self.before.push_str(&format!(
            "static bool {name}(void *cx, const void *data) {{\n{start}{}}}\n",
            body.out
        ));
        name
    }

    /// Calls a function of the component with values that somebody lends. An async one belongs to the instance from then on.
    pub(super) fn call_with(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        func: FuncId,
        given: &[Given],
    ) -> String {
        let cx = self.views.cx;
        let func = crate::analysis::target(cx.program, func);
        let f = &cx.program.funcs[func];
        t.need(Item::Func(func));
        let mut args = Vec::new();
        if cx.has_instance(func) {
            args.extend(self.pointer_for(func));
        }
        for (p, param) in cx.params(func).iter().enumerate() {
            let ty = f.locals[mosaic_ir::LocalId(f.captures + p as u32)].ty;
            let Some(given) = given.get(p) else {
                break;
            };
            let by_pointer = cx.layouts.get(ty).by_pointer();
            let place = match given {
                Given::Lent(name) if by_pointer => format!("*{name}"),
                Given::Lent(name) | Given::Here(name) => (*name).to_owned(),
                Given::Pointer(name) => {
                    let c_type = cx.ty(&mut t.needs, ty).trim_end().to_owned();
                    let star = if c_type.ends_with('*') { "" } else { " " };
                    format!("*({c_type}{star}const *){name}")
                }
            };
            args.push(if *param == Param::Given {
                cx.copy(&mut t.needs, ty, &place)
            } else if by_pointer {
                crate::types::owners::address(&place)
            } else {
                place
            });
        }
        let name = &cx.funcs[func];
        if !f.is_async {
            return self.without_result(t, func, format!("{name}({})", args.join(", ")));
        }
        if cx.is_unit(f.ret) {
            return format!("mos_task_own(&self->inst, {name}({}))", args.join(", "));
        }
        // Nobody wants the result.
        let c_type = t.ty(f.ret);
        t.line(&format!("{c_type}result;"));
        args.push("&result".into());
        t.line(&format!("mos_task *task = {name}({});", args.join(", ")));
        if let Some(drop) = cx.drop(&mut t.needs, f.ret, "result") {
            t.line(&format!("if (!task) {drop};"));
        }
        "mos_task_own(&self->inst, task)".into()
    }

    /// A call whose result nobody needs.
    fn without_result(&self, t: &mut Text<'v, 'c, 'p>, func: FuncId, call: String) -> String {
        let cx = self.views.cx;
        let ret = cx.program.funcs[func].ret;
        if cx.is_unit(ret) || !cx.layouts.get(ret).counted {
            return call;
        }
        let c_type = t.ty(ret);
        t.line(&format!("{c_type}result = {call};"));
        cx.drop(&mut t.needs, ret, "result").unwrap_or_default()
    }

    /// Waits for the first layout of a node, if a handler wants to know of it.
    pub(super) fn appear(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        at: &str,
        pos: u32,
    ) {
        let Some(wait) = &layer.wait else { return };
        let call = match layer.handler(EventId::Appear) {
            Some(handler) => {
                let handler = handler.clone();
                self.handler(t, &layer.name, &handler, EventId::Appear)
            }
            None => "NULL".into(),
        };
        let var = self.frame().var();
        t.line(&format!(
            "mos_appear({at}, {pos}, {call}, f, &{var}->{wait});"
        ));
    }

    /// `on disappear` of a layer whose node was taken away. If it `waits`, this is written where the node is taken away in a pass over the views, which
    /// runs no code of the program.
    pub(super) fn disappear(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        waits: bool,
    ) {
        let Some(wait) = &layer.wait else { return };
        let var = self.frame().var();
        let call = layer.handler(EventId::Disappear).map(|handler| {
            let handler = handler.clone();
            self.handler(t, &layer.name, &handler, EventId::Disappear)
        });
        t.line(&match call {
            Some(call) if waits => {
                format!("if (mos_appeared(&{var}->{wait})) mos_ending((mos_frame *){var}, {call});")
            }
            Some(call) => format!("if (mos_appeared(&{var}->{wait})) {call}({var}, NULL);"),
            None => format!("mos_appeared(&{var}->{wait});"),
        });
    }

    /// Sets the slots of a layer whose values changed. `number` is that of the layer.
    pub(super) fn slots(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        place: &str,
        number: &str,
        when: When,
    ) {
        let slots = layer.made.slots.clone();
        let deeper = usize::from(when != When::New);
        for slot in &slots {
            match slot.source {
                From::Code { code, expr } => {
                    let (program, may_miss) = (self.views.cx.program, slot.some.is_some());
                    let bits = self.bits(&reads::of_slot(program, self.plan.id, expr, may_miss));
                    let site = self.site();
                    let views = self.views;
                    let body = t.aside(deeper, |t| {
                        t.mark(expr.span);
                        t.code(&site, code, &mut |f| {
                            views.set_slot(f, place, number, slot, expr);
                        });
                    });
                    self.slot_when(t, bits, when, &body);
                }
                From::SelfWidth(widths) => {
                    let body = t.aside(deeper, |t| {
                        t.line(&format!(
                            "mos_set_bool({place}, MOS_AT_SLOT({number}, {}), {});",
                            slot.index,
                            in_range("self->size.width", widths)
                        ));
                    });
                    self.slot_when(t, self.size_bits(), when, &body);
                }
            }
        }
    }

    fn slot_when(&self, t: &mut Text<'v, 'c, 'p>, bits: u32, when: When, body: &str) {
        if when != When::Later || bits != 0 {
            self.when(t, bits, when == When::New, body);
        }
    }

    /// `theme:` of a node, which comes before everything else. If it is that of a use, and the root of the component can have one too, `below` is the
    /// layer of the use.
    pub(super) fn theme(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        place: &str,
        below: Option<&str>,
        when: When,
    ) {
        let Some(theme) = layer.theme else { return };
        let call = match below {
            Some(layer) => format!("mos_node_theme_around({place}, {layer}, "),
            None => format!("mos_node_theme({place}, "),
        };
        if let Some(spot) = layer.spot {
            let bits = self.bits(&reads::of(self.views.cx.program, self.plan.id, &theme.expr));
            let around = self.plan.around(Some(spot));
            let body = t.aside(usize::from(when != When::New), |t| {
                t.line(&format!("{call}{around}->theme);"));
            });
            self.slot_when(t, bits, when, &body);
            return;
        }
        self.with_theme(t, theme, when, &|theme| format!("{call}{theme})"));
    }

    /// Goes into a view with a theme that code looks at, whose number is given back for [`Writer::leave_spot`].
    pub(super) fn enter_spot(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: Option<&LayerPiece<'p>>,
        when: When,
    ) -> Option<usize> {
        let before = self.spot;
        let Some((spot, theme)) = layer.and_then(|l| Some((l.spot?, l.theme?))) else {
            return before;
        };
        let of = &self.plan.spots[spot];
        let field = &of.field;
        let var = self.frame().var();
        let around = self.plan.around(Some(spot));
        self.with_theme(t, theme, when, &|theme| {
            format!("mos_around_enter(&{around}, f, {}, {theme})", of.pos)
        });
        // The code in it hears of another theme, which can also come from around it.
        let mut map = [(0, 0); FACTS];
        for (cell, of) in self.plan.cells.iter_enumerated() {
            if let super::plan::How::Around(_, n) = of.how {
                map[n as usize] = (self.plan.dirty_of(super::plan::Source::Cell(cell)), 0);
            }
        }
        map[THEME] = (self.plan.dirty_of(super::plan::Source::Theme), 0);
        if map.iter().any(|(dirty, _)| *dirty != 0) {
            let table = self.named(&format!("{field}_cells"));
            if !self.before.contains(&format!("mos_follow {table}[]")) {
                let entries: Vec<String> = (map.iter())
                    .map(|(dirty, _)| format!("{{{}, 0}}", self.plan.bit_names(*dirty)))
                    .collect();
                self.before.push_str(&format!(
                    "static const mos_follow {table}[] = {{{}}};\n",
                    entries.join(", ")
                ));
            }
            t.line(&format!(
                "if (!{var}->link_{field}.to) mos_follow_start(&{var}->link_{field}, &{around}->source, &self->inst, {table});"
            ));
        }
        self.spot = Some(spot);
        before
    }

    /// Ends what the code in a view with a theme looks at, when a branch with it is taken away.
    pub(super) fn end_spot(&self, t: &mut Text<'v, 'c, 'p>, layer: &LayerPiece<'p>) {
        if let Some(spot) = layer.spot {
            let (var, field) = (self.frame().var(), &self.plan.spots[spot].field);
            t.line(&format!(
                "mos_around_leave(&{var}->{field}, &{var}->link_{field});"
            ));
        }
    }

    /// Does something with the value of `theme:`.
    fn with_theme(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        theme: &'p Code,
        when: When,
        with: &dyn Fn(&str) -> String,
    ) {
        let bits = self.bits(&reads::of(self.views.cx.program, self.plan.id, &theme.expr));
        let site = self.site();
        let ty = theme.expr.ty;
        let cx = self.views.cx;
        let body = t.aside(usize::from(when != When::New), |t| {
            t.code(&site, theme, &mut |f| {
                let val = f.wanted(&theme.expr, Want::Lent);
                let is_optional =
                    matches!(cx.program.types.get(cx.layouts.base(ty)), Ty::Optional(_));
                let text = if is_optional {
                    let has = f.has_value(&val, ty, true);
                    let inside = f.inside_some(&val, ty);
                    format!("{} ? {} : MOS_NO_THEME", has.at(prec::OR), inside.text)
                } else {
                    val.text.clone()
                };
                f.stmt(&with(&text), val.fx);
            });
        });
        self.slot_when(t, bits, when, &body);
    }

    /// Writes `body` for when one of these cells changed, or only once if there are none. When everything `is_new`, it is always needed.
    pub(super) fn when(&self, t: &mut Text<'v, 'c, 'p>, bits: u32, is_new: bool, body: &str) {
        if body.is_empty() {
            return;
        }
        if is_new {
            t.out.push_str(body);
        } else {
            let cond = self.changed(bits);
            t.braces(&format!("if ({cond})"), body);
        }
    }

    /// Watches the outermost node, when that is one which the component makes itself. The root of another component is there later.
    pub(super) fn watch_node(&self, t: &mut Text<'v, 'c, 'p>) {
        if self.is_instance()
            && matches!(self.plan.comp.kind, CompKind::View)
            && self.frame().yields == Yield::One
            && matches!(
                super::choice::root_piece(&self.frame().views),
                Some(Piece::Node(_))
            )
        {
            self.watch_root(t, "f->root", true);
        }
    }

    pub(super) fn site(&self) -> Site<'v, 'c, 'p> {
        Site {
            spot: self.spot,
            ..Site::show(self.views, self.plan, self.at)
        }
    }
}

/// `x >= 400 && x < 800`
fn in_range(x: &str, widths: Widths) -> String {
    let from = widths
        .from
        .is_finite()
        .then(|| format!("{x} >= {}", float32(widths.from.into())));
    let below = widths
        .below
        .is_finite()
        .then(|| format!("{x} < {}", float32(widths.below.into())));
    let all: Vec<String> = [from, below].into_iter().flatten().collect();
    if all.is_empty() {
        "true".into()
    } else {
        all.join(" && ")
    }
}
