//! What views carry to other places, and what takes it: `carry: task`, `on drop(task: Task, before: Task?) => …`. The library finds the
//! views and the places, and asks functions that are written here for the values.

use std::collections::BTreeSet;

use mosaic_abi::EventId;
use mosaic_ir::carry::Carries;
use mosaic_ir::{Code, Handler, HandlerEvent, Program, TyId, View};

use super::frame::Writer;
use super::nodes::{Given, When};
use super::plan::{ForPiece, LayerPiece};
use super::reads;
use super::site::Site;
use super::text::Text;
use crate::code::Fun;
use crate::code::args::Want;
use crate::code::value::{Fx, Stops, Val, prec};
use crate::items::{Item, Op};
use crate::types::layout::Repr;
use crate::types::owners::address;

/// A handler of the program can do anything.
const HANDLES: Fx = Fx {
    stops: Stops::Any,
    acts: true,
    sees: true,
    changes: true,
    ..Fx::NONE
};

/// The numbers of what the targets of a program take, and of the items between which they put it. What was put there is looked for among
/// items of its own type.
pub(super) fn targets(program: &Program) -> BTreeSet<(i32, i32)> {
    let mut found = BTreeSet::new();
    let mut add = |handlers: &[Handler]| {
        for handler in handlers.iter().filter(|h| program.is_for_carried(h)) {
            let (what, before) = program.numbers(handler.func);
            found.insert((what, what));
            if before != 0 {
                found.insert((what, before));
            }
        }
    };
    for comp in &program.comps {
        for block in &comp.blocks {
            each_target(&block.views, &mut add);
        }
    }
    found
}

/// Calls `look` with the handlers of these views, and of uses. What is in a block of its own isn't looked at.
fn each_target(views: &[View], look: &mut dyn FnMut(&[Handler])) {
    for view in views {
        match view {
            View::Node(node) => {
                look(&node.handlers);
                each_target(&node.children, look);
            }
            View::Comp(usage) => look(&usage.outer_handlers),
            _ => {}
        }
    }
}

impl<'v, 'c, 'p> Writer<'v, 'c, 'p> {
    /// Tells the library what a layer of a new view takes.
    pub(super) fn takes(&mut self, t: &mut Text<'v, 'c, 'p>, layer: &LayerPiece<'p>, place: &str) {
        let program = self.views.cx.program;
        let mut entries = Vec::new();
        for handler in layer.handlers {
            if handler.event != HandlerEvent::Scene(EventId::Drop) {
                continue;
            }
            let (what, before) = program.numbers(handler.func);
            let is_asked = program.takes(handler.func).is_asked;
            let name = self.take(t, &layer.name, handler);
            entries.push(format!("{{{what}, {before}, {is_asked}, {name}}}"));
        }
        if entries.is_empty() {
            return;
        }
        let table = format!("{}_takes", layer.name);
        self.before.push_str(&format!(
            "static const mos_take {table}[] = {{{}}};\n",
            super::style::wrapped(&entries)
        ));
        let var = self.frame().var();
        t.line(&format!(
            "mos_node_takes({place}, {table}, {}, {var});",
            entries.len()
        ));
    }

    /// The function that the library calls for a handler for `drop`.
    fn take(&mut self, t: &mut Text<'v, 'c, 'p>, start: &str, handler: &Handler) -> String {
        let cx = self.views.cx;
        let program = cx.program;
        let name = self.views.global(format!("{start}_drop"));
        let takes = program.takes(handler.func);
        let mut body = Text::new(self.views);
        body.mark(handler.span);
        let mut given = vec![Given::Pointer("value")];
        let mut end = None;
        if takes.before.is_some() {
            let f = &program.funcs[handler.func];
            let ty = f.locals[mosaic_ir::LocalId(f.captures + 1)].ty;
            self.item_behind(&mut body, ty);
            end = cx.drop(&mut body.needs, ty, "next");
            given.push(Given::Here("next"));
        }
        if takes.is_asked {
            given.push(Given::Lent("asks"));
        }
        let call = self.call_with(&mut body, handler.func, &given);
        match (takes.is_asked, end) {
            (true, None) => body.line(&format!("return {call};")),
            (true, Some(end)) => {
                body.line(&format!("bool result = {call};"));
                body.line(&format!("{end};"));
                body.line("return result;");
            }
            (false, end) => {
                for line in [Some(call), end].into_iter().flatten() {
                    if !line.is_empty() {
                        body.line(&format!("{line};"));
                    }
                }
                body.line("return true;");
            }
        }
        let start = self.start(&mut body, "cx", &["value", "before", "asks"]);
        t.needs.extend(&body.needs);
        t.problems.append(&mut body.problems);
        self.before.push_str(&format!(
            "static bool {name}(void *cx, const void *value, const void *before, bool asks) {{\n{start}{}}}\n",
            body.out
        ));
        name
    }

    /// Makes the variable `next`, an optional of this type, out of the pointer `before`.
    fn item_behind(&self, body: &mut Text<'v, 'c, 'p>, ty: TyId) {
        let cx = self.views.cx;
        let inner = cx.program.types.without_optional(ty);
        let c_type = body.ty(ty);
        body.line(&format!("{c_type}next = {};", cx.none(ty)));
        let inner_type = body.ty(inner);
        let space = if inner_type.ends_with('*') { "" } else { " " };
        let there = format!("*({}{space}const *)before", inner_type.trim_end());
        let copy = cx.copy(&mut body.needs, inner, &there);
        let some = match cx.layouts.get(ty).repr {
            Repr::Opt(_) => {
                let name = c_type.trim_end();
                format!("({name}){{.value = {copy}, .has = true}}")
            }
            Repr::OptBox(of) => {
                body.need(Item::Box(cx.layouts.base(of)));
                let name = cx.layouts.box_name(of).to_owned();
                let line = format!("{inner_type}item = {copy};");
                let text = body.aside(1, |t| {
                    t.line(&line);
                    t.line(&format!("next = {name}_new(&item);"));
                });
                body.braces("if (before)", &text);
                return;
            }
            Repr::OptBool => format!("(uint8_t){copy}"),
            _ => copy,
        };
        body.line(&format!("if (before) next = {some};"));
    }

    /// The bits that say that a layer carries something now or doesn't any more. The value itself is asked for when it is needed.
    pub(super) fn carry_bits(&self, layer: &LayerPiece<'p>) -> u32 {
        let program = self.views.cx.program;
        let carry = layer.carry.filter(|carry| carry.is_optional);
        carry.map_or(0, |carry| {
            self.bits(&reads::of(program, self.plan.id, &carry.value.expr))
        })
    }

    /// Tells the library what a layer carries.
    pub(super) fn carries(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        layer: &LayerPiece<'p>,
        place: &str,
        when: When,
    ) {
        let Some(carry) = layer.carry else { return };
        let (code, what) = (carry.value, carry.what);
        let bits = self.carry_bits(layer);
        if when == When::Later && bits == 0 {
            return;
        }
        let bring = self.bring(t, &layer.name, code);
        let (site, var) = (self.site(), self.frame().var());
        let body = t.aside(usize::from(when != When::New), |t| {
            t.mark(code.expr.span);
            if !carry.is_optional {
                t.line(&format!("mos_node_carry({place}, {what}, {bring}, {var});"));
                return;
            }
            t.code(&site, code, &mut |f| {
                let val = f.wanted(&code.expr, Want::Lent);
                let has = f.has_value(&val, code.expr.ty, true);
                f.stmt(
                    &format!(
                        "mos_node_carry({place}, {} ? {what} : 0, {bring}, {var})",
                        has.at(prec::OR)
                    ),
                    HANDLES.and(has.fx),
                );
            });
        });
        self.when(t, bits, when == When::New, &body);
    }

    /// The function that gives the library what a layer carries.
    fn bring(&mut self, t: &mut Text<'v, 'c, 'p>, start: &str, code: &'p Code) -> String {
        if let Some(name) = self.brings.get(start) {
            return name.clone();
        }
        let name = self.views.global(format!("{start}_carry"));
        self.brings.insert(start.to_owned(), name.clone());
        let cx = self.views.cx;
        let ty = code.expr.ty;
        let inner = cx.program.types.without_optional(ty);
        let site = Site {
            spot: self.spot,
            ..Site::new(self.views, self.plan, self.at)
        };
        let give = |f: &mut Fun<'_, 'p>, val: Val| {
            let val = f.placed(val, inner);
            let hash = cx.op(&mut f.needs, Op::Hash, inner, &val.text, "");
            f.stmt(
                &format!("done = to(with, {}, {hash})", address(&val.text)),
                HANDLES.and(val.fx),
            );
        };
        let mut body = Text::new(self.views);
        body.line("bool done = false;");
        body.mark(code.expr.span);
        body.code(&site, code, &mut |f| {
            // The handler may change what the value is from.
            let val = f.wanted(&code.expr, Want::Own);
            if inner == ty {
                give(f, val);
                return;
            }
            let val = f.settled(val, ty);
            let has = f.has_value(&val, ty, true);
            let val = f.inside_some(&val, ty);
            let ((), set) = f.inside(|f| {
                f.enter();
                give(f, val);
                f.leave();
            });
            f.braces(&format!("if ({})", has.text), &set);
        });
        body.line("return done;");
        let start = self.start(&mut body, "cx", &["to", "with"]);
        t.needs.extend(&body.needs);
        t.problems.append(&mut body.problems);
        self.before.push_str(&format!(
            "static bool {name}(void *cx, mos_brought *to, void *with) {{\n{start}{}}}\n",
            body.out
        ));
        name
    }

    /// Tells the library of a new `for` whose items can have places between them.
    pub(super) fn note_items(
        &mut self,
        t: &mut Text<'v, 'c, 'p>,
        each: &ForPiece<'p>,
        parent: &str,
    ) {
        if each.places.is_empty() {
            return;
        }
        let entries: Vec<String> = (each.places.iter())
            .map(|(what, before, is_sure)| format!("{{{what}, {before}, {is_sure}}}"))
            .collect();
        let table = format!("{}_places", self.plan.frames[each.frame].name);
        self.before.push_str(&format!(
            "static const mos_places {table}[] = {{{}}};\n",
            super::style::wrapped(&entries)
        ));
        t.line(&format!(
            "if (dirty == UINT32_MAX) mos_node_items({parent}, {}, f, {}, {table}, {}, {});",
            self.count_of(each),
            each.pos,
            entries.len(),
            self.views.cx.at(each.line)
        ));
    }

    /// The same before it is taken away.
    pub(super) fn forget_items(&self, t: &mut Text<'v, 'c, 'p>, each: &ForPiece<'p>) {
        if !each.places.is_empty() {
            t.line(&format!("mos_node_items_end({});", self.count_of(each)));
        }
    }

    fn count_of(&self, each: &ForPiece<'p>) -> String {
        let list = if each.lazy { "each.count" } else { "count" };
        format!("&{}->{}.{list}", self.frame().var(), each.name)
    }
}

/// What a `for` can be for: the numbers of targets, and whether its items carry what goes between those.
pub(super) fn places(
    program: &Program,
    targets: &BTreeSet<(i32, i32)>,
    comp: mosaic_ir::CompId,
    body: mosaic_ir::BlockId,
) -> Vec<(i32, i32, bool)> {
    let of = |&(what, before): &(i32, i32)| {
        let carries = program.carries(comp, body, what, before);
        (carries != Carries::No).then_some((what, before, carries == Carries::Yes))
    };
    targets.iter().filter_map(of).collect()
}
