//! Places: the way down to a part of a variable.

use mosaic_ir::{Expr, Place, PlaceRoot, PlaceStep, TyId};

use super::Fun;
use super::args::Want;
use super::opened::Spot;
use super::value::{Fx, Own, Stops, Val, bit, member};
use crate::types::layout::Repr;
use crate::types::owners::{address, pointee};

/// A place whose indexes and keys were evaluated.
#[derive(Clone, Debug)]
pub(crate) struct Target<'p> {
    pub root: PlaceRoot,
    pub steps: Vec<Step<'p>>,
    pub ty: TyId,
    /// What the indexes do.
    pub fx: Fx,
}

#[derive(Clone, Debug)]
pub(crate) enum Step<'p> {
    Field(u32),
    Index(Val, &'p Expr),
    Key(Val, TyId),
}

impl<'p> Fun<'_, 'p> {
    /// Evaluates the indexes and keys of a place, and then other values. All of them can wait until the place is followed.
    pub(crate) fn target(
        &mut self,
        place: &'p Place,
        others: &[(&'p Expr, Want)],
    ) -> (Target<'p>, Vec<Val>) {
        let mut parts: Vec<(&'p Expr, Want)> = Vec::new();
        for step in &place.path {
            match step {
                PlaceStep::Index(e) | PlaceStep::Key(e) => parts.push((e, Want::Lent)),
                PlaceStep::Field(_) => {}
            }
        }
        let count = parts.len();
        parts.extend_from_slice(others);
        let mut vals = self.operands(&parts);
        let rest = vals.split_off(count);
        let mut vals = vals.into_iter();
        let mut fx = Fx::NONE;
        // What the steps before do when the place is followed, which has to come after all indexes.
        let mut before = Fx::NONE;
        let mut steps = Vec::new();
        for step in &place.path {
            steps.push(match step {
                PlaceStep::Field(i) => Step::Field(*i),
                PlaceStep::Index(e) | PlaceStep::Key(e) => {
                    let mut val = vals
                        .next()
                        .unwrap_or_else(|| Val::constant("0", Own::Plain));
                    if before.conflicts(val.fx) {
                        val = self.spill(val, e.ty);
                    }
                    fx = fx.and(val.fx);
                    if matches!(step, PlaceStep::Index(_)) {
                        if !self.cx.proofs.is_index_safe(e) {
                            before.stops = Stops::Any;
                        }
                        Step::Index(val, e)
                    } else {
                        Step::Key(val, e.ty)
                    }
                }
            });
        }
        let ty = self.end_ty(place);
        (
            Target {
                root: place.root,
                steps,
                ty,
                fx,
            },
            rest,
        )
    }

    /// The type of what is in a place: a list that lies in a struct has one of its own.
    pub(crate) fn end_ty(&mut self, place: &Place) -> TyId {
        let is_list = matches!(self.cx.layouts.get(place.ty).repr, Repr::List(_));
        if !is_list || place.path.is_empty() {
            return place.ty;
        }
        let mut ty = match place.root {
            PlaceRoot::Local(id) => self.locals[id].ty,
            PlaceRoot::Cell(_) => self.root(place.root).1,
        };
        for step in &place.path {
            ty = self.ty_behind(ty, step);
        }
        if self.cx.layouts.is_held(ty) {
            ty
        } else {
            place.ty
        }
    }

    /// Evaluates those indexes and keys of a place now that do something, or with `all` those that something else can change. Then the place can
    /// be followed several times, and is the same each time.
    pub(crate) fn settle_steps(&mut self, target: &mut Target<'p>, all: bool, waits: bool) {
        let mut fx = Fx::NONE;
        for step in &mut target.steps {
            let (val, ty) = match step {
                Step::Field(_) => continue,
                Step::Index(val, e) => (val, e.ty),
                Step::Key(val, ty) => (val, *ty),
            };
            if val.fx.is_active() || all && !val.is_fixed() {
                *val = self.spill_as(val.clone(), ty, waits);
            }
            fx = fx.and(val.fx);
        }
        target.fx = fx;
    }

    /// Where the way starts, its type, and what reading it does.
    pub(crate) fn root(&mut self, root: PlaceRoot) -> (String, TyId, Fx) {
        match root {
            PlaceRoot::Local(id) => {
                let var = self.var(id);
                (
                    var.place,
                    self.locals[id].ty,
                    Fx {
                        reads: bit(id),
                        ..Fx::NONE
                    },
                )
            }
            PlaceRoot::Cell(cell) => {
                let host = self.host;
                match host.cell(self, cell) {
                    Some((place, ty)) => (
                        place,
                        ty,
                        Fx {
                            sees: true,
                            ..Fx::NONE
                        },
                    ),
                    None => {
                        self.problem(self.span, "this needs a component");
                        ("0".into(), mosaic_ir::TypeTable::VOID, Fx::NONE)
                    }
                }
            }
        }
    }

    /// What changing the root of a place does.
    pub(crate) fn root_fx(root: PlaceRoot) -> Fx {
        match root {
            PlaceRoot::Local(id) => Fx {
                writes: bit(id),
                ..Fx::NONE
            },
            PlaceRoot::Cell(_) => Fx {
                changes: true,
                ..Fx::NONE
            },
        }
    }

    /// The type of what a step leads to.
    pub(super) fn ty_behind(&self, ty: TyId, step: &PlaceStep) -> TyId {
        match step {
            PlaceStep::Field(field) => self.field_ty(ty, *field),
            PlaceStep::Index(_) | PlaceStep::Key(_) => self.item_ty(ty),
        }
    }

    /// The type of a part.
    pub(crate) fn part_ty(&self, ty: TyId, step: &Step) -> TyId {
        match step {
            Step::Field(field) => self.field_ty(ty, *field),
            Step::Index(..) | Step::Key(..) => self.item_ty(ty),
        }
    }

    fn field_ty(&self, ty: TyId, field: u32) -> TyId {
        match &self.cx.layouts.get(ty).repr {
            Repr::Struct(id) => self.cx.layouts.field_ty(*id, field),
            Repr::Tuple(parts) => parts[field as usize],
            _ => ty,
        }
    }

    fn item_ty(&self, ty: TyId) -> TyId {
        match self.cx.layouts.get(ty).repr {
            Repr::List(of) | Repr::Map(_, of) | Repr::Fixed { item: of, .. } => of,
            _ => ty,
        }
    }

    /// Follows a place to its end, for reading (`changes` false) or for changing it. Lists on the way get a single owner when they are changed.
    /// Gives the place in C and what following it does.
    pub(crate) fn follow(&mut self, target: &Target<'p>, changes: bool) -> (String, Fx) {
        let (mut place, mut ty, mut fx) = self.root(target.root);
        for (i, step) in target.steps.iter().enumerate() {
            let next = self.part_ty(ty, step);
            match step {
                Step::Index(index, e)
                    if let Some((item, item_fx)) =
                        self.open_target(target.root, &target.steps[..i], index, e) =>
                {
                    place = item;
                    fx = fx.and(item_fx);
                }
                Step::Field(i) => place = member(&place, &self.member_name(ty, *i)),
                Step::Index(index, e) if self.cx.layouts.is_held(ty) => {
                    let at = (!self.cx.proofs.is_index_safe(e)).then(|| self.cx.at(e.span));
                    let (item, item_fx) = self.held_item(ty, &place, &index.text, at, e);
                    place = item;
                    fx = fx.and(item_fx);
                }
                Step::Index(index, e) => {
                    let name = self.cx.ty(&mut self.needs, ty).to_owned();
                    let is_safe = self.cx.proofs.is_index_safe(e);
                    let at = self.cx.at(e.span);
                    place = match (changes, is_safe) {
                        (true, true) => format!("{name}_own({})[{}]", address(&place), index.text),
                        (true, false) => pointee(&format!(
                            "{name}_change({}, {}, {at})",
                            address(&place),
                            index.text
                        )),
                        (false, true) => {
                            part_of_list(&arrow_base(&place), &format!("at[{}]", index.text))
                        }
                        (false, false) => {
                            pointee(&format!("{name}_at({place}, {}, {at})", index.text))
                        }
                    };
                    fx = fx.and(if is_safe {
                        Fx::RELIES
                    } else {
                        Fx {
                            stops: Stops::Any,
                            ..Fx::NONE
                        }
                    });
                }
                // The last step of an assignment, which is done with `put`.
                Step::Key(..) => {}
            }
            ty = next;
        }
        (place, fx)
    }

    /// An item of a list that a loop opened.
    fn open_target(
        &self,
        root: PlaceRoot,
        before: &[Step<'p>],
        index: &Val,
        e: &Expr,
    ) -> Option<(String, Fx)> {
        let fields = before.iter().map(|step| match step {
            Step::Field(field) => Some(*field),
            _ => None,
        });
        let fields = fields.collect::<Option<Vec<u32>>>()?;
        self.open_item(
            &Spot { root, fields },
            &index.text,
            (!self.cx.proofs.is_index_safe(e)).then(|| self.cx.at(e.span)),
            e,
        )
    }

    /// Notes that a local has a value that this body owns, after it was changed.
    pub(crate) fn changed(&mut self, root: PlaceRoot, target: &Target<'p>) {
        if let PlaceRoot::Cell(cell) = root {
            let is_field = |step: &&Step| matches!(step, Step::Field(_));
            let fields: Vec<u32> = (target.steps.iter().take_while(is_field))
                .filter_map(|step| match step {
                    Step::Field(field) => Some(*field),
                    _ => None,
                })
                .collect();
            if matches!(target.steps.get(fields.len()), Some(Step::Index(..)))
                && self.changed_open(&Spot { root, fields })
            {
                return;
            }
            let host = self.host;
            host.changed(
                self,
                cell,
                target.steps.first().and_then(|s| {
                    if let Step::Field(i) = s {
                        Some(*i)
                    } else {
                        None
                    }
                }),
            );
        }
    }

    /// The slot of a local, if it has one.
    pub(crate) fn slot_of(&self, root: PlaceRoot) -> Option<usize> {
        match root {
            PlaceRoot::Local(id) => self.vars[id].as_ref().and_then(|v| v.slot),
            PlaceRoot::Cell(_) => None,
        }
    }

    /// Whether a slot of a local is alive. A local that was given away gets a new value without ending the old one.
    pub(crate) fn is_live(&self, slot: usize) -> bool {
        self.slots[slot].is_live
    }
}

/// `head.count` or `at[index]` of a list. One that is written in the source has a type of its own in C, so it is read by its name: through the
/// pointer that others get, C's rules about types don't allow it.
pub(super) fn part_of_list(list: &str, part: &str) -> String {
    let name = list
        .strip_prefix("MOS_LIST_OF(")
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|rest| rest.split_once(", "))
        .map(|(_, name)| name)
        .filter(|name| name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()));
    match name {
        Some(name) => format!("{name}.{part}"),
        None => format!("{list}->{part}"),
    }
}

/// `(*x)` for `*x`, so that `->` can follow.
pub(super) fn arrow_base(place: &str) -> String {
    if place.starts_with('*') {
        format!("({place})")
    } else {
        place.to_owned()
    }
}
