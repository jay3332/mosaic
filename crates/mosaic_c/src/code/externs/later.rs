//! Async functions of libraries. The program calls a function that puts everything into a block for the call and gives a `mos_task *`.
//!
//! In C and Rust the foreign function is an ordinary one, which runs on another thread: `f_run` calls it there and uses nothing but the block. In
//! Swift it is `async`, and that thread waits for it.
//! `f_done` runs on the thread of the program again: it ends the block, checks the result, and gives it to the task that waits, or drops it if
//! none waits any more. A function in JavaScript starts at once, and its engine calls `f_done` when the promise has a value.

use std::fmt::Write;

use mosaic_ir::{ExternId, FuncId, LocalId, TyId};

use super::c::{Foreign, Wire};
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::names::plain;

/// What the block of a call has for the arguments.
#[derive(Default)]
struct Kept {
    /// The fields.
    fields: String,
    /// Statements that fill them.
    start: String,
    /// Statements that end them.
    end: String,
}

impl Cx<'_> {
    /// Makes the call one more owner of an argument.
    fn hold(&self, needs: &mut Needs, kept: &mut Kept, ty: TyId, name: &str, value: &str) {
        let place = format!("c->{name}");
        _ = writeln!(kept.fields, "  {} {name};", self.ty(needs, ty));
        _ = writeln!(kept.start, "  {place} = {value};");
        if let Some(keep) = self.keep(needs, ty, &place) {
            _ = writeln!(kept.start, "  {keep};");
        }
        if let Some(drop) = self.drop(needs, ty, &place) {
            _ = writeln!(kept.end, "  {drop};");
        }
    }

    /// The parameter of an argument, and the text of its value.
    fn given(&self, needs: &mut Needs, ty: TyId, name: &str) -> (String, String) {
        let head = format!("{}{name}", self.param_ty(needs, ty));
        (head, self.value_of(name, ty))
    }

    /// The type that a call gives, and the kind of its operation.
    fn operation(&self, needs: &mut Needs, func: FuncId) -> String {
        let ret = self.layouts.base(self.program.funcs[func].ret);
        needs.add(Item::Operation(ret));
        self.operation_kind(ret)
    }

    /// The last statement of `f_done`.
    fn finish(&self, needs: &mut Needs, ret: TyId) -> String {
        let Some(_) = self.result_name(ret) else {
            return "  if (op) mos_finished(op, NULL);\n".into();
        };
        let finish = "  if (op) mos_finished(op, &result);\n";
        self.drop(needs, ret, "result").map_or_else(
            || finish.to_owned(),
            |drop| format!("{finish}  else {drop};\n"),
        )
    }

    /// For a function in C.
    pub(super) fn define_c_later(&self, out: &mut Pieces, func: FuncId, foreign: &mut Foreign) {
        let above = self.above(foreign, func, |name, _| format!("c->{name}"));
        let foreign = &*foreign;
        let f = &self.program.funcs[func];
        let name = &self.funcs[func];
        let mut needs = Needs::default();
        let mut kept = Kept::default();
        let (mut params, mut args) = (Vec::new(), Vec::new());
        // What the function gives: the field, the type and how it crosses.
        let mut given: Vec<(&str, TyId, &Wire)> = Vec::new();
        given.extend(foreign.ret.iter().map(|(ty, wire)| ("given", *ty, wire)));
        for (p, (param, ty, wire, is_out)) in foreign.params.iter().enumerate() {
            if *is_out {
                given.push((param, *ty, wire));
                args.push(format!("&c->{param}"));
                if foreign.count(param).is_some() {
                    args.push(format!("&c->{param}_count"));
                }
                continue;
            }
            let (head, value) = self.given(&mut needs, *ty, param);
            params.push(head);
            if let Wire::Items(_) = wire {
                self.hold(&mut needs, &mut kept, *ty, param, &value);
                args.extend([format!("c->{param}->at"), format!("c->{param}->head.count")]);
                continue;
            }
            if let Wire::Called(of) = wire {
                let new = self.new_called(&mut needs, func, *of, &value, foreign.is_kept(p));
                _ = writeln!(kept.fields, "  mos_callback *{param};\n  void *{param}_c;");
                // No call of it comes from the thread of the program before the function has ended.
                _ = writeln!(
                    kept.start,
                    "  c->{param} = {new};\n  c->{param}->during = false;\n  c->{param}_c = mos_callback_number(c->{param});"
                );
                _ = writeln!(kept.end, "  mos_callback_over(c->{param});");
                args.push(format!("c->{param}_c"));
                continue;
            }
            if self.layouts.get(*ty).counted {
                self.hold(&mut needs, &mut kept, *ty, param, &value);
            }
            let wire_ty = self.wire_ty(wire);
            _ = writeln!(kept.fields, "  {wire_ty}{param}_c;");
            _ = writeln!(
                kept.start,
                "  c->{param}_c = {};",
                self.to_wire(wire, &value, Some("&c->call"))
            );
            let is_struct = matches!(wire, Wire::Struct(_));
            args.push(format!("{}c->{param}_c", if is_struct { "&" } else { "" }));
        }
        if foreign.count("given").is_some() {
            args.push("&c->given_count".into());
        }
        let mut call = String::new();
        let (mut before, mut taken, mut unwanted, mut texts) =
            (String::new(), String::new(), String::new(), String::new());
        let mut results = Vec::new();
        for (i, (place, ty, wire)) in given.iter().enumerate() {
            let wire_ty = self.wire_ty(wire);
            _ = writeln!(kept.fields, "  {wire_ty}{place};");
            // A call that is cancelled may never begin, and then this is what it gives.
            _ = writeln!(kept.start, "  memset(&c->{place}, 0, sizeof c->{place});");
            _ = writeln!(before, "  {wire_ty}{place} = c->{place};");
            if foreign.count(place).is_some() {
                _ = writeln!(kept.fields, "  int64_t {place}_count;");
                _ = writeln!(kept.start, "  c->{place}_count = 0;");
                _ = writeln!(before, "  int64_t {place}_count = c->{place}_count;");
            }
            let part = if given.len() == 1 {
                "result".to_owned()
            } else {
                format!("result._{i}")
            };
            taken += &self.take_wire(&mut needs, foreign, *ty, wire, place, &part);
            results.push((*wire, part));
            let mut inside = Vec::new();
            self.inside(wire, place, &mut inside);
            for (wire, place) in inside {
                match wire {
                    // The library can change its memory as soon as another function of it runs.
                    Wire::Text { .. } | Wire::Copied { .. } => {
                        let copy = match foreign.count(&place) {
                            Some(_) => format!(
                                "mos_foreign_copy_counted(c->{place}, c->{place}_count, sizeof *c->{place})"
                            ),
                            None => format!("mos_foreign_copy(c->{place})"),
                        };
                        if foreign.is_freed(&place) {
                            _ = writeln!(call, "  const void *{place} = c->{place};");
                        }
                        _ = writeln!(call, "  c->{place} = {copy};");
                        _ = writeln!(texts, "  mos_foreign_uncopy({place});");
                    }
                    Wire::Handle { of, .. } => {
                        let Some((_, _, close)) = self.close_name(of) else {
                            continue;
                        };
                        let close = match foreign.above {
                            0 => format!("{close}({place})"),
                            // Another call can have what it keeps open.
                            count => format!(
                                "mos_foreign_drop(mos_foreign_from({place}, {close}, mos_above, {count}))"
                            ),
                        };
                        _ = writeln!(unwanted, "    if ({place}) {close};");
                    }
                    _ => {}
                }
            }
        }
        let first = match &foreign.ret {
            Some((_, Wire::Struct(_))) => {
                args.push("&c->given".into());
                String::new()
            }
            Some(_) => "c->given = ".to_owned(),
            None => String::new(),
        };
        call.insert_str(
            0,
            &format!("  {first}{}({});\n", foreign.link_name, args.join(", ")),
        );
        let result = self
            .result_name(f.ret)
            .map_or(String::new(), |name| format!("  {name} result;\n"));
        let finish = if result.is_empty() { "NULL" } else { "&result" };
        call += &foreign.frees(str::to_owned);
        // The arguments are there until then, because what the call gives can need the handles among them.
        let end = format!("{texts}{}  mos_foreign_call_free(&c->call);\n", kept.end);
        let indented: String = end.lines().map(|line| format!("  {line}\n")).collect();
        let holds = self.holds(
            foreign,
            func,
            &results,
            |name, _| format!("c->{name}"),
            |name| format!("c->{name}"),
        );
        let gives_handle = given.iter().any(|(_, _, wire)| {
            let mut inside = Vec::new();
            self.inside(wire, "", &mut inside);
            (inside.iter()).any(|(wire, _)| matches!(wire, Wire::Handle { .. }))
        });
        // C goes on using what it keeps, also when nobody waits for the call.
        match gives_handle {
            true => taken += &holds,
            false => before += &holds,
        }
        // Handles that nobody takes are closed, and nothing is checked.
        let done = format!(
            "{before}{above}  if (!op) {{\n{unwanted}{indented}    return;\n  }}\n{result}{taken}{end}  mos_finished(op, {finish});\n"
        );
        let kind = self.operation(&mut needs, func);
        params.push("mos_at at".into());
        out.need_all(self, &needs);
        self.declare_c(out, foreign);
        out.push_function(&format!(
            "typedef struct {name}_call {{\n  mos_foreign_call call;\n{}}} {name}_call;\n",
            kept.fields
        ));
        self.push_run_and_done(out, name, &call, &done);
        out.push_function(&format!(
            "static mos_task *{name}({}) {{\n  {name}_call *c = ({name}_call *)mos_foreign_call_new(sizeof *c, {name}_run, {name}_done, at);\n{}  return mos_foreign_call_start(&c->call, &{kind});\n}}\n",
            params.join(", "),
            kept.start
        ));
    }

    fn push_run_and_done(&self, out: &mut Pieces, name: &str, run: &str, done: &str) {
        if !run.is_empty() {
            out.push_function(&format!(
                "static void {name}_run(mos_work *work) {{\n  {name}_call *c = ({name}_call *)work;\n{run}}}\n"
            ));
        }
        out.push_function(&format!(
            "static void {name}_done(mos_work *work, mos_op *op) {{\n  {name}_call *c = ({name}_call *)work;\n  mos_at at = c->call.at;\n  MOS_UNUSED(at);\n{done}}}\n"
        ));
    }

    /// For a function in Rust, Swift or JavaScript.
    pub(super) fn define_packed_later(
        &self,
        out: &mut Pieces,
        func: FuncId,
        library: ExternId,
        index: u32,
    ) {
        let f = &self.program.funcs[func];
        let name = &self.funcs[func];
        let is_linked = self.is_linked(library);
        let link = self.packed_name(library, func);
        let mut needs = Needs::default();
        let mut kept = Kept::default();
        let (mut params, mut pack, mut left) = (Vec::new(), String::new(), String::new());
        for p in 0..f.params {
            let local = &f.locals[LocalId(f.captures + p)];
            let param = format!("{}_{p}", plain(local.name.as_str()));
            let (head, value) = self.given(&mut needs, local.ty, &param);
            params.push(head);
            if self.function_parts(local.ty).is_some() {
                pack += &self.pack_callback(&mut needs, func, local.ty, &value, p);
                _ = writeln!(left, "  mos_callback_left(callback_{p});");
                continue;
            }
            _ = writeln!(pack, "  {};", self.pack_place(&mut needs, local.ty, &value));
            // The others are in the block of bytes as a copy.
            if !self.handles(local.ty).is_empty() {
                self.hold(&mut needs, &mut kept, local.ty, &param, &value);
            }
        }
        params.push("mos_at at".into());
        let (mut above, mut above_start) = (None, "");
        if self.keeps_others(func) {
            above = Some("&c->above");
            above_start = "  mos_pack_start(&c->above);\n  p->above = &c->above;\n";
            kept.fields.push_str("  mos_pack above;\n");
            kept.end.push_str("  mos_pack_end(&c->above);\n");
        }
        // The arguments are there until then, because what the call gives can need the handles among them.
        let end = format!(
            "  mos_answer_end(&answer);\n  mos_pack_end(&c->args);\n{}  mos_foreign_call_free(&c->call);\n",
            kept.end
        );
        let taken = self.take_answer(&mut needs, func, above, Some(&end));
        let finish = self.finish(&mut needs, f.ret);
        let unwanted: String = end.lines().map(|line| format!("  {line}\n")).collect();
        let done = format!(
            "  mos_answer answer = c->answer;\n  if (!op && answer.state != MOS_GIVEN) {{\n{unwanted}    return;\n  }}\n{taken}{end}{finish}"
        );
        let kind = self.operation(&mut needs, func);
        let (run, run_name, lend, start) = if is_linked {
            let call = format!("  {link}(c->args.at, c->args.count, &c->answer);\n");
            (
                if self.is_swift(library) {
                    format!("  mos_swift_waits(1);\n{call}  mos_swift_waits(-1);\n")
                } else {
                    call
                },
                format!("{name}_run"),
                "  p->call = &c->call;\n",
                // Another thread can't call them in this turn.
                format!("{left}  return mos_foreign_call_start(&c->call, &{kind});\n"),
            )
        } else {
            (
                String::new(),
                "NULL".to_owned(),
                "",
                format!(
                    "  mos_task *op = mos_op_new(&{kind});\n  mos_js_start(&{link}, p->at, p->count, op, &c->call.work, &c->answer);\n{left}  return op;\n"
                ),
            )
        };
        out.need_all(self, &needs);
        self.declare_once(out, library, func);
        out.push_function(&format!(
            "typedef struct {name}_call {{\n  mos_foreign_call call;\n  mos_pack args;\n  mos_answer answer;\n{}}} {name}_call;\n",
            kept.fields
        ));
        self.push_run_and_done(out, name, &run, &done);
        out.push_function(&format!(
            "static mos_task *{name}({}) {{\n  {name}_call *c = ({name}_call *)mos_foreign_call_new(sizeof *c, {run_name}, {name}_done, at);\n  c->answer = (mos_answer){{0}};\n  mos_pack *p = &c->args;\n  mos_pack_start(p);\n{lend}{above_start}{pack}{}{start}}}\n",
            params.join(", "),
            kept.start
        ));
        out.use_foreign(library, index);
    }
}
