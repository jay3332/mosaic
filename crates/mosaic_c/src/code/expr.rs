//! Expressions.

use mosaic_ir::{Const, Expr, ExprKind, JsonOp, Ty, TyId};

use super::args::Want;
use super::value::{Fx, Own, Stops, Val};
use super::{Aside, Dest, Fun};
use crate::items::{Item, Op};
use crate::types::layout::{self, Repr, payload_names};
use crate::types::owners::address;

impl<'p> Fun<'_, 'p> {
    /// Translates an expression. What it does before its value is there is written; the rest is in the value.
    pub fn expr(&mut self, e: &'p Expr) -> Val {
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        match &e.kind {
            ExprKind::Const(Const::Bytes(_)) => {
                let val = self.static_value(e);
                val.unwrap_or_else(|| {
                    Val::constant(self.cx.empty(&mut self.needs, e.ty), Own::Static)
                })
            }
            ExprKind::Const(value) => self.constant(e.ty, value),
            _ if self.starts_task(e) => self.spawn(e, e),
            ExprKind::Local(id) => self.read_local(*id, e),
            ExprKind::Global(id) => self.global(*id),
            ExprKind::Unary(op, a) => self.unary(*op, a, e),
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, e),
            ExprKind::And(a, b) => match self.condition_value(e) {
                Some(val) => val,
                None => self.logic(true, a, b),
            },
            ExprKind::Or(a, b) => self.logic(false, a, b),
            ExprKind::Is(..) => match self.condition_value(e) {
                Some(val) => val,
                None => Val::constant("true", Own::Plain),
            },
            ExprKind::Convert(how, a) => self.convert(*how, a, e),
            ExprKind::Field(of, i) => self.field(of, *i, e),
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => match self.static_value(e) {
                Some(val) => val,
                None => self.structure(parts, e.ty),
            },
            ExprKind::Variant(case, parts) => match self.static_value(e) {
                Some(val) => val,
                None => self.variant(*case, parts, e.ty),
            },
            ExprKind::None => {
                let own = if self.cx.layouts.get(e.ty).counted {
                    Own::Static
                } else {
                    Own::Plain
                };
                self.need(Item::Type(self.cx.layouts.base(e.ty)));
                let is_place =
                    matches!(self.cx.layouts.get(e.ty).repr, Repr::Opt(_) | Repr::OptView);
                Val {
                    is_place,
                    ..Val::one(self.cx.none(e.ty), Fx::NONE).owned_by(own)
                }
            }
            ExprKind::Some(a) => self.some(a, e.ty),
            ExprKind::List(items) => match self.static_value(e) {
                Some(val) => val,
                None => self.list(items, e),
            },
            ExprKind::Map(entries) => self.map(entries, e),
            ExprKind::Concat(parts) => self.concat(parts, e.ty),
            ExprKind::Call(func, _, args) => self.call(*func, args, e),
            ExprKind::CallMut(func, _, place, args) => self.call_mut(*func, place, args, e),
            ExprKind::CallValue(callee, args) => self.call_value(callee, args, e),
            ExprKind::Closure(func, captures) => self.closure(*func, captures, e),
            ExprKind::Background(..) | ExprKind::Known(_) => {
                unreachable!("`background::lower` has written something else")
            }
            ExprKind::Block(..) | ExprKind::If(..) | ExprKind::Match(..) => self.branching(e),
            ExprKind::Try { value, wrap } => self.try_(value, *wrap, e),
            ExprKind::Await(of) => self.await_(of, e),
            ExprKind::Spawn(of) => self.spawn(of, e),
            ExprKind::Panic(message) => {
                self.panic(message, e);
                Val::constant("0", Own::Plain)
            }
            ExprKind::CheckRefined(id, of) => self.check_refined(*id, of, e),
            ExprKind::Json(op, of) => match op {
                JsonOp::Encode => self.encode(of, "false"),
                JsonOp::Decode => self.decode(of, None, e.ty),
            },
            ExprKind::CallService(service, method, args) => {
                self.call_service(*service, *method, args, e)
            }
            ExprKind::Cell(cell) if let Some(name) = self.known_number(*cell) => {
                Val::constant(name, Own::Plain)
            }
            ExprKind::Cell(_)
            | ExprKind::Token(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeView(_)
            | ExprKind::Render(_)
            | ExprKind::MakeService(..) => self.host_expr(e),
            ExprKind::Quantifier(q) => self.quantifier(q),
            ExprKind::CallTrait { .. }
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..)
            | ExprKind::Error => {
                self.problem(
                    e.span,
                    "specs and unfinished code don't run in a compiled program",
                );
                Val::constant("0", Own::Plain)
            }
        }
    }

    pub(crate) fn host_expr(&mut self, e: &'p Expr) -> Val {
        let host = self.host;
        match host.expr(self, e) {
            Some(val) => val,
            None => {
                self.problem(e.span, "this needs a component");
                Val::constant("0", Own::Plain)
            }
        }
    }

    /// Stops the program with a message. That gets an owner, because the stop can be caught, and nobody else would end it then.
    pub(crate) fn panic(&mut self, message: &'p Expr, e: &Expr) {
        self.enter();
        let text = self.expr(message);
        let text = self.settle(text, message.ty);
        if self.is_dead {
            return;
        }
        let text = self.owned(text, message.ty);
        let line = self.cx.at(e.span);
        self.stmt(
            &format!("mos_stop_str(\"program.panic\", {}, {line})", text.text),
            text.fx.and(Fx {
                stops: Stops::Any,
                ..Fx::NONE
            }),
        );
        self.is_dead = true;
    }

    /// `a.name`
    pub(crate) fn field(&mut self, of: &'p Expr, i: u32, whole: &'p Expr) -> Val {
        if matches!(
            self.cx.program.types.get(self.cx.layouts.base(of.ty)),
            Ty::Service(..)
        ) {
            return self.host_expr(whole);
        }
        match self.held(whole) {
            Some(ty) => {
                let place = self.field_of(of, i, ty);
                self.listed(&place, ty)
            }
            None => self.field_of(of, i, whole.ty),
        }
    }

    /// The place of a field, which has this type there.
    pub(super) fn field_of(&mut self, of: &'p Expr, i: u32, ty: TyId) -> Val {
        let val = self.expr(of);
        let val = if self.cx.layouts.is_held(ty) {
            self.placed(val, of.ty)
        } else {
            self.lent(val, of.ty)
        };
        let name = self.member_name(of.ty, i);
        let own = match val.own {
            _ if !self.cx.layouts.get(ty).counted => Own::Plain,
            Own::Static => Own::Static,
            _ => Own::Lent,
        };
        Val {
            is_place: val.is_place,
            ..Val::place(val.member(&name), own, val.fx)
        }
    }

    /// The name of a field or a part of a tuple.
    pub(crate) fn member_name(&self, ty: TyId, i: u32) -> String {
        match self.cx.program.types.get(self.cx.layouts.base(ty)) {
            Ty::Struct(id, _) => self.cx.layouts.field_name(*id, i).to_owned(),
            _ => format!("_{i}"),
        }
    }

    /// Who owns something that is made of parts, all of which it owns.
    fn made_of(vals: &[Val]) -> Own {
        if vals.iter().any(|v| v.own == Own::Given) {
            Own::Given
        } else if vals.iter().any(|v| v.own == Own::Static) {
            Own::Static
        } else {
            Own::Plain
        }
    }

    /// Who owns something of a type that is made of owned parts.
    fn whole(&self, vals: &[Val], ty: TyId) -> Own {
        if self.cx.layouts.get(ty).counted && Self::made_of(vals) == Own::Plain {
            Own::Static
        } else {
            Self::made_of(vals)
        }
    }

    /// `(Point){.x = 1, .y = 2}`
    fn structure(&mut self, parts: &'p [Expr], ty: TyId) -> Val {
        let want = |i: usize| match self.cx.layouts.get(ty).repr {
            Repr::Struct(id) => self.place_want(self.cx.layouts.field_ty(id, i as u32)),
            _ => Want::Own,
        };
        let wants: Vec<_> = parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p, want(i)))
            .collect();
        let vals = self.operands(&wants);
        let name = self.cx.ty(&mut self.needs, ty).to_owned();
        let fields = (0..parts.len()).map(|i| self.member_name(ty, i as u32));
        let values: Vec<String> = fields
            .zip(&vals)
            .map(|(f, v)| format!(".{f} = {}", v.text))
            .collect();
        let text = if values.is_empty() {
            format!("({name}){{0}}")
        } else {
            format!("({name}){{{}}}", values.join(", "))
        };
        let fx = vals.iter().fold(Fx::NONE, |fx, v| fx.and(v.fx));
        Val {
            is_place: true,
            ..Val::one(text, fx).owned_by(self.whole(&vals, ty))
        }
    }

    /// `(Shape){.tag = SHAPE_CIRCLE, .as.circle = 2.0}`
    pub(crate) fn variant(&mut self, case: u32, parts: &'p [Expr], ty: TyId) -> Val {
        let wants: Vec<_> = parts.iter().map(|p| (p, Want::Own)).collect();
        let vals = self.operands(&wants);
        self.variant_of(case, vals, ty)
    }

    /// A case of an enum with parts that are there already, and owned.
    pub(crate) fn variant_of(&mut self, case: u32, vals: Vec<Val>, ty: TyId) -> Val {
        let Ty::Enum(id, _) = *self.cx.program.types.get(self.cx.layouts.base(ty)) else {
            return Val::constant("0", Own::Plain);
        };
        let tag = self.cx.layouts.case_name(id, case).to_owned();
        let name = self.cx.ty(&mut self.needs, ty).to_owned();
        let layout = self.cx.layouts.get(ty);
        if !layout.is_aggregate() {
            self.need(Item::Cases(id));
            return Val::constant(tag, Own::Plain);
        }
        let own = self.whole(&vals, ty);
        if vals.is_empty() {
            return Val {
                is_place: true,
                ..Val::one(format!("({name}){{.tag = {tag}}}"), Fx::NONE).owned_by(own)
            };
        }
        let cases = &self.cx.program.enums[id].cases;
        let member =
            layout::members(cases.iter().map(|c| c.name.as_str())).swap_remove(case as usize);
        let payload = &cases[case as usize].payload;
        let mut has_box = false;
        let mut texts = Vec::new();
        let mut fx = Fx::NONE;
        for (p, val) in vals.into_iter().enumerate() {
            if self.cx.layouts.is_boxed(id, case, p as u32) {
                has_box = true;
                let (text, part_fx) = self.boxed(val, payload[p].1);
                texts.push(text);
                fx = fx.and(part_fx);
            } else {
                texts.push(val.text);
                fx = fx.and(val.fx);
            }
        }
        let own = if has_box { Own::Given } else { own };
        let text = if let [value] = texts.as_slice() {
            format!("({name}){{.tag = {tag}, .as.{member} = {value}}}")
        } else {
            let fields = payload_names(&cases[case as usize]);
            let values: Vec<String> = fields
                .iter()
                .zip(&texts)
                .map(|(f, v)| format!(".{f} = {v}"))
                .collect();
            format!(
                "({name}){{.tag = {tag}, .as.{member} = {{{}}}}}",
                values.join(", ")
            )
        };
        Val {
            is_place: true,
            ..Val::one(text, fx).owned_by(own)
        }
    }

    /// Moves an owned value into a box.
    fn boxed(&mut self, val: Val, ty: TyId) -> (String, Fx) {
        self.need(Item::Box(self.cx.layouts.base(ty)));
        let name = self.cx.layouts.box_name(ty).to_owned();
        let val = if val.is_place {
            val
        } else {
            self.spill(val, ty)
        };
        (format!("{name}_new({})", address(&val.text)), val.fx)
    }

    /// An optional with a value.
    pub(crate) fn some(&mut self, a: &'p Expr, ty: TyId) -> Val {
        match self.cx.layouts.get(ty).repr {
            Repr::Opt(_) | Repr::OptBox(_) => {
                let val = self.wanted(a, Want::Own);
                self.some_of(val, a.ty, ty)
            }
            Repr::OptBool => {
                let val = self.expr(a);
                Self::some_bool(val)
            }
            _ => self.expr(a),
        }
    }

    /// The number is the same, but who takes the address of a `bool` doesn't get one of an optional.
    fn some_bool(val: Val) -> Val {
        if !val.is_place {
            return val;
        }
        Val {
            text: format!("(uint8_t){}", val.text),
            is_place: false,
            ..val
        }
    }

    /// The same for a value that is there already. It has to be owned when the optional isn't the same thing in C.
    pub(crate) fn some_of(&mut self, val: Val, of: TyId, ty: TyId) -> Val {
        match self.cx.layouts.get(ty).repr {
            Repr::Opt(_) => {
                let name = self.cx.ty(&mut self.needs, ty).to_owned();
                let own = self.whole(std::slice::from_ref(&val), ty);
                Val {
                    is_place: true,
                    ..Val::one(
                        format!("({name}){{.value = {}, .has = true}}", val.text),
                        val.fx,
                    )
                    .owned_by(own)
                }
            }
            Repr::OptBox(_) => {
                let (text, fx) = self.boxed(val, of);
                Val::given(text, fx)
            }
            Repr::OptBool => Self::some_bool(val),
            _ => val,
        }
    }

    /// The value in an optional that has one.
    pub(crate) fn inside_some(&self, val: &Val, ty: TyId) -> Val {
        let own = if val.own == Own::Given || matches!(val.own, Own::Slot(_)) {
            Own::Lent
        } else {
            val.own
        };
        if let Some(pointer) = &val.pointer {
            return Val::place(format!("*{pointer}"), own, val.fx);
        }
        match self.cx.layouts.get(ty).repr {
            Repr::Opt(_) => Val {
                is_place: val.is_place,
                ..Val::place(val.member("value"), own, val.fx)
            },
            Repr::OptBox(_) => Val::place(
                format!("{}->value", val.at(super::value::prec::ONE)),
                own,
                val.fx,
            ),
            _ => val.clone().owned_by(own),
        }
    }

    /// `[a, b]`, also as a set.
    fn list(&mut self, items: &'p [Expr], e: &'p Expr) -> Val {
        if items.is_empty() {
            return Val::constant(self.cx.empty(&mut self.needs, e.ty), Own::Static);
        }
        let name = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let is_set = matches!(self.cx.layouts.get(e.ty).repr, Repr::Set(_));
        let leaves = items.iter().any(|i| self.flow.leaves(i));
        let waits = items.iter().any(|i| self.flow.awaits(i));
        let new = Val::given(format!("{name}_new({})", items.len()), Fx::NONE);
        let list = if leaves {
            self.hold(new, e.ty, waits)
        } else {
            self.spill(new, e.ty)
        };
        let before = self.fx;
        for (i, item) in items.iter().enumerate() {
            if self.is_dead {
                break;
            }
            self.enter();
            if is_set {
                let val = self.wanted(item, Want::Lent);
                self.stmt(
                    &format!("{name}_insert(&{}, {})", list.text, val.text),
                    val.fx,
                );
            } else {
                if self.flow.leaves(item) && i > 0 {
                    self.stmt(&format!("{}->head.count = {i}", list.text), Fx::NONE);
                }
                let val = self.wanted(item, Want::Own);
                self.stmt(&format!("{}->at[{i}] = {}", list.text, val.text), val.fx);
            }
            self.leave();
        }
        if !is_set {
            self.stmt(
                &format!("{}->head.count = {}", list.text, items.len()),
                Fx::NONE,
            );
        }
        _ = before;
        self.owned(list, e.ty)
    }

    /// `[k: v]`
    fn map(&mut self, entries: &'p [(Expr, Expr)], e: &'p Expr) -> Val {
        if entries.is_empty() {
            return Val::constant(self.cx.empty(&mut self.needs, e.ty), Own::Static);
        }
        let name = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let leaves = entries
            .iter()
            .any(|(k, v)| self.flow.leaves(k) || self.flow.leaves(v));
        let waits = entries
            .iter()
            .any(|(k, v)| self.flow.awaits(k) || self.flow.awaits(v));
        let new = Val::given(format!("{name}_new({})", entries.len()), Fx::NONE);
        let map = if leaves {
            self.hold(new, e.ty, waits)
        } else {
            self.spill(new, e.ty)
        };
        for (key, value) in entries {
            if self.is_dead {
                break;
            }
            self.enter();
            let vals = self.operands(&[(key, Want::Lent), (value, Want::Own)]);
            self.stmt(
                &format!(
                    "{name}_put(&{}, {}, {})",
                    map.text, vals[0].text, vals[1].text
                ),
                vals[0].fx.and(vals[1].fx),
            );
            self.leave();
        }
        self.owned(map, e.ty)
    }

    /// `e?`
    fn try_(&mut self, value: &'p Expr, wrap: Option<u32>, e: &'p Expr) -> Val {
        let val = self.expr(value);
        if self.is_dead {
            return val;
        }
        // Whoever goes on owns the value.
        let val = self.looked_at(val, value.ty, false);
        let is_optional = matches!(
            self.cx.program.types.get(self.cx.layouts.base(value.ty)),
            Ty::Optional(_)
        );
        let ret = self.ret;
        if is_optional {
            let is_none = self.has_value(&val, value.ty, false);
            let alive = self.alive();
            let ((), aside) = self.inside(|f| {
                if let Own::Slot(id) = val.own {
                    f.slots[id].is_live = false; // there is nothing in it
                }
                let none = Val {
                    is_place: false,
                    ..Val::one(f.cx.none(ret), Fx::NONE).owned_by(Own::Static)
                };
                f.return_value(none);
            });
            self.braces(&format!("if ({})", is_none.text), &aside);
            self.set_alive(&alive);
            let inner = self.inside_some(&val, value.ty);
            return self.moved_part(val.own, inner, e.ty);
        }
        // A `Result`: the first case has the value, the second the error.
        let Ty::Enum(id, _) = *self.cx.program.types.get(self.cx.layouts.base(value.ty)) else {
            return val;
        };
        let ok = self.cx.layouts.case_name(id, 0).to_owned();
        let alive = self.alive();
        let ((), aside) = self.inside(|f| {
            let error = f.part(&val, id, 1, 0);
            let ty = f.cx.program.enums[id].cases[1].payload[0].1;
            let error = f.moved_part(val.own, error, ty);
            let error = f.owned(error, ty);
            let error = match wrap {
                Some(case) => {
                    let wide = f.error_type(ret);
                    f.variant_of(case, vec![error], wide)
                }
                None => error,
            };
            let result = f.variant_of(1, vec![error], ret);
            f.return_value(result);
        });
        self.braces(&format!("if ({} != {ok})", val.member("tag")), &aside);
        self.set_alive(&alive);
        let has_value = !self.cx.program.enums[id].cases[0].payload.is_empty();
        if !has_value {
            return Val::constant("0", Own::Plain);
        }
        let inner = self.part(&val, id, 0, 0);
        self.moved_part(val.own, inner, e.ty)
    }

    /// The type of the errors of a `Result`.
    fn error_type(&self, result: TyId) -> TyId {
        match self.cx.program.types.get(self.cx.layouts.base(result)) {
            Ty::Enum(id, _) => self.cx.program.enums[*id].cases[1].payload[0].1,
            _ => result,
        }
    }

    /// The only counted part of a value: it can be taken out when the whole could be.
    pub(crate) fn moved_part(&mut self, whole: Own, part: Val, ty: TyId) -> Val {
        if !self.cx.layouts.get(ty).counted {
            return part.owned_by(Own::Plain);
        }
        match whole {
            Own::Slot(id) if self.can_move(id) && !part.text.contains("->value") => {
                self.slots[id].is_live = false;
                part.owned_by(Own::Given)
            }
            _ => part,
        }
    }

    /// A part of the payload of a value that has this case.
    pub(crate) fn part(&mut self, val: &Val, id: mosaic_ir::EnumId, case: u32, part: u32) -> Val {
        let cases = &self.cx.program.enums[id].cases;
        let member =
            layout::members(cases.iter().map(|c| c.name.as_str())).swap_remove(case as usize);
        let payload = &cases[case as usize].payload;
        let mut place = val.member(&format!("as.{member}"));
        if payload.len() > 1 {
            place = format!(
                "{place}.{}",
                payload_names(&cases[case as usize]).swap_remove(part as usize)
            );
        }
        if self.cx.layouts.is_boxed(id, case, part) {
            place = format!("{place}->value");
        }
        let own = match val.own {
            _ if !self.cx.layouts.get(payload[part as usize].1).counted => Own::Plain,
            Own::Static => Own::Static,
            _ => Own::Lent,
        };
        Val {
            is_place: val.is_place,
            ..Val::place(place, own, val.fx)
        }
    }

    /// `T.from(x)` for a refinement type.
    fn check_refined(&mut self, id: mosaic_ir::RefinedId, of: &'p Expr, e: &'p Expr) -> Val {
        let val = self.expr(of);
        if self.is_dead {
            return val;
        }
        let val = self.looked_at(val, of.ty, false);
        let accepts = self.cx.accepts(&mut self.needs, id, &val.text);
        let alive = self.alive();
        let ty = e.ty;
        let inner = val.clone();
        let (some, aside) = self.inside(|f| {
            let inner = f.owned(inner, of.ty);
            f.some_of(inner, of.ty, ty)
        });
        let some = self.finish_aside(some, aside, ty);
        self.set_alive(&alive);
        let none = self.cx.none(ty);
        let counted = self.cx.layouts.get(ty).counted;
        if let Own::Slot(slot) = val.own {
            // Taken in one case, and dropped in the other.
            self.slots[slot].is_live = false;
            let (name, key) = self.temp();
            let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
            let (place, head) = self.declare(&name, key, &c_type);
            self.stmt(&format!("{head}{place} = {none}"), Fx::NONE);
            let drop = self
                .cx
                .drop(&mut self.needs, of.ty, &val.text)
                .unwrap_or_default();
            self.stmt(&format!("if ({accepts}) {place} = {}", some.text), Fx::NONE);
            self.line(&format!("else {drop};"));
            return Val::place(place, Own::Given, Fx::NONE);
        }
        let own = if counted { Own::Given } else { Own::Plain };
        Val::new(
            format!("{accepts} ? {} : {none}", some.text),
            super::value::prec::COND,
            val.fx,
        )
        .owned_by(own)
    }

    /// Writes what was held back for a value, which is then given as it is.
    pub(crate) fn finish_aside(&mut self, val: Val, aside: Aside, _ty: TyId) -> Val {
        self.put(&aside);
        val
    }

    /// `json.encode(value, pretty)`
    pub(crate) fn encode(&mut self, of: &'p Expr, pretty: &str) -> Val {
        let val = self.expr(of);
        self.encode_val(val, of.ty, pretty, None)
    }

    pub(crate) fn encode_val(
        &mut self,
        val: Val,
        ty: TyId,
        pretty: &str,
        names: Option<&str>,
    ) -> Val {
        let val = self.placed(val, ty);
        let (name, _) = self.temp();
        let put = self.cx.json_put(&mut self.needs, ty, &val.text);
        let put = put.replacen("(w, ", &format!("(&{name}, "), 1);
        self.declared += 1;
        self.line(&format!("mos_writer {name};"));
        let fx = val.fx.and(Fx {
            stops: Stops::Any,
            ..Fx::NONE
        });
        let names = names.map_or_else(String::new, |names| format!("{name}.names = {names}, "));
        self.stmt(
            &format!("mos_json_begin(&{name}, {pretty}), {names}{put}"),
            fx,
        );
        Val::given(format!("mos_json_text(&{name})"), Fx::NONE)
    }

    /// `json.decode(text, names)`, which gives a `Result`.
    pub(crate) fn decode(&mut self, of: &'p Expr, names: Option<&'p Expr>, ty: TyId) -> Val {
        let (val, names) = match names {
            None => (self.wanted(of, Want::Lent), "MOS_NAMES_SAME".to_owned()),
            Some(names) => {
                let vals = self.operands(&[(of, Want::Lent), (names, Want::Lent)]);
                let mut vals = vals.into_iter();
                match (vals.next(), vals.next()) {
                    (Some(val), Some(names)) => (val, names.text),
                    _ => return Val::constant("MOS_EMPTY", Own::Static),
                }
            }
        };
        let Ty::Enum(id, _) = *self.cx.program.types.get(self.cx.layouts.base(ty)) else {
            return val;
        };
        self.need(Item::Op(self.cx.layouts.base(ty), Op::Decode));
        _ = id;
        let name = self.cx.op_name(ty, Op::Decode);
        Val::given(
            format!("{name}({}, {names})", val.text),
            val.fx.and(Fx {
                stops: Stops::Any,
                ..Fx::NONE
            }),
        )
    }

    /// Ends a value that nobody wants.
    pub(crate) fn forget(&mut self, val: Val, ty: TyId) {
        if self.is_dead {
            return;
        }
        match val.own {
            Own::Given if self.cx.layouts.get(ty).is_aggregate() => {
                let val = self.spill(val, ty);
                if let Some(drop) = self.cx.drop(&mut self.needs, ty, &val.text) {
                    self.stmt(&drop, Fx::NONE);
                }
            }
            Own::Given => {
                if let Some(drop) = self.cx.drop(&mut self.needs, ty, &val.text) {
                    self.stmt(&drop, val.fx);
                }
            }
            _ if val.fx.is_active() => self.stmt(
                &format!("(void){}", val.at(super::value::prec::UNARY)),
                val.fx,
            ),
            _ => {}
        }
    }

    /// Puts a value where it belongs.
    pub(crate) fn deliver(&mut self, val: Val, ty: TyId, dest: &Dest) {
        if self.is_dead {
            return;
        }
        match dest {
            Dest::None => self.forget(val, ty),
            Dest::Return => self.return_value(val),
            Dest::Init(place) => {
                let val = self.owned(val, ty);
                self.stmt(&format!("{place} = {}", val.text), val.fx);
            }
            Dest::Slot(id) => {
                let val = self.owned(val, ty);
                self.store(*id, &val);
            }
        }
    }

    /// Stores an owned value in a slot, which is alive then.
    pub(crate) fn store(&mut self, id: usize, val: &Val) {
        let slot = self.slots[id].clone();
        self.touch(slot.key, slot.born);
        let text = if slot.is_live {
            self.cx
                .set(&mut self.needs, slot.ty, &slot.place, &val.text)
        } else {
            format!("{} = {}", slot.place, val.text)
        };
        let mut fx = val.fx;
        if let super::Key::Local(local) = slot.key {
            fx.writes |= super::value::bit(local);
        }
        self.stmt(&text, fx);
        self.slots[id].is_live = true;
    }
}
