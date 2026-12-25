//! Patterns: what has to be true for a value to match, and what gets a name then.

use mosaic_ir::{BinaryOp, Expr, LocalId, Pattern, PatternVar, Ty, TyId};

use super::binary::join;
use super::value::{Fx, Own, Val, prec};
use super::{Fun, Key, Var};
use crate::items::Item;
use crate::types::layout::Repr;
use crate::types::owners::address;

/// A name for a part of a value.
#[derive(Clone, Debug)]
pub(crate) struct Bind {
    pub local: LocalId,
    pub val: Val,
    pub ty: TyId,
}

/// Whether a pattern gives names to anything.
pub(crate) fn binds(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind(_) => true,
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) | Pattern::Or(parts) => {
            parts.iter().any(binds)
        }
        Pattern::Some(inner) => binds(inner),
        _ => false,
    }
}

/// Whether every value matches.
pub(crate) fn always(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Any | Pattern::Bind(_) => true,
        Pattern::Tuple(parts) => parts.iter().all(always),
        Pattern::Or(parts) => parts.iter().any(always),
        _ => false,
    }
}

impl<'p> Fun<'_, 'p> {
    /// Evaluates a value whose parts are looked at several times. It is a place that stays as it is, or a constant.
    pub(crate) fn scrutinee(&mut self, e: &'p Expr) -> Val {
        let val = self.expr(e);
        if self.is_dead {
            return val;
        }
        self.looked_at(val, e.ty, self.flow.awaits(e))
    }

    pub(crate) fn looked_at(&mut self, val: Val, ty: TyId, waits: bool) -> Val {
        if val.pointer.is_some() && !waits && !val.fx.is_active() {
            let own = if val.own == Own::Given {
                Own::Lent
            } else {
                val.own
            };
            return val.owned_by(own);
        }
        match val.own {
            Own::Given => self.hold(val, ty, waits),
            _ if val.is_place && !val.fx.is_active() && !val.text.contains('(') => val,
            _ if val.is_apart() && !self.cx.layouts.get(ty).is_aggregate() => val,
            _ => self.spill_as(val, ty, waits),
        }
    }

    /// What has to be true for `val` to match: `true` when nothing has to be. Names that the pattern gives are added to `names`.
    pub(crate) fn matches(
        &mut self,
        val: &Val,
        ty: TyId,
        pattern: &'p Pattern,
        names: &mut Vec<Bind>,
    ) -> Val {
        let base = self.cx.layouts.base(ty);
        let yes = || Val::constant("true", Own::Plain);
        match pattern {
            Pattern::Any => yes(),
            Pattern::Bind(PatternVar::Local(local)) => {
                names.push(Bind {
                    local: *local,
                    val: val.clone(),
                    ty,
                });
                yes()
            }
            Pattern::Bind(PatternVar::Cell(cell)) => {
                let host = self.host;
                host.bind(self, *cell, val.clone(), ty);
                yes()
            }
            Pattern::Const(value) => {
                let value = self.constant(ty, value);
                match self.cx.layouts.get(ty).repr {
                    Repr::Str if value.text == "MOS_EMPTY" => {
                        Val::one(format!("mos_str_is_empty({})", val.text), val.fx)
                    }
                    Repr::Str => {
                        Val::one(format!("mos_str_eq({}, {})", val.text, value.text), val.fx)
                    }
                    Repr::Bool if value.text == "true" => val.clone().owned_by(Own::Plain),
                    Repr::Bool => {
                        Val::new(format!("!{}", val.at(prec::UNARY)), prec::UNARY, val.fx)
                    }
                    _ => join(&val.clone().owned_by(Own::Plain), BinaryOp::Eq, &value),
                }
            }
            Pattern::Range(first, last, exclusive) => {
                let (first, last) = (self.constant(ty, first), self.constant(ty, last));
                let is_unsigned =
                    matches!(self.cx.layouts.get(ty).repr, Repr::Int(int) if !int.signed());
                let end = join(
                    val,
                    if *exclusive {
                        BinaryOp::Lt
                    } else {
                        BinaryOp::Le
                    },
                    &last,
                );
                if is_unsigned && first.text.trim_end_matches('u') == "0" {
                    return end;
                }
                both(join(val, BinaryOp::Ge, &first), end)
            }
            Pattern::Variant(case, parts) => {
                let Ty::Enum(id, _) = *self.cx.program.types.get(base) else {
                    return yes();
                };
                let tag = Val::one(self.cx.layouts.case_name(id, *case), Fx::NONE);
                if !self.cx.layouts.get(ty).is_aggregate() {
                    self.need(Item::Cases(id));
                    return join(&val.clone().owned_by(Own::Plain), BinaryOp::Eq, &tag);
                }
                let mut test = if self.cx.program.enums[id].cases.len() == 1 {
                    yes()
                } else {
                    join(&Val::one(val.member("tag"), val.fx), BinaryOp::Eq, &tag)
                };
                for (p, part) in parts.iter().enumerate() {
                    if matches!(part, Pattern::Any) {
                        continue;
                    }
                    let place = self.part(val, id, *case, p as u32);
                    let part_ty = self.cx.program.enums[id].cases[*case as usize].payload[p].1;
                    let inner = self.matches(&place, part_ty, part, names);
                    test = both(test, inner);
                }
                test
            }
            Pattern::None => self.has_value(val, ty, false),
            Pattern::Some(inner) => {
                let Ty::Optional(of) = *self.cx.program.types.get(base) else {
                    return yes();
                };
                let has = self.has_value(val, ty, true);
                let value = self.inside_some(val, ty);
                let inner = self.matches(&value, of, inner, names);
                both(has, inner)
            }
            Pattern::Tuple(parts) => {
                let types = match self.cx.program.types.get(base) {
                    Ty::Tuple(types) => types.clone(),
                    _ => return yes(),
                };
                let mut test = yes();
                for (i, (part, part_ty)) in parts.iter().zip(types).enumerate() {
                    let own = if self.cx.layouts.get(part_ty).counted {
                        val.own
                    } else {
                        Own::Plain
                    };
                    let own = if matches!(own, Own::Slot(_) | Own::Given) {
                        Own::Lent
                    } else {
                        own
                    };
                    let place = Val {
                        is_place: val.is_place,
                        ..Val::place(val.member(&format!("_{i}")), own, val.fx)
                    };
                    let inner = self.matches(&place, part_ty, part, names);
                    test = both(test, inner);
                }
                test
            }
            Pattern::Or(choices) => self.one_of(val, ty, choices, names),
        }
    }

    /// Any of several patterns, which all give the same names.
    fn one_of(
        &mut self,
        val: &Val,
        ty: TyId,
        choices: &'p [Pattern],
        names: &mut Vec<Bind>,
    ) -> Val {
        if !choices.iter().any(binds) {
            let tests: Vec<Val> = choices
                .iter()
                .map(|p| self.matches(val, ty, p, names))
                .collect();
            if tests.iter().any(|t| t.text == "true") {
                return Val::constant("true", Own::Plain);
            }
            let text: Vec<String> = tests
                .iter()
                .map(|t| {
                    if t.prec == prec::AND {
                        format!("({})", t.text)
                    } else {
                        t.at(prec::OR)
                    }
                })
                .collect();
            return Val::new(
                text.join(" || "),
                if tests.len() == 1 {
                    tests[0].prec
                } else {
                    prec::OR
                },
                val.fx,
            );
        }
        // Each of them has the parts somewhere else, so the names go through variables.
        let mut vars: Vec<(LocalId, String, TyId, bool)> = Vec::new();
        let (found, _) = self.temp();
        let mut first = true;
        for choice in choices {
            let mut parts = Vec::new();
            let (test, aside) = self.aside(|f| f.matches(val, ty, choice, &mut parts));
            if first {
                self.declared += 1;
                self.line(&format!("bool {found} = false;"));
                for bind in &parts {
                    let (name, _) = self.temp();
                    let points = self.cx.layouts.get(bind.ty).is_aggregate() && bind.val.is_place;
                    let c_type = self.cx.ty(&mut self.needs, bind.ty).to_owned();
                    self.declared += 1;
                    self.line(&if points {
                        format!("const {c_type} *{name} = NULL;")
                    } else {
                        format!("{c_type} {name} = {{0}};")
                    });
                    vars.push((bind.local, name, bind.ty, points));
                }
            }
            self.put(&aside);
            let ((), body) = self.inside(|f| {
                for bind in &parts {
                    if let Some((_, name, _, points)) = vars.iter().find(|v| v.0 == bind.local) {
                        let value = if *points {
                            address(&bind.val.text)
                        } else {
                            bind.val.text.clone()
                        };
                        f.stmt(&format!("{name} = {value}"), Fx::NONE);
                    }
                }
                f.stmt(&format!("{found} = true"), Fx::NONE);
            });
            let test = both(
                if first {
                    Val::constant("true", Own::Plain)
                } else {
                    Val::new(format!("!{found}"), prec::UNARY, Fx::NONE)
                },
                test,
            );
            self.braces(&format!("if ({})", test.text), &body);
            first = false;
        }
        for (local, name, ty, points) in vars {
            let own = if self.cx.layouts.get(ty).counted {
                if val.own == Own::Static {
                    Own::Static
                } else {
                    Own::Lent
                }
            } else {
                Own::Plain
            };
            let place = if points { format!("*{name}") } else { name };
            names.push(Bind {
                local,
                val: Val::place(
                    place,
                    own,
                    Fx {
                        reads: val.fx.reads,
                        sees: val.fx.sees,
                        ..Fx::NONE
                    },
                ),
                ty,
            });
        }
        Val::place(found, Own::Plain, Fx::NONE)
    }

    /// Gives the names, once it is known that the value matches. When the whole value is in a slot that ends here, its parts are taken out.
    pub(crate) fn bind_all(&mut self, names: Vec<Bind>, whole: Option<(&Val, TyId, &'p Pattern)>) {
        if self.is_dead {
            return;
        }
        if let Some((val, ty, pattern)) = whole
            && let Own::Slot(slot) = val.own
            && self.can_move(slot)
        {
            let mut parts = Vec::new();
            if self.take_apart(val, ty, pattern, &mut parts)
                && parts
                    .iter()
                    .any(|p| p.2.is_some_and(|id| self.wants_owner(id)))
            {
                self.slots[slot].is_live = false;
                for (part, ty, local) in parts {
                    match local {
                        Some(id) if self.flow.reads(id) > 0 || self.flow.is_changed(id) => {
                            self.bind(id, part.owned_by(Own::Given), ty)
                        }
                        _ => self.forget_place(&part, ty),
                    }
                }
                return;
            }
        }
        for Bind { local, val, ty } in names {
            self.bind(local, val, ty);
        }
    }

    /// Whether a name for a part of something is better off with an owner.
    fn wants_owner(&self, id: LocalId) -> bool {
        self.flow.reads(id) > 0
            && self.cx.layouts.get(self.locals[id].ty).counted
            && !self.uses.local(id).borrows
    }

    fn forget_place(&mut self, part: &Val, ty: TyId) {
        if let Some(drop) = self.cx.drop(&mut self.needs, ty, &part.text) {
            self.stmt(&drop, Fx::NONE);
        }
    }

    /// The parts of a value that has to match the pattern, so that every counted thing in it is in one of them. False when that isn't possible.
    fn take_apart(
        &mut self,
        val: &Val,
        ty: TyId,
        pattern: &'p Pattern,
        out: &mut Vec<(Val, TyId, Option<LocalId>)>,
    ) -> bool {
        let base = self.cx.layouts.base(ty);
        match pattern {
            Pattern::Any | Pattern::Const(_) | Pattern::Range(..) => {
                out.push((val.clone(), ty, None))
            }
            Pattern::Bind(PatternVar::Local(id)) => out.push((val.clone(), ty, Some(*id))),
            Pattern::Bind(PatternVar::Cell(_)) | Pattern::Or(_) => return false,
            Pattern::None => {}
            Pattern::Variant(case, parts) => {
                let Ty::Enum(id, _) = *self.cx.program.types.get(base) else {
                    return false;
                };
                if !self.cx.layouts.get(ty).is_aggregate() {
                    return true;
                }
                for (p, part) in parts.iter().enumerate() {
                    if self.cx.layouts.is_boxed(id, *case, p as u32) {
                        return false;
                    }
                    let place = self.part(val, id, *case, p as u32);
                    let part_ty = self.cx.program.enums[id].cases[*case as usize].payload[p].1;
                    if !self.take_apart(&place, part_ty, part, out) {
                        return false;
                    }
                }
            }
            Pattern::Some(inner) => {
                let Ty::Optional(of) = *self.cx.program.types.get(base) else {
                    return false;
                };
                if matches!(self.cx.layouts.get(ty).repr, Repr::OptBox(_)) {
                    return false;
                }
                let value = self.inside_some(val, ty);
                return self.take_apart(&value, of, inner, out);
            }
            Pattern::Tuple(parts) => {
                let types = match self.cx.program.types.get(base) {
                    Ty::Tuple(types) => types.clone(),
                    _ => return false,
                };
                for (i, (part, part_ty)) in parts.iter().zip(types).enumerate() {
                    let place = Val::place(val.member(&format!("_{i}")), Own::Lent, val.fx);
                    if !self.take_apart(&place, part_ty, part, out) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Whether a place is the same as long as the code goes on that a name is for.
    fn is_steady(&self, val: &Val) -> bool {
        val.is_place
            && !val.fx.sees
            && !val.fx.is_active()
            && val.fx.reads & self.changing == 0
            && !val.text.contains('(')
    }

    /// Makes a local out of a value.
    pub(crate) fn bind(&mut self, id: LocalId, val: Val, ty: TyId) {
        if self.is_dead {
            return;
        }
        let reads = self.flow.reads(id);
        let is_changed = self.flow.is_changed(id);
        if reads == 0 && !is_changed {
            self.forget(val, ty);
            return;
        }
        let layout = self.cx.layouts.get(ty);
        let can_point = !self.choices.no_borrow.contains(&id);
        let borrows = self.uses.local(id).borrows && !is_changed && can_point;
        let is_static = val.own == Own::Static && !is_changed;
        if borrows
            && matches!(val.own, Own::Lent | Own::Plain | Own::Static)
            && self.is_steady(&val)
            && (reads == 1 || layout.is_aggregate())
        {
            // It is another name for that place.
            self.vars[id] = Some(Var {
                place: val.text,
                slot: None,
                born: self.waits,
                is_pointer: true,
                is_static,
            });
            return;
        }
        let key = Key::Local(id);
        let name = self.local_name(id);
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        let points = layout.is_aggregate()
            && val.is_place
            && val.own != Own::Given
            && (borrows || is_static && can_point && layout.size > 16);
        if points {
            let (place, head) = self.declare(&name, key, &format!("const {c_type} *"));
            self.stmt(&format!("{head}{place} = {}", address(&val.text)), val.fx);
            self.vars[id] = Some(Var {
                place: format!("*{place}"),
                slot: None,
                born: self.waits,
                is_pointer: true,
                is_static,
            });
            return;
        }
        let is_owner = layout.counted
            && !is_static
            && !(borrows && matches!(val.own, Own::Lent | Own::Slot(_)));
        let val = if is_owner { self.owned(val, ty) } else { val };
        let (place, head) = self.declare(&name, key, &c_type);
        let text = plain_initial(&val, &c_type, !head.is_empty());
        self.stmt(&format!("{head}{place} = {text}"), val.fx);
        if reads == 0 {
            self.line(&format!("MOS_UNUSED({place});"));
        }
        let slot = is_owner.then(|| self.add_slot(ty, place.clone(), key, true));
        self.vars[id] = Some(Var {
            place,
            slot,
            born: self.waits,
            is_pointer: false,
            is_static,
        });
    }
}

/// `{.x = 1}` instead of `(Point){.x = 1}` where a variable gets its first value.
fn plain_initial(val: &Val, ty: &str, declares: bool) -> String {
    match val
        .text
        .strip_prefix('(')
        .and_then(|t| t.strip_prefix(ty))
        .and_then(|t| t.strip_prefix(')'))
    {
        Some(rest) if declares && rest.starts_with('{') && is_one_group(rest) => rest.to_owned(),
        _ => val.text.clone(),
    }
}

/// Whether the text is one pair of braces with something in it.
fn is_one_group(text: &str) -> bool {
    let mut depth = 0;
    let mut in_quotes = false;
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '"' => in_quotes = !in_quotes,
            '{' if !in_quotes => depth += 1,
            '}' if !in_quotes => {
                depth -= 1;
                if depth == 0 {
                    return i + 1 == text.len();
                }
            }
            _ => {}
        }
    }
    false
}

/// `a && b`, without what is always true.
pub(crate) fn both(a: Val, b: Val) -> Val {
    if a.text == "true" {
        return b;
    }
    if b.text == "true" {
        return a;
    }
    let part = |val: &Val| {
        if val.prec < prec::AND {
            format!("({})", val.text)
        } else {
            val.text.clone()
        }
    };
    Val::new(
        format!("{} && {}", part(&a), part(&b)),
        prec::AND,
        a.fx.and(b.fx),
    )
}
