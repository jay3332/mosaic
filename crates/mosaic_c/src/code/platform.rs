//! What the platform does: the clock, files, the clipboard, … A service that no component of the program replaces is a few functions of the
//! runtime library. Others belong to the [`crate::host::Host`].

use mosaic_ir::{Const, Expr, ExprKind, FuncId, ServiceId, Ty, TyId, intrinsics};

use super::Fun;
use super::args::Want;
use super::intrinsic::STOPS;
use super::value::{Fx, Own, Val};
use crate::background::Apart;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};
use crate::types::layout::Repr;

/// Happens outside of the program, and gives what others can change.
pub(super) const ACTS: Fx = Fx {
    acts: true,
    sees: true,
    ..Fx::NONE
};
pub(crate) const SEES: Fx = Fx {
    sees: true,
    ..Fx::NONE
};

/// Functions that give their result at once.
const NOW: &[(&str, &str, Fx)] = &[
    ("camera.sight", "mos_camera_sight", SEES),
    ("camera.start", "mos_camera_start", ACTS),
    ("camera.stop", "mos_camera_stop", ACTS),
    ("cli.fact", "mos_cli_fact", Fx::NONE),
    ("cli.finish", "mos_cli_finish", ACTS),
    ("cli.given", "mos_cli_given", Fx::NONE),
    ("cli.leave", "mos_cli_leave", ACTS),
    ("cli.put", "mos_cli_put", ACTS),
    ("clock.now", "mos_clock_now", SEES),
    ("doorway.close", "mos_door_close", ACTS),
    ("doorway.open", "mos_door_open", ACTS),
    ("focus.clear", "mos_focus_clear", ACTS),
    ("haptics.tap", "mos_haptics_tap", ACTS),
    ("http.hang_up", "mos_http_close", ACTS),
    ("http.is_there", "mos_http_is_there", SEES),
    // On a page, the first call says that somebody will ask, so it stays also where nobody looks at the number.
    ("http.left", "mos_http_left", ACTS),
    ("http.new_line", "mos_http_line", ACTS),
    ("microphone.close", "mos_microphone_close", ACTS),
    ("microphone.open", "mos_microphone_open", ACTS),
    ("notifications.withdraw", "mos_notifications_withdraw", ACTS),
    ("open_window", "mos_window_of_app", ACTS),
    ("pad_port.axes", "mos_pad_axes", SEES),
    ("pad_port.rumble", "mos_pad_rumble", ACTS),
    ("page_is_on_apple", "mos_page_is_on_apple", Fx::NONE),
    ("random.float", "mos_random_float", ACTS),
    ("random.fresh", "mos_random_fresh", ACTS),
    ("storage.get", "mos_storage_get", SEES),
    ("storage.remove", "mos_storage_remove", ACTS),
    ("storage.set", "mos_storage_set", ACTS),
    ("system.language", "mos_system_language", SEES),
    ("system.platform", "mos_system_platform", SEES),
    ("tape.adjust", "mos_tape_adjust", ACTS),
    ("tape.begin", "mos_tape_begin", ACTS),
    ("tape.close", "mos_tape_close", ACTS),
    ("tape.end", "mos_tape_end", ACTS),
    ("tape.follow", "mos_tape_follow", ACTS),
    ("tape.has_volume", "mos_tape_has_volume", SEES),
    ("tape.hold", "mos_tape_hold", ACTS),
    ("tape.load", "mos_tape_load", ACTS),
    ("tape.loudness", "mos_tape_loudness", ACTS),
    ("tape.move", "mos_tape_move", ACTS),
    ("tape.picture", "mos_tape_picture", SEES),
    ("tape.run", "mos_tape_run", ACTS),
    ("tape.show", "mos_tape_show", ACTS),
    ("tape.show_nothing", "mos_tape_show_nothing", ACTS),
    ("window.open_url", "mos_window_open_url", ACTS),
    ("wire.close", "mos_socket_close", ACTS),
    ("zone_now", "mos_clock_now", SEES),
    ("zone_offset", "mos_clock_utc_offset", SEES),
    ("zone_offset_in", "mos_zone_offset", SEES),
];

/// Functions that give it later, to a `mos_op`, with the type that the library gives.
const LATER: &[(&str, &str, &str)] = &[
    ("camera.news", "mos_camera_news", "mos_camera_sees"),
    ("camera.shoot", "mos_camera_shoot", "mos_shot"),
    ("cli.chunk", "mos_cli_chunk", "mos_str"),
    ("cli.screen", "mos_cli_screen", "bool"),
    (
        "clipboard.read_picture",
        "mos_clipboard_read_picture",
        "mos_bytes",
    ),
    ("clipboard.read_text", "mos_clipboard_read_text", "mos_str"),
    (
        "clipboard.write_picture",
        "mos_clipboard_write_picture",
        "bool",
    ),
    ("clipboard.write_text", "mos_clipboard_write_text", "bool"),
    ("clock.frame", "mos_clock_frame", "double"),
    ("decode_picture", "mos_picture_decode", "mos_converted"),
    ("doorway.hear", "mos_door_hear", "mos_str"),
    ("encode_picture", "mos_picture_encode", "mos_converted"),
    ("files.alter", "mos_files_change", "mos_file_done"),
    ("files.append", "mos_files_append", "mos_file_done"),
    ("files.choose", "mos_files_choose", "mos_file_list"),
    ("files.differs", "mos_files_changed", "uint8_t"),
    ("files.entries", "mos_files_entries", "mos_file_entries"),
    ("files.entry", "mos_files_entry", "mos_file_entry"),
    ("files.pick", "mos_files_pick", "mos_file_list"),
    ("files.read", "mos_files_read", "mos_file_text"),
    ("files.read_bytes", "mos_files_read_bytes", "mos_file_bytes"),
    ("files.read_part", "mos_files_part", "mos_file_bytes"),
    ("files.remove", "mos_files_remove", "mos_file_done"),
    ("files.save_as", "mos_files_save_as", "bool"),
    ("files.whole_path", "mos_files_whole_path", "mos_file_text"),
    ("files.write", "mos_files_write", "mos_file_done"),
    (
        "files.write_bytes",
        "mos_files_write_bytes",
        "mos_file_done",
    ),
    ("http.exchange", "mos_http_send", "mos_http_result"),
    ("http.hear", "mos_http_hear", "mos_http_part"),
    ("http.open", "mos_http_open", "mos_http_result"),
    ("location.allowed", "mos_location_allowed", "int32_t"),
    ("location.measured", "mos_location_measured", "mos_located"),
    ("microphone.news", "mos_microphone_news", "mos_heard"),
    ("next_turn", "mos_next_turn", "uint8_t"),
    (
        "notifications.question",
        "mos_notifications_question",
        "int32_t",
    ),
    ("notifications.request", "mos_notifications_request", "bool"),
    (
        "notifications.schedule",
        "mos_notifications_schedule",
        "uint8_t",
    ),
    (
        "notifications.schedule_place",
        "mos_notifications_schedule_place",
        "uint8_t",
    ),
    ("notifications.show", "mos_notifications_show", "bool"),
    (
        "notifications.show_place",
        "mos_notifications_show_place",
        "bool",
    ),
    ("pad_port.next", "mos_pad_next", "mos_pad_news"),
    ("pad_port.type", "mos_pad_type", "bool"),
    ("share.send", "mos_share_send", "uint8_t"),
    ("speech.utter", "mos_speech_utter", "uint8_t"),
    ("storage.changed", "mos_storage_changed", "uint8_t"),
    ("tape.news", "mos_tape_next", "mos_tape_news"),
    ("tape.place", "mos_tape_place", "double"),
    ("vault.get", "mos_secrets_get", "mos_secret_told"),
    ("vault.remove", "mos_secrets_remove", "mos_secret_told"),
    ("vault.set", "mos_secrets_set", "mos_secret_told"),
    ("window.closing", "mos_window_closing", "uint8_t"),
    ("window.keep_awake", "mos_window_keep_awake", "uint8_t"),
    ("window.menu_choice", "mos_window_menu_choice", "mos_str"),
    (
        "window.set_full_screen",
        "mos_window_set_full_screen",
        "bool",
    ),
    ("wire.online", "mos_socket_online", "uint8_t"),
    ("wire.open", "mos_socket_open", "mos_socket_news"),
    ("wire.receive", "mos_socket_receive", "mos_socket_news"),
    ("wire.send", "mos_socket_send", "uint8_t"),
    ("wire.send_bytes", "mos_socket_send_bytes", "uint8_t"),
];

/// Messages that lead to a place have functions of their own, so that the others need nothing for it.
fn with_place<'n, 'p>(name: &'n str, args: &'p [Expr]) -> (&'n str, &'p [Expr]) {
    let other = match name {
        "notifications.show" => "notifications.show_place",
        "notifications.schedule" => "notifications.schedule_place",
        _ => return (name, args),
    };
    match args.split_last() {
        Some((to, args)) if matches!(&to.kind, ExprKind::Const(Const::Str(to)) if to.as_str().is_empty()) => {
            (name, args)
        }
        _ => (other, args),
    }
}

/// The C function of a function of the platform.
pub(crate) fn function_of(name: &str) -> Option<&'static str> {
    let now = NOW
        .iter()
        .find(|entry| entry.0 == name)
        .map(|entry| entry.1);
    now.or_else(|| Some(LATER.iter().find(|entry| entry.0 == name)?.1))
}

impl Cx<'_> {
    /// `T_op_kind`
    pub(crate) fn define_operation(&self, out: &mut Pieces, ty: TyId) {
        let kind = self.operation_kind(ty);
        if self.is_unit(ty) || self.is_never(ty) {
            return out.push(&format!(
                "static const mos_task_kind {kind} = MOS_OP_KIND_VOID;\n"
            ));
        }
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, ty).to_owned();
        let drop = if self.layouts.get(ty).counted {
            needs.add(Item::ResultDrop(ty));
            self.result_drop_name(ty)
        } else {
            "NULL".into()
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "static const mos_task_kind {kind} = MOS_OP_KIND({name}, {drop});\n"
        ));
    }

    /// `int_op_kind`: the kind of the operations that give this type.
    pub(crate) fn operation_kind(&self, ty: TyId) -> String {
        format!(
            "{}_op_kind",
            self.op_name(ty, Op::Read).trim_end_matches("_read")
        )
    }

    /// The function that ends a result which nobody takes.
    pub(crate) fn result_drop_name(&self, ty: TyId) -> String {
        format!("{}_result", self.op_name(self.layouts.base(ty), Op::Drop))
    }

    pub(crate) fn define_result_drop(&self, out: &mut Pieces, ty: TyId) {
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, ty).to_owned();
        let drop = self.drop(&mut needs, ty, "*x").unwrap_or_default();
        out.need_all(self, &needs);
        out.push(&format!(
            "static void {}(void *result) {{\n  {name} *x = ({name} *)result;\n  {drop};\n}}\n",
            self.result_drop_name(ty)
        ));
    }

    /// `T_work_kind`: how works in the background with a function of this type run.
    pub(crate) fn define_work(&self, out: &mut Pieces, function: TyId) {
        let Repr::Fn { ret, .. } = &self.layouts.get(function).repr else {
            return;
        };
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, function).to_owned();
        let call = format!("(({name})work)->call(({name})work)");
        let (body, kind) = if self.is_unit(*ret) || self.is_never(*ret) {
            let body = format!("  MOS_UNUSED(result);\n  {call};\n");
            (body, format!("MOS_WORK_KIND_VOID({name}_work)"))
        } else {
            let result = self.ty(&mut needs, *ret).to_owned();
            let drop = if self.layouts.get(*ret).counted {
                needs.add(Item::ResultDrop(self.layouts.base(*ret)));
                self.result_drop_name(*ret)
            } else {
                "NULL".into()
            };
            let body = format!("  *({result} *)result = {call};\n");
            let kind = format!("MOS_WORK_KIND({result}, {drop}, {name}_work)");
            (body, kind)
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "static void {name}_work(mos_fn *work, void *result) {{\n{body}}}\n\
             static const mos_work_kind {name}_work_kind = {kind};\n"
        ));
    }

    /// Whether threads can sort such a list together: comparing only gives the order, and the items are data. A stop is taken care of.
    fn sorts_apart(&self, list: TyId, fx: Fx) -> bool {
        !self.apart.is_empty()
            && (self.apart.values()).all(|work| work.apart == Apart::Computes)
            && self.is_data(list)
            && !(fx.acts || fx.sees || fx.changes)
    }

    /// What comparing two items does.
    pub(crate) fn order_fx(&self, order: TyId, func: Option<FuncId>) -> Fx {
        func.map_or_else(
            || self.value_fx(order),
            |func| super::closure::fx_of(self, func),
        )
    }

    /// `List_T_by_F`, or `List_T_by_f` for one function.
    pub(crate) fn sort_name(&self, list: TyId, order: TyId, func: Option<FuncId>) -> String {
        let by = func.map_or_else(|| self.layouts.name(order), |func| &self.funcs[func]);
        format!("{}_by_{by}", self.layouts.name(list))
    }

    /// Sorts with a function value. If its function is known, the C compiler can put that into the loop.
    pub(crate) fn define_sort(
        &self,
        out: &mut Pieces,
        list: TyId,
        order: TyId,
        func: Option<FuncId>,
    ) {
        let Repr::List(item) = self.layouts.get(list).repr else {
            unreachable!("only lists are sorted");
        };
        let Repr::Fn { ret, .. } = &self.layouts.get(order).repr else {
            unreachable!("a function says the order");
        };
        let mosaic_ir::Ty::Enum(of, _) = *self.program.types.get(*ret) else {
            unreachable!("it gives an `Order`");
        };
        let cases = &self.program.enums[of].cases;
        let greater = (cases.iter()).position(|case| case.name.as_str() == "greater");
        let greater = self
            .layouts
            .case_name(of, greater.expect("a case of `Order`") as u32);
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, list).to_owned();
        let fn_name = self.ty(&mut needs, order).to_owned();
        let item_name = self.ty(&mut needs, item).to_owned();
        self.ty(&mut needs, *ret);
        needs.add(Item::Cases(of));
        let sort_name = self.sort_name(list, order, func);
        let call = match func {
            Some(func) => {
                needs.add(Item::Func(func));
                self.funcs[func].clone()
            }
            None => "order->call".to_owned(),
        };
        let given = if self.layouts.get(item).by_pointer() {
            ""
        } else {
            "*"
        };
        let kind = self.kind(&mut needs, item);
        let sort = if self.sorts_apart(list, self.order_fx(order, func)) {
            let mark = if self.layouts.get(item).counted {
                needs.add(Item::Op(list, Op::Mark));
                self.op_name(list, Op::Mark)
            } else {
                "NULL".to_owned()
            };
            format!(
                "MOS_SORT_LEVEL({sort_name}_level, {item_name}, {fn_name}, {sort_name}_after)\n\
                 MOS_INLINE {name} {sort_name}({name} given, {fn_name} order) {{\n  \
                 return ({name})mos_sort_apart((mos_list *)given, &{kind}, {sort_name}_level, &order, (mos_fn *)order, {mark});\n}}\n"
            )
        } else {
            let by = &sort_name[name.len() + 1..];
            format!(
                "MOS_LIST_SORT({name}, {item_name}, {kind}, {by}, {fn_name}, {sort_name}_after)\n"
            )
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "MOS_INLINE bool {sort_name}_after({fn_name} order, const {item_name} *a, const {item_name} *b) {{\n  \
             return {call}(order, {given}a, {given}b) == {greater};\n}}\n\
             {sort}"
        ));
    }

    /// `f_pieces`: how several threads do a loop.
    pub(crate) fn define_pieces(&self, out: &mut Pieces, func: FuncId) {
        let f = &self.program.funcs[func];
        let mut needs = Needs::default();
        let (name, list) = (&self.funcs[func], self.layouts.base(f.ret));
        let function = self.analysis.values[&func];
        let fn_name = self.ty(&mut needs, function).to_owned();
        self.ty(&mut needs, list);
        let Repr::List(item) = self.layouts.get(list).repr else {
            unreachable!("a piece gives a list");
        };
        let kind = self.kind(&mut needs, item);
        let mark = if f.captures > 0 {
            needs.add(Item::WorkMark(func));
            format!("{name}_mark")
        } else {
            "NULL".to_owned()
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "static mos_list *{name}_part(mos_fn *fn, int32_t from, int32_t to) {{\n  \
             return (mos_list *)(({fn_name})fn)->call(({fn_name})fn, from, to);\n}}\n\
             static mos_pieces {name}_pieces = {{.call = {name}_part, .mark = {mark}, .type = &{kind}}};\n"
        ));
    }

    /// `T_each_kind`: how `map_async` calls a function of this type.
    pub(crate) fn define_map_async(&self, out: &mut Pieces, function: TyId) {
        let Repr::Fn { params, ret, .. } = &self.layouts.get(function).repr else {
            return;
        };
        let Some(item) = params.first() else { return };
        let mut needs = Needs::default();
        let fn_name = self.ty(&mut needs, function).to_owned();
        let (item_name, ret_name) = (
            self.ty(&mut needs, *item).to_owned(),
            self.ty(&mut needs, *ret).to_owned(),
        );
        let (item_kind, ret_kind) = (self.kind(&mut needs, *item), self.kind(&mut needs, *ret));
        let arg = if self.layouts.get(*item).by_pointer() {
            format!("(const {item_name} *)item")
        } else {
            format!("*(const {item_name} *)item")
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "static mos_task *{fn_name}_each(mos_fn *change, const void *item, void *result) {{\n  \
             {fn_name} fn = ({fn_name})change;\n  return fn->call(fn, {arg}, ({ret_name} *)result);\n}}\n\
             static const mos_map_kind {fn_name}_each_kind = {{&{item_kind}, &{ret_kind}, {fn_name}_each}};\n"
        ));
    }

    /// `T_first_kind`: how `first` calls a function of this type.
    pub(crate) fn define_first(&self, out: &mut Pieces, function: TyId) {
        let Repr::Fn { ret, .. } = &self.layouts.get(function).repr else {
            return;
        };
        let mut needs = Needs::default();
        let fn_name = self.ty(&mut needs, function).to_owned();
        let fn_kind = self.kind(&mut needs, function);
        let ret_name = self.ty(&mut needs, *ret).to_owned();
        let ret_kind = if self.is_unit(*ret) || self.is_never(*ret) {
            "NULL".to_owned()
        } else {
            format!("&{}", self.kind(&mut needs, *ret))
        };
        out.need_all(self, &needs);
        out.push(&format!(
            "static mos_task *{fn_name}_first(mos_fn *work, void *result) {{\n  \
             {fn_name} fn = ({fn_name})work;\n  return fn->call(fn, ({ret_name} *)result);\n}}\n\
             static const mos_first_kind {fn_name}_first_kind = {{&{fn_kind}, {ret_kind}, {fn_name}_first}};\n"
        ));
    }
}

impl<'p> Fun<'_, 'p> {
    /// `storage.get(key)`
    pub(crate) fn call_service(
        &mut self,
        service: ServiceId,
        method: u32,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Val {
        match self.cx.services.function(self.cx.program, service, method) {
            Some(func) => self.call(func, args, e),
            None => self.host_expr(e),
        }
    }

    /// A function of the platform that gives its result at once.
    pub(crate) fn platform(&mut self, name: &str, args: &'p [Expr], e: &'p Expr) -> Val {
        // Without a component around it, these are about the first window.
        if name == "focus.to" {
            let id = self.wanted(&args[0], Want::Lent);
            let call = format!("mos_focus_to(0, 0, {})", id.text);
            return self.called(call, e.ty, id.fx.and(ACTS));
        }
        if name == "focus.back" {
            return self.called("mos_focus_back(0)".to_owned(), e.ty, ACTS);
        }
        if name == "window.announce" {
            let vals = self.operands(&[(&args[0], Want::Lent), (&args[1], Want::Lent)]);
            let fx = vals.iter().fold(ACTS, |fx, v| v.fx.and(fx));
            let call = format!("mos_window_announce(0, {}, {})", vals[0].text, vals[1].text);
            return self.called(call, e.ty, fx);
        }
        if name == "window.close" {
            return self.called("mos_window_close(0)".into(), e.ty, ACTS);
        }
        let Ok(at) = NOW.binary_search_by_key(&name, |entry| entry.0) else {
            self.problem(e.span, format!("`{name}` needs a component"));
            return Val::constant("0", Own::Plain);
        };
        let (_, function, fx) = NOW[at];
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        let vals = self.operands(&wants);
        let fx = vals.iter().fold(fx, |fx, v| v.fx.and(fx));
        if let ("zone_now" | "zone_offset", Some(changes)) = (name, args.last())
            && let (ExprKind::Local(_), Some(val)) = (&changes.kind, vals.last())
        {
            // It only says when to ask again, and may be there for nothing else.
            self.line(&format!("MOS_UNUSED({});", val.text));
        }
        match name {
            "clock.now" | "zone_now" => {
                let ty = self.cx.ty(&mut self.needs, e.ty).to_owned();
                Val {
                    is_place: true,
                    ..Val::one(format!("({ty}){{mos_clock_now()}}"), fx)
                }
            }
            "pad_port.axes" => {
                let pad = vals[0].text.clone();
                self.written(e, "mos_pad_state", fx, |to| {
                    format!("{function}({pad}, {to})")
                })
            }
            // The number of the time zone only says when to ask again.
            "zone_offset" => {
                let ms = self.ms_of(&vals[0]);
                Val::one(format!("{function}({ms})"), fx)
            }
            _ => {
                let texts: Vec<&str> = vals.iter().map(|v| v.text.as_str()).collect();
                self.called(format!("{function}({})", texts.join(", ")), e.ty, fx)
            }
        }
    }

    /// The number in an `Instant`.
    fn ms_of(&self, at: &Val) -> String {
        if at.is_place {
            at.member("ms")
        } else {
            format!("({}).ms", at.text)
        }
    }

    /// `Font.measure`, which the scene answers. The last argument only says that the answer depends on the fonts.
    pub(crate) fn text_size(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let wants: Vec<_> = args[..4].iter().map(|a| (a, Want::Pass)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let fx = vals.iter().fold(Fx::NONE, |fx, v| v.fx.and(fx));
        let mut texts: Vec<String> = (vals.iter().zip(args))
            .map(|(val, arg)| self.passed(val, arg.ty))
            .collect();
        texts[1] = format!("(const mos_font *){}", texts[1]);
        self.written(e, "mos_text_size", fx, |to| {
            format!("mos_text_measure({}, {to})", texts.join(", "))
        })
    }

    /// The struct that a function of the library writes to a pointer. `library` is its name there.
    fn written(
        &mut self,
        e: &Expr,
        library: &str,
        fx: Fx,
        call: impl FnOnce(&str) -> String,
    ) -> Val {
        let c_type = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let (name, key) = self.temp();
        let (place, head) = self.declare(&name, key, &c_type);
        // Both are written by hand after the same declaration in std/core.
        self.line(&format!("MOS_SAME_LAYOUT({c_type}, {library});"));
        if !head.is_empty() {
            self.line(&format!("{head}{place};"));
        }
        self.stmt(&call(&format!("({library} *)&{place}")), fx);
        Val::place(place, Own::Plain, Fx::NONE)
    }

    /// Starts a function of a service that gives its result later.
    pub(crate) fn start_service(
        &mut self,
        service: ServiceId,
        method: u32,
        args: &'p [Expr],
        out: Option<&str>,
        e: &'p Expr,
    ) -> Option<(String, Fx)> {
        match self.cx.services.function(self.cx.program, service, method) {
            Some(func) => self.start_function(func, args, out, e),
            None => {
                let host = self.host;
                let call = host.start_service(self, service, method, args, out);
                if call.is_none() && !self.is_dead {
                    self.problem(e.span, "this needs a component");
                }
                call
            }
        }
    }

    /// `in_background(work)`. In a test, the clock around the code says how long it takes.
    fn start_work(&mut self, work: &'p Expr, e: &'p Expr) -> Option<(String, Fx)> {
        let val = self.wanted(work, Want::Own);
        if self.is_dead {
            return None;
        }
        let function = self.cx.layouts.base(work.ty);
        self.need(Item::Work(function));
        let kind = format!("{}_work_kind", self.cx.layouts.name(function));
        let host = self.host;
        let mut mark = None;
        if let ExprKind::Closure(func, _) = &work.kind
            && let Some(work) = self.cx.apart.get(func)
        {
            mark = Some(
                if self.cx.program.funcs[*func].captures == 0
                    && work.apart == Apart::Computes
                    && work.constants.is_empty()
                {
                    "NULL".to_owned()
                } else {
                    self.need(Item::WorkMark(*func));
                    format!("{}_mark", self.cx.funcs[*func])
                },
            );
        }
        let start = if !self.cx.options.tests {
            match &mark {
                Some(_) => "mos_background_apart(".to_owned(),
                None => "mos_background(".to_owned(),
            }
        } else if let Some(owner) = host.task_owner(self, e) {
            format!("mos_test_work({owner}, ")
        } else {
            self.problem(e.span, "this needs a component");
            return None;
        };
        let fx = (val.fx.and(self.cx.value_fx(function)))
            .and(STOPS)
            .and(ACTS);
        let mark = mark.map_or_else(String::new, |mark| format!(", {mark}"));
        Some((
            format!("{start}&{kind}, (mos_fn *){}{mark})", val.at(14)),
            fx,
        ))
    }

    /// Starts an async function of the library.
    pub(crate) fn start_intrinsic(
        &mut self,
        name: &str,
        args: &'p [Expr],
        out: Option<&str>,
        e: &'p Expr,
    ) -> Option<(String, Fx)> {
        let name = &*intrinsics::normalized(name);
        if name == "list.map_async" {
            let vals = self.operands(&[
                (&args[0], Want::Own),
                (&args[1], Want::Own),
                (&args[2], Want::Lent),
            ]);
            if self.is_dead {
                return None;
            }
            let function = self.cx.layouts.base(args[1].ty);
            self.need(Item::MapAsync(function));
            let fx = vals
                .iter()
                .fold(Fx::NONE, |fx, v| fx.and(v.fx))
                .and(self.cx.value_fx(function))
                .and(STOPS)
                .and(ACTS);
            let kind = format!("{}_each_kind", self.cx.layouts.name(function));
            let text = format!(
                "mos_map_async(&{kind}, (mos_list *){}, (mos_fn *){}, {}, {})",
                vals[0].at(14),
                vals[1].at(14),
                vals[2].text,
                out.unwrap_or("NULL")
            );
            return Some((text, fx));
        }
        if name == "first_of" {
            let works = self.wanted(&args[0], Want::Own);
            if self.is_dead {
                return None;
            }
            let Ty::List(function) = self.cx.program.types.get(self.cx.layouts.base(args[0].ty))
            else {
                self.problem(e.span, "`first` needs a list of functions");
                return None;
            };
            let function = self.cx.layouts.base(*function);
            self.need(Item::First(function));
            let fx = (works.fx.and(self.cx.value_fx(function)))
                .and(STOPS)
                .and(ACTS);
            let kind = format!("{}_first_kind", self.cx.layouts.name(function));
            let out = out.unwrap_or("NULL");
            let text = format!("mos_first(&{kind}, (mos_list *){}, {out})", works.at(14));
            return Some((text, fx));
        }
        if name == "until_holds" {
            let holds = self.wanted(&args[0], Want::Own);
            if self.is_dead {
                return None;
            }
            let function = self.cx.layouts.base(args[0].ty);
            self.need(Item::Work(function));
            let kind = format!("{}_work_kind", self.cx.layouts.name(function));
            let fx = (holds.fx.and(self.cx.value_fx(function)))
                .and(STOPS)
                .and(ACTS);
            return Some((
                format!("mos_until(&{kind}, (mos_fn *){})", holds.at(14)),
                fx,
            ));
        }
        if name == crate::background::WORK {
            return self.start_work(&args[0], e);
        }
        if name == "clock.sleep" {
            let time = self.wanted(&args[0], Want::Lent);
            return Some((format!("mos_sleep({})", time.text), time.fx.and(ACTS)));
        }
        let (name, args) = with_place(name, args);
        let Ok(at) = LATER.binary_search_by_key(&name, |entry| entry.0) else {
            self.problem(e.span, format!("`{name}` can't be waited for"));
            return None;
        };
        let (_, function, library) = LATER[at];
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Pass)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let mut fx = ACTS;
        let mut texts = Vec::new();
        for (val, arg) in vals.iter().zip(args) {
            fx = val.fx.and(fx);
            let text = self.passed(val, arg.ty);
            texts.push(match self.cx.layouts.get(arg.ty).repr {
                // A moment.
                Repr::Struct(_) if name.starts_with("notifications.schedule") => self.ms_of(val),
                Repr::Struct(_) => format!("(const mos_request *){text}"),
                _ => text,
            });
        }
        if matches!(
            name,
            "window.closing"
                | "window.keep_awake"
                | "window.menu_choice"
                | "window.set_full_screen"
        ) {
            // Without a component around it, this is about the first window, as `window.close`.
            let host = self.host;
            let of = host.task_owner(self, e);
            texts.push(of.map_or("0".into(), |of| format!("mos_window_asked({of})")));
        }
        let ty = match self.cx.program.types.get(self.cx.layouts.base(e.ty)) {
            mosaic_ir::Ty::Task(of) => *of,
            _ => e.ty,
        };
        let base = self.cx.layouts.base(ty);
        self.need(Item::Operation(base));
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        let kind = self.cx.operation_kind(base);
        let (op, _) = self.temp();
        self.declared += 1;
        if c_type != library {
            // Both are written by hand after the same declaration in std/core.
            self.line(&format!("MOS_SAME_LAYOUT({c_type}, {library});"));
        }
        self.stmt(&format!("mos_task *{op} = mos_op_new(&{kind})"), Fx::NONE);
        texts.insert(0, op.clone());
        self.stmt(&format!("{function}({})", texts.join(", ")), fx);
        Some((
            op,
            Fx {
                acts: true,
                ..Fx::NONE
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted() {
        assert!(NOW.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(LATER.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
