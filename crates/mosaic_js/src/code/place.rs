//! Changes of variables, cells and their parts, by section 6 of the runtime's README.
//!
//! Positions and what is written are evaluated first, then ownership is taken along the path, then the change is made. Where nobody can notice
//! the difference, what is written stands in the change itself and not in a constant.

use mosaic_base::Span;
use mosaic_ir::entries::TAKE;
use mosaic_ir::{
    BinaryOp, CellId, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, PlaceStep, Stmt, Ty,
    TyId, intrinsics,
};

use super::expr::Held;
use super::ops::Operation;
use super::types::part;
use super::{Gen, Want};
use crate::js::tree::Prop;
use crate::js::walk::{Visit, read};
use crate::js::{self, Name, Var};

/// A step of a path with a position that has been evaluated.
enum Step {
    Field(u32),
    /// And whether it is known to exist.
    Index(js::Expr, bool),
    Key(js::Expr),
}

/// A place whose path has been followed as far as something is changed where it is.
pub(super) struct Spot {
    /// Can be assigned.
    pub(super) get: js::Expr,
    /// The same for the first time that it is read, when it may have to be checked.
    pub(super) checked: js::Expr,
    /// What its value has in `_own` if it may be changed.
    pub(super) owner: js::Expr,
    ty: TyId,
    /// The rest of the path: fields of structs that are replaced.
    fields: Vec<u32>,
    /// It is an entry of a map: the map and the key.
    entry: Option<(js::Expr, js::Expr, TyId)>,
}

impl<'p> Gen<'p> {
    fn root(&self, root: PlaceRoot) -> js::Expr {
        match root {
            PlaceRoot::Local(id) => self.body.locals[mosaic_base::Idx::index(id)].value.clone(),
            PlaceRoot::Cell(id) => self.cell_value(id),
        }
    }

    pub(super) fn root_type(&self, root: PlaceRoot) -> TyId {
        match root {
            PlaceRoot::Local(id) => self.body.decls[mosaic_base::Idx::index(id)].ty,
            PlaceRoot::Cell(id) => self.body.cells.ty(id),
        }
    }

    /// Tells that a cell has changed.
    fn changed(&mut self, root: PlaceRoot) {
        if let PlaceRoot::Cell(id) = root {
            self.mark_cell(id);
        }
    }

    /// The positions of a path, and the values after them, evaluated in this order.
    fn path(&mut self, place: &'p Place, more: &[(&'p Expr, Want)]) -> (Vec<Step>, Vec<js::Expr>) {
        let mut parts = Vec::with_capacity(place.path.len() + more.len());
        for step in &place.path {
            match step {
                PlaceStep::Field(_) => {}
                PlaceStep::Index(e) => parts.push((e, Want::Read)),
                PlaceStep::Key(e) => parts.push((e, Want::Store)),
            }
        }
        let count = parts.len();
        parts.extend_from_slice(more);
        let mut values = self.values(&parts);
        let after = values.split_off(count);
        let mut values = values.into_iter();
        let steps = place.path.iter().map(|step| match step {
            PlaceStep::Field(i) => Step::Field(*i),
            PlaceStep::Index(e) => {
                let is_safe = self
                    .facts
                    .proofs
                    .as_ref()
                    .is_some_and(|proofs| proofs.is_index_safe(e));
                Step::Index(values.next().expect("one for each"), is_safe)
            }
            PlaceStep::Key(_) => Step::Key(values.next().expect("one for each")),
        });
        (steps.collect(), after)
    }

    /// Puts values into constants that must not be evaluated after ownership was taken: those that could stop the program before a position
    /// does, that keep something, or that change it. The positions in front of one are evaluated before it. `reads` if what is there is
    /// read before it is changed.
    fn settle_values(
        &mut self,
        root: PlaceRoot,
        steps: &mut [Step],
        values: &mut [js::Expr],
        from: &[&'p Expr],
        reads: bool,
    ) {
        // Positions that are read first must not depend on the values: that one is in its list can be known because the program would have stopped
        // in a value.
        let last = steps.len().wrapping_sub(1);
        let is_checked = steps.iter().enumerate().any(|(i, step)| match step {
            Step::Index(_, is_safe) => !is_safe || reads || i != last,
            _ => false,
        });
        let var = super::pattern::var_of(&self.root(root));
        let may_wait = |g: &Self, value: &js::Expr, e: &'p Expr| {
            if g.is_stable(value) {
                return true;
            }
            let is_calm = if is_checked {
                g.is_quiet(value)
            } else {
                g.only_looks(e)
            };
            is_calm && (g.is_single(e.ty) || var.is_some_and(|var| !mentions(value, var)))
        };
        let last = (values.iter().zip(from)).rposition(|(value, e)| !may_wait(self, value, e));
        let holds = last.is_some();
        // Positions are used twice, except for one that is only written to.
        let uses = steps.len();
        for (i, step) in steps.iter_mut().enumerate() {
            if let Step::Index(value, is_safe) = step {
                let is_once = i + 1 == uses && *is_safe || self.is_stable(value);
                if !is_once || holds && !self.is_stable(value) {
                    let old = std::mem::replace(value, js::Expr::Undefined);
                    *value = self.stable("i", old);
                }
            } else if let Step::Key(value) = step
                && holds
            {
                let old = std::mem::replace(value, js::Expr::Undefined);
                *value = self.stable("k", old);
            }
        }
        for value in &mut values[..last.map_or(0, |last| last + 1)] {
            let old = std::mem::replace(value, js::Expr::Undefined);
            *value = self.stable("v", old);
        }
    }

    /// Whether evaluating something can neither stop the program nor do anything else.
    fn is_quiet(&self, e: &js::Expr) -> bool {
        match e {
            js::Expr::Var(_) => true,
            js::Expr::Member(of, name, false) => name.ours && self.is_quiet(of),
            js::Expr::Unary(_, a) => self.is_quiet(a),
            js::Expr::Binary(_, sides) | js::Expr::Index(sides, _) => {
                self.is_quiet(&sides.0) && self.is_quiet(&sides.1)
            }
            js::Expr::Cond(parts) => {
                self.is_quiet(&parts.0) && self.is_quiet(&parts.1) && self.is_quiet(&parts.2)
            }
            js::Expr::Array(parts) => parts.iter().all(|part| self.is_quiet(part)),
            js::Expr::Object(props) => props.iter().all(|prop| match prop {
                Prop::Named(_, value) => self.is_quiet(value),
                _ => false,
            }),
            js::Expr::Template(parts) => parts.1.iter().all(|part| self.is_quiet(part)),
            e => self.is_stable(e),
        }
    }

    /// Whether evaluating an expression changes nothing and hands nothing on to somebody who keeps it.
    fn only_looks(&self, e: &Expr) -> bool {
        let mut looks = true;
        mosaic_ir::visit::each_expr(e, &mut |e| {
            looks &= match &e.kind {
                ExprKind::Call(id, ..) => match &self.program.funcs[*id].body {
                    FuncBody::Intrinsic(name) => intrinsics::info(name.as_str()).pure,
                    _ => self.program.funcs[*id].is_pure,
                },
                ExprKind::CallMut(..)
                | ExprKind::CallValue(..)
                | ExprKind::CallService(..)
                | ExprKind::Emit(..)
                | ExprKind::Reload(_)
                | ExprKind::Spawn(_)
                | ExprKind::Await(_)
                | ExprKind::Background(..)
                | ExprKind::Closure(..) => false,
                _ => true,
            };
        });
        looks
    }

    /// Whether values of a type have no parts that could be changed where they are.
    fn is_single(&self, ty: TyId) -> bool {
        matches!(
            self.types.get(ty),
            Ty::Bool
                | Ty::Char
                | Ty::Str
                | Ty::Color
                | Ty::Int(_)
                | Ty::Float
                | Ty::Float32
                | Ty::Dim(_)
        )
    }

    /// Makes the value of a spot one that may be changed where it is, and gives a short name for it.
    pub(super) fn take(&mut self, spot: &Spot, is_root: bool) -> js::Expr {
        let name = match self.types.get(spot.ty) {
            Ty::List(_) | Ty::Tuple(_) => "ownList",
            Ty::Map(key, _) if self.types.is_simple_key(*key) => "ownMap",
            Ty::Set(item) if self.types.is_simple_key(*item) => "ownSet",
            // Those with texts for keys are maps too.
            Ty::Map(..) | Ty::Set(_) => "ownMap",
            _ => "ownStruct",
        };
        let args = vec![spot.checked.clone(), spot.owner.clone()];
        let owned = self.call(name, args, self.at);
        let set = js::Expr::assign(spot.get.clone(), owned);
        if is_root {
            self.out.push(js::Stmt {
                kind: js::tree::StmtKind::Expr(set),
                at: self.at,
            });
            spot.get.clone()
        } else {
            self.save("u", set)
        }
    }

    /// Follows a path and takes ownership of everything on the way to its last step.
    fn follow(&mut self, root: PlaceRoot, steps: Vec<Step>) -> Spot {
        let get = self.root(root);
        let mut spot = Spot {
            checked: get.clone(),
            get,
            owner: js::Expr::int(1),
            ty: self.root_type(root),
            fields: Vec::new(),
            entry: None,
        };
        for (i, step) in steps.into_iter().enumerate() {
            let is_replaced = !self.types.owns(spot.ty);
            if let Step::Field(field) = step
                && (is_replaced || !spot.fields.is_empty())
            {
                spot.fields.push(field);
                continue;
            }
            let around = self.take(&spot, i == 0);
            let ty = spot.ty;
            spot = match step {
                Step::Field(field) => {
                    let get = self.part(around.clone(), ty, field);
                    Spot {
                        checked: get.clone(),
                        get,
                        owner: around,
                        ty: part(self.program, ty, &PlaceStep::Field(field)),
                        fields: Vec::new(),
                        entry: None,
                    }
                }
                Step::Index(index, is_safe) => {
                    let Ty::List(item) = self.types.get(ty) else {
                        unreachable!("only lists have positions");
                    };
                    let get = around.clone().index(index.clone());
                    let checked = if is_safe {
                        get.clone()
                    } else {
                        self.call("item", vec![around.clone(), index], self.at)
                    };
                    Spot {
                        get,
                        checked,
                        owner: around,
                        ty: *item,
                        fields: Vec::new(),
                        entry: None,
                    }
                }
                Step::Key(key) => {
                    let Ty::Map(key_ty, value) = self.types.get(ty) else {
                        unreachable!("only maps have keys");
                    };
                    Spot {
                        get: js::Expr::Undefined,
                        checked: js::Expr::Undefined,
                        owner: around.clone(),
                        ty: *value,
                        fields: Vec::new(),
                        entry: Some((around, key, *key_ty)),
                    }
                }
            };
        }
        spot
    }

    /// The value at a spot, before it is changed.
    fn read_spot(&mut self, spot: &Spot) -> js::Expr {
        let mut value = spot.checked.clone();
        let mut ty = spot.ty;
        for field in &spot.fields {
            value = self.part(value, ty, *field);
            ty = part(self.program, ty, &PlaceStep::Field(*field));
        }
        value
    }

    /// Writes a value to a spot. `is_checked` if its position has been checked before.
    fn write_spot(&mut self, spot: Spot, value: js::Expr, is_checked: bool) {
        let set = if let Some((map, key, key_ty)) = spot.entry {
            if self.types.is_simple_key(key_ty) {
                js::Expr::method(map, "set", vec![key, value])
            } else {
                let text = self.key(key_ty);
                self.call("setBy", vec![map, text, key, value], Span::default())
            }
        } else if self.is_whole(spot.ty, &spot.fields) {
            // Nothing of the old value is read, which would check its position.
            let value = self.replaced(js::Expr::Undefined, spot.ty, &spot.fields, value);
            let to = match (spot.get, spot.checked) {
                // `xs[at(xs, i)] = value`
                (js::Expr::Index(parts, false), js::Expr::Call(_)) if !is_checked => {
                    let (list, index) = *parts;
                    let index = self.call("at", vec![list.clone(), index], self.at);
                    list.index(index)
                }
                (get, _) => get,
            };
            js::Expr::assign(to, value)
        } else {
            let old = if is_checked {
                spot.get.clone()
            } else {
                spot.checked
            };
            let new = self.replaced(old, spot.ty, &spot.fields, value);
            js::Expr::assign(spot.get, new)
        };
        self.out.push(js::Stmt {
            kind: js::tree::StmtKind::Expr(set),
            at: self.at,
        });
    }

    /// Whether a path leads to all that there is in a value: each struct on the way has only this field.
    fn is_whole(&self, ty: TyId, path: &[u32]) -> bool {
        let mut ty = ty;
        path.iter().all(|&field| {
            let count = match self.types.get(ty) {
                Ty::Struct(id, _) => self.program.structs[*id].fields.len(),
                Ty::Tuple(parts) => parts.len(),
                _ => return false,
            };
            ty = part(self.program, ty, &PlaceStep::Field(field));
            count == 1
        })
    }

    /// A struct or tuple like another one, with another value for one field.
    fn replaced(&mut self, old: js::Expr, ty: TyId, path: &[u32], value: js::Expr) -> js::Expr {
        let [field, rest @ ..] = path else {
            return value;
        };
        let count = match self.types.get(ty) {
            Ty::Struct(id, _) => self.program.structs[*id].fields.len(),
            Ty::Tuple(parts) => parts.len(),
            ty => unreachable!("{ty:?} has no fields"),
        };
        let is_tuple = matches!(self.types.get(ty), Ty::Tuple(_));
        let spreads = count > 4 && !is_tuple && !self.options.is_fast();
        let uses = if spreads {
            1 + usize::from(!rest.is_empty())
        } else {
            count - usize::from(rest.is_empty())
        };
        let is_simple = matches!(old, js::Expr::Var(_));
        let old = if uses > 1 && !is_simple {
            self.stable("r", old)
        } else {
            old
        };
        let part_ty = part(self.program, ty, &PlaceStep::Field(*field));
        let new = if rest.is_empty() {
            value
        } else {
            let inner = self.part(old.clone(), ty, *field);
            self.replaced(inner, part_ty, rest, value)
        };
        if spreads {
            let Ty::Struct(id, _) = self.types.get(ty) else {
                unreachable!("tuples are arrays");
            };
            let name = self.program.structs[*id].fields[*field as usize].name;
            let set = Prop::Named(Name::field(name.as_str()), new);
            return js::Expr::Object(vec![Prop::Spread(old), set]);
        }
        let mut new = Some(new);
        let values = (0..count as u32)
            .map(|i| {
                if i == *field {
                    new.take().expect("there is one")
                } else {
                    self.part(old.clone(), ty, i)
                }
            })
            .collect();
        self.struct_of(ty, values)
    }

    /// `place = value`
    pub(super) fn assign(&mut self, place: &'p Place, value: &'p Expr) {
        if place.path.is_empty() {
            let found = self.value(value, Want::Keep);
            if let Some(to) = self.growing_root(place.root) {
                self.assign_growing(to, found);
                return;
            }
            let root = self.root(place.root);
            if *self.types.get(value.ty) == Ty::Void {
                self.out.push(js::Stmt::expr(found));
                return;
            }
            self.out.push(js::Stmt {
                kind: js::tree::StmtKind::Expr(js::Expr::assign(root, found)),
                at: self.at,
            });
            self.changed(place.root);
            return;
        }
        // A variable that nobody reads any more gives what it has to the map, which may change it then.
        let is_given = self.facts.takes
            && matches!(place.path[..], [PlaceStep::Key(_)])
            && self.types.owns(value.ty)
            && matches!(value.kind, ExprKind::Local(id) if self.local_held(value, id) == Held::Moved);
        let want = if is_given { Want::Keep } else { Want::Store };
        let (mut steps, mut values) = self.path(place, &[(value, want)]);
        self.settle_values(place.root, &mut steps, &mut values, &[value], false);
        let spot = self.follow(place.root, steps);
        let mut value = values.pop().expect("the value");
        if is_given {
            let args = vec![value, spot.owner.clone()];
            value = self.call("keep", args, Span::default());
        }
        self.write_spot(spot, value, false);
        self.changed(place.root);
    }

    /// `place op= value`
    pub(super) fn assign_op(
        &mut self,
        stmt: &'p Stmt,
        op: BinaryOp,
        place: &'p Place,
        value: &'p Expr,
    ) {
        let operation = Operation {
            op,
            left: place.ty,
            right: value.ty,
            is_safe: self
                .facts
                .proofs
                .as_ref()
                .is_some_and(|proofs| proofs.is_update_safe(stmt)),
            a: None,
            b: self.facts.range(value),
            at: self.at,
        };
        let (mut steps, _) = self.path(place, &[]);
        for step in &mut steps {
            if let Step::Index(value, _) = step {
                let old = std::mem::replace(value, js::Expr::Undefined);
                *value = self.stable("i", old);
            }
        }
        let (stmts, second) = self.apart(|g| g.value(value, Want::Read));
        let changes = self.changes(value);
        let may_change = match place.root {
            PlaceRoot::Local(id) => changes.local(id),
            PlaceRoot::Cell(id) => changes.cell(id),
        };
        if stmts.is_empty() && (steps.is_empty() || self.only_looks(value))
            || steps.is_empty() && !may_change
        {
            self.out.extend(stmts);
            let spot = self.follow(place.root, steps);
            let mut spot = spot;
            if spot.fields.is_empty() || matches!(spot.checked, js::Expr::Var(_)) {
                let first = self.read_spot(&spot);
                let new = self.operate(&operation, first, second);
                self.write_spot(spot, new, true);
            } else {
                spot.checked = self.stable("r", spot.checked.clone());
                let first = self.read_spot(&spot);
                let new = self.operate(&operation, first, second);
                self.write_spot(spot, new, false);
            }
            self.changed(place.root);
            return;
        }
        // The old value comes before what changes it.
        let first = self.look(place.root, &steps);
        let first = self.stable("old", first);
        self.out.extend(stmts);
        let new = self.operate(&operation, first, second);
        let new = self.stable("v", new);
        let spot = self.follow(place.root, steps);
        self.write_spot(spot, new, false);
        self.changed(place.root);
    }

    /// Reads a place without taking ownership.
    fn look(&mut self, root: PlaceRoot, steps: &[Step]) -> js::Expr {
        let mut value = self.root(root);
        let mut ty = self.root_type(root);
        for step in steps {
            value = match step {
                Step::Field(field) => {
                    let found = self.part(value, ty, *field);
                    ty = part(self.program, ty, &PlaceStep::Field(*field));
                    found
                }
                Step::Index(index, is_safe) => {
                    let Ty::List(item) = self.types.get(ty) else {
                        unreachable!("only lists have positions");
                    };
                    ty = *item;
                    if *is_safe {
                        value.index(index.clone())
                    } else {
                        self.call("item", vec![value, index.clone()], self.at)
                    }
                }
                Step::Key(_) => unreachable!("a key is only assigned"),
            };
        }
        value
    }

    /// Calls a function that changes a place. Gives its result, and who has that.
    pub(super) fn call_mut(
        &mut self,
        e: &'p Expr,
        id: FuncId,
        place: &'p Place,
        args: &'p [Expr],
        is_used: bool,
    ) -> (js::Expr, Held) {
        let func = &self.program.funcs[id];
        let from: Vec<_> = args.iter().collect();
        if let FuncBody::Intrinsic(name) = &func.body {
            let name = intrinsics::normalized(name.as_str());
            let parts: Vec<_> = args.iter().map(|arg| (arg, Want::Store)).collect();
            let (mut steps, mut values) = self.path(place, &parts);
            if let Some(to) = self.growing_root(place.root) {
                self.push_growing(to, values.pop().expect("the item"));
                return (js::Expr::Undefined, Held::New);
            }
            self.settle_values(place.root, &mut steps, &mut values, &from, true);
            let is_root = steps.is_empty();
            let mut spot = self.follow(place.root, steps);
            // Fields around it are changed in place, as what is changed is a collection.
            assert!(
                spot.fields.is_empty(),
                "structs around a collection that changes"
            );
            spot.ty = place.ty;
            if self.types.is_bytes(place.ty) {
                let is_safe = self.facts.is_safe(e);
                let item = self.change_bytes(&name, spot, is_root, values, is_safe, is_used);
                self.changed(place.root);
                return (item, Held::Moved);
            }
            let container = self.take(&spot, is_root);
            self.changed(place.root);
            let is_safe = self.facts.is_safe(e);
            return self.change(&name, container, values, place.ty, is_safe, is_used);
        }
        // What the function gets besides must not change with the place.
        let mut around = self.facts.calls.changes(id);
        match place.root {
            PlaceRoot::Local(local) => {
                around.locals.insert(mosaic_base::Idx::index(local));
            }
            PlaceRoot::Cell(cell) => {
                around.cells.insert(mosaic_base::Idx::index(cell));
            }
        }
        let mut parts = Vec::with_capacity(args.len());
        for arg in args {
            let is_shared = self.types.owns(arg.ty) && self.is_from(arg, &around);
            let want = if is_shared { Want::Keep } else { Want::Read };
            parts.push((arg, want));
        }
        let outer = self.in_call.replace(around);
        let (mut steps, mut values) = self.path(place, &parts);
        self.in_call = outer;
        self.settle_values(place.root, &mut steps, &mut values, &from, true);
        let is_root = steps.is_empty();
        let spot = self.follow(place.root, steps);
        let owns = self.types.owns(place.ty);
        let is_watched = matches!(place.root, PlaceRoot::Cell(_))
            && (!func.needs.is_empty()
                || func.owner.is_some()
                || (args.iter()).any(|arg| matches!(self.types.get(arg.ty), Ty::Func { .. })));
        let mut this = self.read_spot(&spot);
        let is_checked = !matches!(this, js::Expr::Var(_));
        if owns && is_watched {
            this = self.call("share", vec![this], Span::default());
        } else if owns && !is_root {
            this = self.call("lend", vec![this, spot.owner.clone()], Span::default());
        }
        values.insert(0, this);
        let result = self.call_with(id, values, e.ty, self.at);
        let has_result = !matches!(self.types.get(func.ret), Ty::Void | Ty::Never);
        let (value, new) = if has_result {
            self.unpack(result)
        } else {
            (js::Expr::Undefined, result)
        };
        let new = if owns && !is_root {
            self.call("keep", vec![new, spot.owner.clone()], Span::default())
        } else {
            new
        };
        let is_checked = is_checked && spot.fields.is_empty();
        self.write_spot(spot, new, is_checked);
        self.changed(place.root);
        (value, Held::Moved)
    }

    /// Calls a function of the library that changes a collection, which may be changed where it is.
    fn change(
        &mut self,
        name: &str,
        of: js::Expr,
        args: Vec<js::Expr>,
        ty: TyId,
        is_safe: bool,
        is_used: bool,
    ) -> (js::Expr, Held) {
        let at = self.at;
        let mut args = args.into_iter();
        let mut next = || args.next().expect("every argument is there");
        let key_ty = match self.types.get(ty) {
            Ty::Map(key, _) | Ty::Set(key) => Some(*key),
            _ => None,
        };
        let is_simple = key_ty.is_none_or(|key| self.types.is_simple_key(key));
        let statement = |g: &mut Self, e| {
            g.out.push(js::Stmt {
                kind: js::tree::StmtKind::Expr(e),
                at,
            });
            (js::Expr::Undefined, Held::New)
        };
        match name {
            "list.push" => {
                let push = js::Expr::method(of, "push", vec![next()]);
                statement(self, push)
            }
            "list.insert" => {
                let args = vec![of, next(), next()];
                let insert = self.call("insert", args, at);
                statement(self, insert)
            }
            "list.remove" => {
                let index = next();
                let value = if is_safe {
                    let args = vec![index, js::Expr::int(1)];
                    let removed = js::Expr::method(of, "splice", args);
                    if is_used {
                        removed.index(js::Expr::int(0))
                    } else {
                        removed
                    }
                } else {
                    self.call("removeAt", vec![of, index], at)
                };
                (value, Held::Moved)
            }
            // Its entry stays, as it is written again before somebody reads it.
            TAKE => {
                let key = next();
                let value = if is_simple {
                    js::Expr::method(of.clone(), "get", vec![key])
                } else {
                    let text = self.key(key_ty.expect("maps have keys"));
                    let key = js::Expr::call(text, vec![key], Span::default());
                    let entry = js::Expr::method(of.clone(), "get", vec![key]);
                    js::Expr::Index(Box::new((entry, js::Expr::int(1))), true)
                };
                let Some(Ty::Map(_, item)) = Some(self.types.get(ty)) else {
                    unreachable!("only maps have entries");
                };
                if self.types.owns(*item) {
                    let args = vec![value, of];
                    (self.call("lend", args, Span::default()), Held::Moved)
                } else {
                    (value, Held::New)
                }
            }
            "map.remove" if is_simple && !is_used => {
                (js::Expr::method(of, "delete", vec![next()]), Held::New)
            }
            "map.remove" if is_simple => {
                (self.call("removeKey", vec![of, next()], at), Held::Moved)
            }
            "map.remove" => {
                let key = self.key(key_ty.expect("maps have keys"));
                (
                    self.call("removeBy", vec![of, key, next()], at),
                    Held::Moved,
                )
            }
            "set.insert" if is_simple && !is_used => {
                (js::Expr::method(of, "add", vec![next()]), Held::New)
            }
            "set.insert" if is_simple => (self.call("insertItem", vec![of, next()], at), Held::New),
            "set.insert" => {
                let key = self.key(key_ty.expect("sets have items"));
                (self.call("insertBy", vec![of, key, next()], at), Held::New)
            }
            "set.remove" if is_simple => (js::Expr::method(of, "delete", vec![next()]), Held::New),
            "set.remove" => {
                let key = self.key(key_ty.expect("sets have items"));
                let text = js::Expr::call(key, vec![next()], Span::default());
                (js::Expr::method(of, "delete", vec![text]), Held::New)
            }
            name => unreachable!("`{name}` changes nothing"),
        }
    }

    /// Tells that a cell has another value.
    fn mark_cell(&mut self, id: CellId) {
        if let Some((owner, bits)) = self.body.cells.bits(id) {
            let mark = self.call(
                "mark",
                vec![owner, js::Expr::Num(f64::from(bits))],
                Span::default(),
            );
            self.out.push(js::Stmt::expr(mark));
        }
    }
}

/// Whether an expression uses a variable.
pub(super) fn mentions(e: &js::Expr, var: Var) -> bool {
    struct Search(Var, bool);
    impl Visit for Search {
        fn expr(&mut self, e: &js::Expr) {
            self.1 |= *e == js::Expr::Var(self.0);
            read::expr(self, e);
        }
    }
    let mut search = Search(var, false);
    search.expr(e);
    search.1
}
