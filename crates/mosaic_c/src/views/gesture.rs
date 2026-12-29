//! Instances that work on a node of somebody else: gestures, `draw` and `layout`; and the functions of the library that only make sense there.

use std::collections::BTreeSet;

use mosaic_abi::EventId;
use mosaic_ir::{CompKind, Expr, FuncId, Handler, HandlerEvent, LocalId, Ty};

use super::Views;
use super::frame::Writer;
use super::nodes::{Given, event_name};
use super::pixel::looks_with;
use super::reads;
use super::site::Site;
use super::text::Text;
use crate::code::Fun;
use crate::code::args::Want;
use crate::code::value::{Fx, Own, Stops, Val};
use crate::items::Item;
use crate::types::layout::Repr;
use crate::types::owners::address;

/// Paints, or measures and places something, and looks at nothing else.
const DRAWS: Fx = Fx {
    acts: true,
    sees: true,
    ..Fx::NONE
};
const LOOKS: Fx = Fx {
    sees: true,
    ..Fx::NONE
};

/// What the program can do to a canvas, with the types that the library takes: `*` for a pointer to a value, and a name for a struct.
const CANVAS: &[(&str, &[&str])] = &[
    ("arc", &["mos_point", "", "", "", "*mos_stroke"]),
    ("clip_path", &["path", ""]),
    ("clip_rect", &["*mos_rect", ""]),
    ("fill_circle", &["mos_point", "", "*mos_paint"]),
    ("fill_path", &["path", "*mos_paint"]),
    ("fill_rect", &["*mos_rect", "*mos_paint", ""]),
    ("image", &["", "*mos_rect"]),
    ("line", &["mos_point", "mos_point", "*mos_stroke"]),
    ("measure", &["", "*mos_font"]),
    ("restore", &[]),
    ("rotate", &[""]),
    ("save", &[]),
    ("scale", &[""]),
    ("sprites", &["", "sprites", ""]),
    ("stroke_circle", &["mos_point", "", "*mos_stroke"]),
    ("stroke_path", &["path", "*mos_stroke"]),
    ("stroke_rect", &["*mos_rect", "*mos_stroke", ""]),
    ("text", &["", "mos_point", "*mos_font", "", ""]),
    ("translate", &["mos_point"]),
];

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// What a new instance of a gesture, `draw` or `layout` does with the node that it is for.
    pub(super) fn behind(&mut self, t: &mut Text<'v, 'c, 'p>) {
        let plan = self.plan;
        match &plan.comp.kind {
            CompKind::View | CompKind::Service => return,
            CompKind::Platform(_) => {}
            CompKind::Gesture { phase, phases } => self.gesture(t, *phase, phases),
            CompKind::Draw(func) => {
                let own = self.named("paint");
                let mut body = Text::new(self.views);
                if !self.shade(&mut body) {
                    self.call_look(&mut body, *func, true);
                }
                let start = self.start(&mut body, "cx", &["canvas", "size"]);
                let head =
                    format!("static void {own}(void *cx, mos_canvas *canvas, mos_size size)");
                self.add(&head, &start, body);
                t.line(&format!("mos_node_draw(f->parent, {own}, self);"));
            }
            CompKind::Layout(func) => {
                let own = self.named("arrange");
                let mut body = Text::new(self.views);
                self.call_look(&mut body, *func, false);
                let start = self.start(&mut body, "cx", &["children", "limits"]);
                let head = format!(
                    "static mos_size {own}(void *cx, mos_children children, mos_limits limits)"
                );
                self.add(&head, &start, body);
                t.line(&format!("mos_node_arrange(f->parent, {own}, self);"));
            }
        }
        if plan.uses_size {
            let (width, height) = plan.sides;
            t.line(&format!(
                "mos_node_watch_size(f->parent, self, {width}, {height}, NULL);"
            ));
        }
    }

    /// Paints or arranges again when something has changed that it looks at.
    pub(super) fn look(&mut self, t: &mut Text<'v, 'c, 'p>) {
        let plan = self.plan;
        let (func, name) = match &plan.comp.kind {
            CompKind::Draw(func) => (looks_with(plan.comp, *func), "redraw"),
            CompKind::Layout(func) => (*func, "rearrange"),
            _ => return,
        };
        let bits = self.bits(&reads::of_func(self.views.cx.program, plan.id, func));
        if bits != 0 {
            t.line(&format!(
                "if ({}) mos_node_{name}(f->parent);",
                self.changed(bits)
            ));
        }
    }

    /// Calls `paint` or `arrange` with what the library gives.
    fn call_look(&mut self, t: &mut Text<'v, 'c, 'p>, func: FuncId, is_draw: bool) {
        let cx = self.views.cx;
        let func = crate::analysis::target(cx.program, func);
        let f = &cx.program.funcs[func];
        t.need(Item::Func(func));
        let mut args = Vec::new();
        if cx.has_instance(func) {
            args.extend(self.pointer_for(func));
        }
        let names = if is_draw {
            ["canvas", "size"]
        } else {
            ["children", "limits"]
        };
        for (p, name) in names.iter().enumerate().take(f.params as usize) {
            let ty = f.locals[LocalId(f.captures + p as u32)].ty;
            let layout = cx.layouts.get(ty);
            let c_type = cx.ty(&mut t.needs, ty).trim_end().to_owned();
            args.push(match layout.repr {
                Repr::Case { .. } => (*name).to_owned(),
                Repr::List(_) => {
                    let text = format!("({c_type}){name}");
                    if cx.params(func).get(p) == Some(&crate::context::Param::Given) {
                        cx.copy(&mut t.needs, ty, &text)
                    } else {
                        text
                    }
                }
                _ if layout.by_pointer() => format!("(const {c_type} *)&{name}"),
                _ => format!("*(const {c_type} *)&{name}"),
            });
        }
        let call = format!("{}({})", cx.funcs[func], args.join(", "));
        if is_draw {
            t.line(&format!("{call};"));
        } else {
            let c_type = t.ty(f.ret);
            t.line(&format!("{c_type}found = {call};"));
            t.line("return *(const mos_size *)&found;");
        }
    }

    /// Lets the node call the handlers of the phase that the gesture is in.
    fn gesture(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        phase: mosaic_ir::CellId,
        phases: &'p [Vec<Handler>],
    ) {
        let scene = |h: &Handler| match h.event {
            HandlerEvent::Scene(event) => Some(event),
            HandlerEvent::Comp(_) => None,
        };
        let mut events: BTreeSet<EventId> = phases.iter().flatten().filter_map(scene).collect();
        // However it ends, the next press begins in the first phase.
        if phases.len() > 1 {
            events.insert(EventId::PointerCancel);
        }
        let place = Site::new(self.views, self.plan, 0).place(phase);
        let mut entries = Vec::new();
        for event in events {
            let mut body = Text::new(self.views);
            let mut cases = Vec::new();
            for (number, handlers) in phases.iter().enumerate() {
                let text = body.aside(1, |body| {
                    for handler in handlers.iter().filter(|h| scene(h) == Some(event)) {
                        body.mark(handler.span);
                        self.answer(body, handler.func, event);
                    }
                });
                if !text.is_empty() {
                    cases.push((number, text));
                }
            }
            let all_same = phases.len() == 1;
            for (i, (number, text)) in cases.iter().enumerate() {
                if all_same {
                    let text = text.replace("\n  ", "\n");
                    body.out.push_str(text.strip_prefix("  ").unwrap_or(&text));
                    continue;
                }
                let word = if i == 0 { "if" } else { "else if" };
                body.braces(&format!("{word} (phase == {number})"), text);
            }
            if !all_same && !cases.is_empty() {
                let c_type = body.ty(self.plan.comp.cells[phase].ty);
                body.out
                    .insert_str(0, &format!("  {c_type}phase = {place};\n"));
            }
            if event == EventId::PointerCancel && phases.len() > 1 {
                let changed = self.plan.changed(phase);
                let text = body.aside(1, |t| {
                    t.line(&format!("{place} = 0;"));
                    if let Some(changed) = changed {
                        t.line(&format!("{changed};"));
                    }
                });
                body.braces(
                    &format!("if ({place} != 0 && !mos_has_press(&self->inst))"),
                    &text,
                );
            }
            body.line("return false;");
            let name = self.named(event.name());
            let start = self.start(&mut body, "cx", &["data"]);
            self.add(
                &format!("static bool {name}(void *cx, const void *data)"),
                &start,
                body,
            );
            entries.push(format!("{{{}, {name}}}", event_name(event)));
        }
        if entries.is_empty() {
            return;
        }
        let table = self.named("on");
        self.before.push_str(&format!(
            "static const mos_handler {table}[] = {{{}}};\n",
            super::style::wrapped(&entries)
        ));
        t.line(&format!(
            "mos_node_gesture(f->parent, {table}, {}, self);",
            entries.len()
        ));
    }

    /// Calls a handler, and returns `true` if it has used a key.
    fn answer(&mut self, t: &mut Text<'v, 'c, 'p>, func: FuncId, event: EventId) {
        let program = self.views.cx.program;
        let f = &program.funcs[func];
        let is_answer =
            event == EventId::Key && matches!(program.types.get(f.ret), Ty::Bool) && !f.is_async;
        let call = self.call_with(t, func, &[Given::Pointer("data")]);
        if is_answer {
            t.line(&format!("if ({call}) return true;"));
        } else if !call.is_empty() {
            t.line(&format!("{call};"));
        }
    }
}

impl<'c, 'p> Views<'c, 'p> {
    /// Functions of the library that work on an instance, or on what a `draw` or `layout` gets.
    pub(super) fn intrinsic<'q>(
        &self,
        site: Option<&Site<'_, 'c, 'p>>,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        if let Some(site) = site {
            // A gesture has no views itself.
            let of = match site.plan.comp.kind {
                CompKind::Gesture { .. } => "mos_user(&self->inst)",
                _ => "&self->inst",
            };
            if let Some(done) = of_instance(of, fun, name, args, e) {
                return Some(done);
            }
        }
        match name {
            "claim" if site.is_some() => {
                fun.stmt("mos_claim(&self->inst)", DRAWS);
                return Some(Val::constant("0", Own::Plain));
            }
            "router.view" => {
                let path = fun.wanted(args.first()?, Want::Lent);
                fun.need(Item::Routes);
                return Some(Val::given(
                    format!("{}({})", self.route_name, path.text),
                    path.fx.and(LOOKS),
                ));
            }
            _ => {}
        }
        if name.starts_with("testview.") || name.starts_with("found.") {
            return self.on_test(fun, name, args, e);
        }
        if let Some(name) = name.strip_prefix("canvas.") {
            let at = CANVAS.binary_search_by_key(&name, |entry| entry.0).ok()?;
            return Some(self.on_canvas(fun, name, CANVAS[at].1, args, e));
        }
        let name = name.strip_prefix("child.")?;
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        let vals = fun.operands(&wants);
        let mut fx = vals.iter().fold(LOOKS, |fx, v| fx.and(v.fx));
        let child = vals.first()?.text.clone();
        let c_type = self.cx.ty(&mut fun.needs, e.ty).trim_end().to_owned();
        Some(match name {
            "width" | "height" => Val::one(format!("mos_child_size({child}).{name}"), fx),
            "natural_width" => Val::one(format!("mos_child_natural_width({child})"), fx),
            "measure" => {
                let width = optional(fun, vals.get(1)?);
                let (temp, _) = fun.temp();
                fun.stmt(
                    &format!("mos_size {temp} = mos_child_measure({child}, {width})"),
                    fx,
                );
                Val::place(format!("*({c_type} *)&{temp}"), Own::Plain, Fx::NONE)
            }
            "place" => {
                let (x, y) = (vals.get(1)?.text.clone(), vals.get(2)?.text.clone());
                let width = optional(fun, vals.get(3)?);
                let height = optional(fun, vals.get(4)?);
                fx = fx.and(DRAWS);
                fun.stmt(
                    &format!("mos_child_place({child}, {x}, {y}, {width}, {height})"),
                    fx,
                );
                Val::constant("0", Own::Plain)
            }
            _ => return None,
        })
    }

    fn on_canvas<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        kinds: &[&str],
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Val {
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        let vals = fun.operands(&wants);
        if fun.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let mut fx = if name == "measure" { LOOKS } else { DRAWS };
        let mut all = Vec::new();
        for (i, (val, arg)) in vals.into_iter().zip(args).enumerate() {
            fx = fx.and(val.fx);
            let kind = if i == 0 {
                ""
            } else {
                kinds.get(i - 1).copied().unwrap_or("")
            };
            all.push(if let Some(c_type) = kind.strip_prefix('*') {
                let val = fun.placed(val, arg.ty);
                format!("(const {c_type} *){}", address(&val.text))
            } else if kind == "path" {
                let val = fun.placed(val, arg.ty);
                format!("(mos_path_commands){}", val.member("commands"))
            } else if kind == "sprites" {
                format!("(mos_sprites)({})", val.text)
            } else if kind.is_empty() {
                val.text
            } else {
                let val = fun.placed(val, arg.ty);
                format!("*(const {kind} *){}", address(&val.text))
            });
        }
        let call = format!("mos_canvas_{name}({})", all.join(", "));
        if name == "measure" {
            return Val::one(call, fx);
        }
        _ = e;
        fun.stmt(&call, fx);
        Val::constant("0", Own::Plain)
    }
}

/// A `px?` as the library takes it.
fn optional(_: &mut Fun<'_, '_>, val: &Val) -> String {
    val.text.clone()
}

/// What depends on the instance that calls it: `focus.back`, `focus.to`, `window.announce` and `window.close`.
pub(super) fn of_instance<'p>(
    of: &str,
    fun: &mut Fun<'_, 'p>,
    name: &str,
    args: &'p [Expr],
    e: &'p Expr,
) -> Option<Val> {
    if !["focus.back", "focus.to", "window.announce", "window.close"].contains(&name) {
        return None;
    }
    let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
    let vals = fun.operands(&wants);
    let call = match (name, &vals[..]) {
        ("focus.to", [id]) => format!("mos_focus_in({of}, {})", id.text),
        ("focus.back", _) => format!("mos_focus_back(mos_window_in({of}))"),
        ("window.announce", [text, urgent]) => format!(
            "mos_window_announce(mos_window_in({of}), {}, {})",
            text.text, urgent.text
        ),
        ("window.close", _) => format!("mos_window_close(mos_window_in({of}))"),
        _ => return None,
    };
    let fx = Fx {
        stops: Stops::Any,
        ..DRAWS
    };
    let fx = vals.iter().fold(fx, |fx, val| val.fx.and(fx));
    Some(fun.called(call, e.ty, fx))
}
