//! What the names in the code of a component mean, for the frame that the code runs in.

use std::fmt::Write;
use std::sync::Mutex;

use mosaic_ir::{CellId, CellKind, CompId, CompKind, Expr, ExprKind, FuncId, ServiceId, TyId};

use super::Views;
use super::plan::{FrameKind, How, LinkTo, Plan, Source};
use crate::code::Fun;
use crate::code::value::{Fx, Own, Stops, Val};
use crate::file::Pieces;
use crate::host::{Host, Instance, Stored};
use crate::items::{Item, Needs};

/// Code of a component, in one of its frames.
pub(crate) struct Site<'v, 'c, 'p> {
    pub views: &'v Views<'c, 'p>,
    pub plan: &'v Plan<'p>,
    /// The frame.
    pub frame: usize,
    /// The view with a theme that the code is in.
    pub spot: Option<usize>,
    /// It is the function that brings the views up to date, in which the fields of `let` have their values.
    pub is_show: bool,
    /// Cells that are somewhere else for this code.
    pub over: Vec<(CellId, String)>,
    /// Values that patterns gave to cells.
    pub bound: Mutex<Vec<(CellId, Val, TyId)>>,
}

impl<'v, 'c, 'p> Site<'v, 'c, 'p> {
    pub fn new(views: &'v Views<'c, 'p>, plan: &'v Plan<'p>, frame: usize) -> Self {
        Self {
            views,
            plan,
            frame,
            spot: plan.frames[frame]
                .block
                .and_then(|block| plan.spot_of[block]),
            is_show: false,
            over: Vec::new(),
            bound: Mutex::default(),
        }
    }

    /// The same in the function that brings the views up to date.
    pub fn show(views: &'v Views<'c, 'p>, plan: &'v Plan<'p>, frame: usize) -> Self {
        Self {
            is_show: true,
            ..Self::new(views, plan, frame)
        }
    }

    /// Takes the values that patterns gave to cells since this was last called.
    pub fn take_bound(&self) -> Vec<(CellId, Val, TyId)> {
        std::mem::take(&mut *self.bound.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// What a pattern gave to a cell earlier in the same condition. The cell itself has it only once all of the condition is true.
    fn given(&self, cell: CellId) -> Option<Val> {
        let bound = self.bound.lock().unwrap_or_else(|e| e.into_inner());
        let (_, val, _) = bound.iter().find(|(c, ..)| *c == cell)?;
        let own = match val.own {
            Own::Given | Own::Slot(_) => Own::Lent,
            own => own,
        };
        Some(val.clone().owned_by(own))
    }

    /// `self->rows`
    pub fn place(&self, cell: CellId) -> String {
        let of = &self.plan.cells[cell];
        format!("{}->{}", self.plan.frames[of.frame].var(), of.field)
    }

    /// `self->has_rows`: whether there is something in it yet.
    pub fn flag(&self, cell: CellId) -> String {
        let of = &self.plan.cells[cell];
        format!(
            "{}->{}",
            self.plan.frames[of.frame].var(),
            super::flag_of(self.plan, cell)
        )
    }

    /// The value in a place, or that a function gives which keeps it.
    fn lent(&self, needs: &mut Needs, text: String, ty: TyId, fx: Fx) -> Val {
        let cx = self.views.cx;
        _ = needs;
        let own = if cx.layouts.get(ty).counted {
            Own::Lent
        } else {
            Own::Plain
        };
        Val::place(text, own, fx)
    }

    /// What `X_name(self)` gives: a pointer for larger values.
    fn got(&self, call: String, ty: TyId) -> Val {
        let layout = self.views.cx.layouts.get(ty);
        let fx = Fx {
            sees: true,
            stops: Stops::Any,
            ..Fx::NONE
        };
        let own = if layout.counted {
            Own::Lent
        } else {
            Own::Plain
        };
        if layout.by_pointer() {
            Val::place(format!("*{call}"), own, fx)
        } else {
            Val::one(call, fx).owned_by(own)
        }
    }

    /// Reads a cell.
    pub(super) fn read(&self, needs: &mut Needs, cell: CellId) -> Val {
        const SEES: Fx = Fx {
            sees: true,
            ..Fx::NONE
        };
        let of = &self.plan.cells[cell];
        let ty = self.plan.comp.cells[cell].ty;
        if let Some((_, place)) = self.over.iter().find(|(c, _)| *c == cell) {
            return self.lent(needs, place.clone(), ty, SEES);
        }
        let id = self.plan.id;
        match &of.how {
            How::Stored | How::Kept => self.lent(needs, self.place(cell), ty, SEES),
            How::Let if self.is_show => self.lent(needs, self.place(cell), ty, SEES),
            How::Computed | How::Given(_) => {
                needs.add(Item::Computed(id, cell));
                self.got(format!("{}(self)", of.get), ty)
            }
            How::Let | How::Fresh => {
                needs.add(Item::Computed(id, cell));
                let own = if self.views.cx.layouts.get(ty).counted {
                    Own::Given
                } else {
                    Own::Plain
                };
                let var = self.plan.frames[of.frame].var();
                Val::one(
                    format!("{}({var})", of.get),
                    Fx {
                        stops: Stops::Any,
                        ..SEES
                    },
                )
                .owned_by(own)
            }
            How::Around(field, _) => {
                let around = self.plan.around(self.spot);
                Val::place(format!("{around}->now.{field}"), Own::Plain, SEES)
            }
            How::Locale => {
                needs.add(Item::LocaleHere(ty));
                self.lent(needs, "(*mos_here())".into(), ty, SEES)
            }
            How::Context(context) => {
                needs.add(Item::Context(*context));
                let link = self.plan.link(LinkTo::Context(*context)).unwrap_or("");
                let name = &self.views.context_names[*context];
                self.got(format!("{name}_get(self->{link})"), ty)
            }
            How::Service(service, n) => self.service_cell(needs, *service, *n, ty),
        }
    }

    /// The text of a cell, for statements that no code of the program is in. It has an address, also if a function computes it.
    pub fn read_text(&self, t: &mut super::text::Text<'v, 'c, 'p>, cell: CellId) -> String {
        let val = self.read(&mut t.needs, cell);
        let ty = self.plan.comp.cells[cell].ty;
        if val.is_place || !self.views.cx.layouts.get(ty).is_aggregate() {
            return val.text;
        }
        let c_type = t.ty(ty);
        format!("(({c_type}[1]){{{}}})[0]", val.text)
    }

    /// The pointer to an instance of a service, for code that runs in this component.
    fn service(&self, service: ServiceId) -> String {
        match self.plan.link(LinkTo::Service(service)) {
            Some(link) => format!("self->{link}"),
            None => "0".into(),
        }
    }

    fn service_cell(&self, needs: &mut Needs, service: ServiceId, n: u32, ty: TyId) -> Val {
        let pointer = self.service(service);
        self.views.service_cell(needs, service, n, ty, &pointer)
    }
}

impl<'c, 'p> Views<'c, 'p> {
    /// A cell of a service, given the pointer to its instance.
    pub(crate) fn service_cell(
        &self,
        needs: &mut Needs,
        service: ServiceId,
        n: u32,
        ty: TyId,
        pointer: &str,
    ) -> Val {
        let sees = Fx {
            sees: true,
            ..Fx::NONE
        };
        let own = if self.cx.layouts.get(ty).counted {
            Own::Lent
        } else {
            Own::Plain
        };
        let Some(plan) = self.only(service) else {
            needs.add(Item::Calls(service));
            let name = self.service_member(service, n, true);
            let call = format!("{pointer}->calls->{name}(&{pointer}->inst)");
            let site = Fx {
                stops: Stops::Any,
                ..sees
            };
            return if self.cx.layouts.get(ty).by_pointer() {
                Val::place(format!("*{call}"), own, site)
            } else {
                Val::one(call, site).owned_by(own)
            };
        };
        needs.add(Item::Inst(plan.id));
        let cell = plan.comp.implements.as_ref().map(|i| i.cells[n as usize]);
        let Some(cell) = cell else {
            return Val::constant("0", Own::Plain);
        };
        let of = &plan.cells[cell];
        if of.how == How::Stored {
            return Val::place(format!("{pointer}->{}", of.field), own, sees);
        }
        needs.add(Item::Computed(plan.id, cell));
        let call = format!("{}({pointer})", of.get);
        let fx = Fx {
            stops: Stops::Any,
            ..sees
        };
        if of.how == How::Fresh && own == Own::Lent {
            return Val::given(call, fx);
        }
        if self.cx.layouts.get(ty).by_pointer() && of.how != How::Fresh {
            Val::place(format!("*{call}"), own, fx)
        } else {
            Val::one(call, fx).owned_by(own)
        }
    }

    /// Calls a function of a service, or starts it when it is async: the text, what it does and the type of its result. `user` is the instance that
    /// calls it, if there is one.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn service_call<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        service: ServiceId,
        method: u32,
        args: &'q [Expr],
        out: Option<&str>,
        pointer: &str,
        user: Option<&str>,
    ) -> Option<(String, Fx)> {
        let services = &self.cx.services;
        let asks = services.asks_window(self.cx.program, service, method);
        let of = |instance: String| {
            if asks {
                format!("(mos_called_by({}), {instance})", user.unwrap_or("NULL"))
            } else {
                instance
            }
        };
        let implements = |comp: CompId| self.cx.program.comps[comp].implements.as_ref();
        if let Some(plan) = self.only(service) {
            fun.need(Item::Inst(plan.id));
            let func = implements(plan.id)?.methods[method as usize];
            let instance = self.cx.has_instance(func).then(|| of(pointer.to_owned()));
            return fun.call_on(func, instance, args, out);
        }
        fun.need(Item::Calls(service));
        let name = self.service_member(service, method, false);
        // What it does isn't known: it is a function that the program wrote for somebody else.
        let fx = Fx {
            stops: Stops::Any,
            acts: true,
            sees: true,
            changes: true,
            ..Fx::NONE
        };
        fun.call_text(
            &format!("{pointer}->calls->{name}"),
            Some(of(format!("&{pointer}->inst"))),
            args,
            out,
            fx,
        )
    }
}

impl Host for Site<'_, '_, '_> {
    fn expr<'q>(&self, fun: &mut Fun<'_, 'q>, e: &'q Expr) -> Option<Val> {
        let plan = self.plan;
        Some(match &e.kind {
            ExprKind::Cell(cell) => match self.given(*cell) {
                Some(val) => val,
                None => self.read(&mut fun.needs, *cell),
            },
            ExprKind::Token(token) => (self.views).token(fun, *token, &plan.around(self.spot)),
            ExprKind::ServiceCell(service, n) => {
                self.service_cell(&mut fun.needs, *service, *n, e.ty)
            }
            ExprKind::CallService(service, method, args) => {
                let pointer = self.service(*service);
                let user = Some(self.user());
                let (text, fx) = (self.views)
                    .service_call(fun, *service, *method, args, None, &pointer, user)?;
                fun.called(text, e.ty, fx)
            }
            ExprKind::Emit(event, args) => self.emit(fun, *event, args),
            ExprKind::Reload(cell) => {
                let field = &plan.cells[*cell].field;
                fun.stmt(
                    &format!("self->reload_{field} = true"),
                    Fx {
                        changes: true,
                        ..Fx::NONE
                    },
                );
                fun.stmt(
                    "mos_changed(&self->inst, 0, 0)",
                    Fx {
                        changes: true,
                        ..Fx::NONE
                    },
                );
                Val::constant("0", Own::Plain)
            }
            ExprKind::ViewBlock(block) => return self.views.view_block(self, fun, *block, e.ty),
            ExprKind::CallValue(callee, args) => {
                let ExprKind::ViewBlock(block) = callee.kind else {
                    return None;
                };
                return self.views.view_with(self, fun, block, args);
            }
            ExprKind::MakeView(usage) => return self.views.make_view(fun, usage),
            ExprKind::MakeService(comp, props) => {
                return self.views.make_service(Some(self), fun, *comp, props);
            }
            ExprKind::Field(of, field) => return self.views.service_field(fun, of, *field, e),
            _ => return None,
        })
    }

    fn cell(&self, fun: &mut Fun<'_, '_>, cell: CellId) -> Option<(String, TyId)> {
        fun.need(Item::Inst(self.plan.id));
        Some((self.place(cell), self.plan.comp.cells[cell].ty))
    }

    fn stored(&self, cell: CellId) -> Option<Stored> {
        let is_there = matches!(self.plan.cells[cell].how, How::Stored)
            && self.given(cell).is_none()
            && !self.over.iter().any(|(c, _)| *c == cell);
        let of = &self.plan.comp.cells[cell];
        is_there.then(|| Stored {
            place: self.place(cell),
            ty: of.ty,
            is_state: matches!(of.kind, CellKind::State(_)),
            is_told: self.plan.changed(cell).is_some(),
        })
    }

    fn changed(&self, fun: &mut Fun<'_, '_>, cell: CellId, _: Option<u32>) {
        if let Some(text) = self.plan.changed(cell) {
            fun.stmt(
                &text,
                Fx {
                    changes: true,
                    ..Fx::NONE
                },
            );
        }
    }

    fn bind(&self, _: &mut Fun<'_, '_>, cell: CellId, val: Val, ty: TyId) {
        let mut bound = self.bound.lock().unwrap_or_else(|e| e.into_inner());
        bound.retain(|(c, ..)| *c != cell);
        bound.push((cell, val, ty));
    }

    fn for_function(&self, func: FuncId) -> Option<Box<dyn Host + '_>> {
        self.views.for_function(func)
    }

    fn instance_of(&self, needs: &mut Needs, func: FuncId) -> Option<Instance> {
        self.views.instance_of(needs, func)
    }

    fn instance(&self, _: &mut Fun<'_, '_>, func: FuncId) -> Option<String> {
        if self.views.cx.services.is_themed(func) {
            return Some(self.plan.around(self.spot));
        }
        if self.views.cx.services.is_placed(func) {
            return Some("&self->inst".into());
        }
        let (comp, block) = self.views.cx.program.funcs[func].owner?;
        (comp == self.plan.id).then(|| {
            let frame = self.plan.frame_with(block);
            self.plan.frames[frame].var().to_owned()
        })
    }

    fn prologue(&self, needs: &mut Needs, body: &str) -> String {
        self.plan.frames_around(needs, self.frame, body)
    }

    fn task_owner(&self, _: &mut Fun<'_, '_>, call: &Expr) -> Option<String> {
        // The task of a function of a service belongs to that service.
        if let ExprKind::CallService(service, method, _) = &call.kind
            && (self.views.cx.services)
                .function(self.views.cx.program, *service, *method)
                .is_none()
        {
            return Some(format!("&{}->inst", self.service(*service)));
        }
        Some("&self->inst".into())
    }

    fn start_service<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        service: ServiceId,
        method: u32,
        args: &'q [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let pointer = self.service(service);
        (self.views).service_call(
            fun,
            service,
            method,
            args,
            Some(out.unwrap_or("")),
            &pointer,
            Some(self.user()),
        )
    }

    fn intrinsic<'q>(
        &self,
        fun: &mut Fun<'_, 'q>,
        name: &str,
        args: &'q [Expr],
        e: &'q Expr,
    ) -> Option<Val> {
        self.views.intrinsic(Some(self), fun, name, args, e)
    }

    fn define(&self, out: &mut Pieces, item: Item) {
        self.views.define(out, item);
    }

    fn declare(&self, out: &mut Pieces, item: Item) {
        self.views.declare(out, item);
    }
}

impl Site<'_, '_, '_> {
    /// The instance whose views and window are meant by the code. A gesture has none itself.
    pub(super) fn user(&self) -> &'static str {
        match self.plan.comp.kind {
            CompKind::Gesture { .. } => "mos_user(&self->inst)",
            _ => "&self->inst",
        }
    }

    /// Sends an event of the component.
    fn emit<'q>(&self, fun: &mut Fun<'_, 'q>, event: u32, args: &'q [Expr]) -> Val {
        use crate::code::args::Want;
        let name = &self.plan.events[event as usize];
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Pass)).collect();
        let vals = fun.operands(&wants);
        let mut all = vec!["self->cx".to_owned()];
        let mut fx = Fx {
            stops: Stops::Any,
            acts: true,
            sees: true,
            changes: true,
            ..Fx::NONE
        };
        for (val, arg) in vals.iter().zip(args) {
            // The handler can change what is lent.
            let val = if val.own == Own::Lent && val.fx.sees {
                let held = fun.hold(val.clone(), arg.ty, false);
                let held = fun.lent(held, arg.ty);
                all.push(fun.passed(&held, arg.ty));
                continue;
            } else if val.fx.acts || val.fx.changes || val.fx.stops != Stops::No {
                // It is evaluated also if nobody listens.
                &fun.settled(val.clone(), arg.ty)
            } else {
                val
            };
            fx = fx.and(val.fx);
            all.push(fun.passed(val, arg.ty));
        }
        fun.stmt(
            &format!(
                "if (self->on && self->on->{name}) self->on->{name}({})",
                all.join(", ")
            ),
            fx,
        );
        Val::constant("0", Own::Plain)
    }
}

impl Plan<'_> {
    /// What has to be written after a cell was changed, if anybody wants to know.
    pub fn changed(&self, cell: CellId) -> Option<String> {
        self.changed_all(&[cell])
    }

    /// The same for several cells that change at the same time.
    pub fn changed_all(&self, cells: &[CellId]) -> Option<String> {
        let (mut dirty, mut stale, mut is_seen) = (0, 0, false);
        for source in cells.iter().map(|cell| Source::Cell(*cell)) {
            dirty |= self.dirty_of(source);
            stale |= self.stales(source);
            is_seen |= self.seen.contains(&source);
        }
        if dirty == 0 && stale == 0 && !is_seen {
            return None;
        }
        Some(format!(
            "mos_changed(&self->inst, {}, {})",
            self.bit_names(dirty),
            self.bit_names(stale)
        ))
    }

    /// Declares the frames around one, as far as a text names them.
    pub fn frames_around(&self, needs: &mut Needs, frame: usize, body: &str) -> String {
        use crate::code::function::mentions;
        let mut text = String::new();
        let mut at = frame;
        let mut lines: Vec<String> = Vec::new();
        // The way from the inside out, as far as something is needed.
        let mut around = Vec::new();
        while self.frames[at].kind != FrameKind::Inst {
            at = self.frames[at].up;
            around.push(at);
        }
        let last = (around.iter()).rposition(|f| mentions(body, self.frames[*f].var()));
        let mut from = frame;
        for of in around.iter().take(last.map_or(0, |n| n + 1)) {
            let (inner, outer) = (&self.frames[from], &self.frames[*of]);
            let way = if inner.kind == FrameKind::Item {
                "block.self"
            } else {
                "shown.block.self"
            };
            lines.push(format!(
                "  {} *{} = {}->{way};\n",
                outer.name,
                outer.var(),
                inner.var()
            ));
            from = *of;
        }
        if !lines.is_empty() {
            needs.add(Item::Inst(self.id));
        }
        for line in lines {
            _ = write!(text, "{line}");
        }
        text
    }

    /// Bits as a number. Few names say more than that.
    pub fn bit_names(&self, bits: u32) -> String {
        match bits {
            u32::MAX => "UINT32_MAX".into(),
            0..=9 => bits.to_string(),
            _ => format!("0x{bits:X}"),
        }
    }
}
