//! Places where blocks come and go: `if`, `match`, `for`, slots and `provide`, by section 4 of the runtime's README.

use mosaic_abi::PropId;
use mosaic_base::Span;
use mosaic_ir::{
    BlockId, CellId, Code, ContextId, ExprKind, Pattern, PatternVar, Provided, ServiceId, Ty, View,
    ViewArm,
};

use super::component::{Bound, Maker, Shape};
use super::html::{NodeRef, Part};
use crate::code::pattern::Subject;
use crate::code::{Gen, Want};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var};
use crate::runtime;

/// The number of no block.
const NOTHING: i64 = 9;

/// Where the blocks of a place go.
pub(super) struct Where {
    /// The node that follows. Without one they are everything in an element.
    at: Option<NodeRef>,
    parent: Option<NodeRef>,
    /// The element is a list that makes only what is near.
    is_lazy: bool,
}

impl<'p> Gen<'p> {
    /// Generates a place. `alone` is the element that it is everything in.
    pub(super) fn place(
        &mut self,
        view: &'p View,
        alone: Option<&NodeRef>,
        is_lazy: bool,
    ) -> Option<Part> {
        let place = Where {
            at: alone.is_none().then(NodeRef::default),
            parent: alone.cloned(),
            is_lazy: is_lazy && alone.is_some(),
        };
        if let Some(known) = self.view_waits(view) {
            self.when_known(&place, view, known);
            return place.at.map(Part::Spot);
        }
        match view {
            View::If {
                cond,
                then,
                or_else,
                ..
            } => self.if_place(&place, cond, *then, *or_else),
            View::Match { value, arms, .. } => self.match_place(&place, value, arms),
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                ..
            } => self.for_place(&place, iter, *range, pattern, key.as_ref(), *body),
            View::Slot { value, .. } => self.slot_place(&place, value),
            _ => unreachable!("everything else is no place"),
        }
        place.at.map(Part::Spot)
    }

    /// Declares something that is made here, after everything before it.
    pub(super) fn made(&mut self, name: &str, value: js::Expr) -> Var {
        if self.frame().is_loud() {
            let var = self.changing_var(name);
            self.make(Stmt::variable(var, None));
            self.when_new(vec![Stmt::expr(js::Expr::assign(var.into(), value))]);
            var
        } else {
            let var = self.var(name);
            self.make(Stmt::constant(var, value));
            var
        }
    }

    /// `const r = spot(…)`
    fn spot(
        &mut self,
        place: &Where,
        makes: js::Expr,
        is_owner: bool,
        uses: Option<u32>,
        key: Option<js::Expr>,
    ) -> Var {
        let is_owner = is_owner || self.is_ordered();
        let up = if is_owner {
            self.frame().is_owner = true;
            js::Expr::from(self.frame().owner)
        } else {
            js::Expr::int(0)
        };
        let mut node = |node: &Option<NodeRef>| match node {
            Some(node) => node.var(&mut self.script.vars).into(),
            None => js::Expr::Undefined,
        };
        let mut args = vec![up, node(&place.at), node(&place.parent), makes];
        if uses.is_some() || key.is_some() {
            // The bits of an update don't have the sign, so all of them are -1.
            args.push(js::Expr::int(uses.map_or(0, |uses| i64::from(uses as i32))));
        }
        args.extend(key);
        let made = self.call("spot", args, Span::default());
        self.made("r", made)
    }

    /// A value that is computed again only when one of these cells has changed, in a program where that matters or when it takes statements.
    fn kept(
        &mut self,
        stmts: Vec<Stmt>,
        value: js::Expr,
        bits: u32,
        all: u32,
        before: &mut Vec<Stmt>,
    ) -> js::Expr {
        if bits == all || bits == 0 {
            before.extend(stmts);
            return value;
        }
        if stmts.is_empty() && (!self.is_ordered() || self.is_stable(&value)) {
            return value;
        }
        let var = self.changing_var("v");
        self.make(Stmt::variable(var, None));
        let test = self.has_changed(bits);
        let mut then = stmts;
        then.push(Stmt::expr(js::Expr::assign(var.into(), value)));
        before.push(Stmt::new(Js::If(test, then, Vec::new())));
        var.into()
    }

    /// `if (d & bits) upTo(x, d), …`
    pub(super) fn up_to(&mut self, x: Var, before: &mut Vec<Stmt>) {
        if self.is_ordered() {
            self.uses(runtime::Part::ORDER);
            let d = self.changed_cells();
            let call = self.call("upTo", vec![x.into(), d], Span::default());
            before.push(Stmt::expr(call));
        }
    }

    fn if_place(&mut self, place: &Where, cond: &'p Code, then: BlockId, or_else: Option<BlockId>) {
        let comp = self.current_comp();
        let names = self.program.comps[comp].blocks[then].params.clone();
        let bits = self.bits_of(cond);
        let waits = self.waits_for_size(cond);
        // The value first: names in the blocks stand for what it finds.
        let (mut stmts, (test, values)) = self.apart(|g| {
            let test = g.seen(cond);
            let values: Vec<js::Expr> = names.iter().map(|id| g.body.cells.read(*id)).collect();
            (test, values)
        });
        let bound = self.bind_all(&names);
        let (yes, no) = self.knowing_size(waits.is_some(), |g| {
            let yes = g.block_maker(then, bound);
            (yes, or_else.map(|id| g.block_maker(id, Bound::default())))
        });
        let uses = yes.uses | no.as_ref().map_or(0, |no| no.uses);
        let is_owner = yes.is_owner || no.as_ref().is_some_and(|no| no.is_owner);
        let mut makes = vec![yes.func];
        makes.extend(no.map(|no| no.func));
        let nothing = self.while_waiting(waits.is_some(), &mut makes, 2);
        let r = self.spot(place, js::Expr::Array(makes), is_owner, None, None);
        let all = bits | uses;
        let mut before = Vec::new();
        self.up_to(r, &mut before);
        let which = match &test {
            js::Expr::Bool(yes) => js::Expr::int(i64::from(!yes)),
            test => js::Expr::cond(test.clone(), js::Expr::int(0), js::Expr::int(1)),
        };
        let which = match &waits {
            Some(known) => js::Expr::cond(known.clone(), which, js::Expr::int(nothing)),
            None => which,
        };
        let mut args = vec![r.into()];
        if names.is_empty() {
            let which = self.kept(stmts, which, bits, all, &mut before);
            args.push(which);
            let d = self.changed_cells();
            args.push(d);
        } else {
            let (w, v) = (self.changing_var("w"), self.changing_var("v"));
            self.make(Stmt::variable(w, None));
            self.make(Stmt::variable(v, None));
            let value = one_or_list(values);
            let set = |w: Var, x| Stmt::expr(js::Expr::assign(w.into(), x));
            let found = vec![set(w, js::Expr::int(0)), set(v, value)];
            stmts.push(Stmt::new(Js::If(
                test,
                found,
                vec![set(w, js::Expr::int(1))],
            )));
            if let Some(known) = waits {
                let nothing = vec![set(w, js::Expr::int(nothing))];
                stmts = vec![Stmt::new(Js::If(known, stmts, nothing))];
            }
            self.when_changed(bits, all, stmts, &mut before);
            let d = self.changed_cells();
            args.extend([w.into(), d, v.into()]);
        }
        let choose = self.call("choose", args, Span::default());
        before.push(Stmt::expr(choose));
        self.loud_piece(all, before);
    }

    /// The number of what a place shows until the size of the component is known: nothing, or a box if it is where the root will be.
    fn while_waiting(&mut self, waits: bool, makes: &mut Vec<js::Expr>, number: usize) -> i64 {
        if !waits || !self.frame().at_root {
            return NOTHING;
        }
        makes.resize(number, js::Expr::Undefined);
        let stand_in = self.stand_in();
        makes.push(stand_in);
        number as i64
    }

    /// Statements that are only needed when one of these cells has changed.
    fn when_changed(&mut self, bits: u32, all: u32, stmts: Vec<Stmt>, out: &mut Vec<Stmt>) {
        if bits == all {
            out.extend(stmts);
            return;
        }
        let test = if bits == 0 {
            self.is_new()
        } else {
            self.has_changed(bits)
        };
        out.push(Stmt::new(Js::If(test, stmts, Vec::new())));
    }

    /// Variables for the names that a block has for a value, or for the parts of a list.
    pub(super) fn bind_all(&mut self, names: &[CellId]) -> Bound {
        let comp = self.current_comp();
        let mut bound = Bound::default();
        for id in names {
            let cell = &self.program.comps[comp].cells[*id];
            let var = self.changing_var(cell.name.as_str());
            bound.vars.push(var);
            bound.types.push(cell.ty);
            bound.cells.push(vec![(*id, var.into())]);
        }
        if names.len() > 1 {
            bound.shape = Shape::List((0..names.len()).map(Some).collect());
        }
        bound
    }

    fn match_place(&mut self, place: &Where, value: &'p Code, arms: &'p [ViewArm]) {
        let comp = self.current_comp();
        let program = self.program;
        let mut guards = arms.iter().filter_map(|arm| arm.guard.as_ref());
        let waits = self
            .waits_for_size(value)
            .or_else(|| guards.find_map(|guard| self.waits_for_size(guard)));
        let mut bits = self.bits_of(value);
        let names: Vec<Vec<CellId>> = (arms.iter())
            .map(|arm| program.comps[comp].blocks[arm.body].params.clone())
            .collect();
        let binds = names.iter().any(|names| !names.is_empty());
        let (w, v) = (self.changing_var("w"), self.changing_var("v"));
        let set = |w: Var, x| Stmt::expr(js::Expr::assign(w.into(), x));
        let out = self.var("out");
        let has_guard = arms.iter().any(|arm| arm.guard.is_some());
        // Which arm it is, and what its names stand for.
        let ty = value.expr.ty;
        let (mut stmts, tests) = self.apart(|g| {
            let subject = g.with_code(Some(comp), value, |g| g.subject(&value.expr, false));
            let mut tests = Vec::with_capacity(arms.len());
            for (i, arm) in arms.iter().enumerate() {
                let (before, test) = g.apart(|g| g.test(&arm.pattern, &subject, ty));
                let values: Vec<js::Expr> =
                    names[i].iter().map(|id| g.body.cells.read(*id)).collect();
                let mut then = vec![set(w, js::Expr::int(i as i64))];
                if !values.is_empty() {
                    then.push(set(v, one_or_list(values)));
                }
                if has_guard {
                    then.push(Stmt::new(Js::Break(Some(out))));
                }
                if let Some(guard) = &arm.guard {
                    let (mut before, test) = g.apart(|g| g.seen(guard));
                    before.push(Stmt::new(Js::If(test, then, Vec::new())));
                    then = before;
                }
                tests.push((before, test, then));
            }
            tests
        });
        for arm in arms {
            bits |= arm.guard.as_ref().map_or(0, |guard| self.bits_of(guard));
        }
        let mut rest = if has_guard {
            Vec::new()
        } else {
            vec![set(w, js::Expr::int(-1))]
        };
        for (before, test, then) in tests.into_iter().rev() {
            let one = match test {
                Some(test) if has_guard => vec![Stmt::new(Js::If(test, then, Vec::new()))],
                Some(test) => vec![Stmt::new(Js::If(test, then, std::mem::take(&mut rest)))],
                None if has_guard => then,
                None => {
                    rest.clear();
                    then
                }
            };
            let mut all = before;
            all.extend(one);
            all.append(&mut rest);
            rest = all;
        }
        if has_guard {
            stmts.push(set(w, js::Expr::int(-1)));
            stmts.push(Stmt::new(Js::Label(
                out,
                Box::new(Stmt::new(Js::Block(rest))),
            )));
        } else {
            stmts.extend(rest);
        }
        let mut makes = Vec::with_capacity(arms.len());
        let (mut uses, mut is_owner) = (0, false);
        for (arm, names) in arms.iter().zip(&names) {
            let bound = self.bind_all(names);
            let made = self.block_maker(arm.body, bound);
            uses |= made.uses;
            is_owner |= made.is_owner;
            makes.push(made.func);
        }
        let nothing = self.while_waiting(waits.is_some(), &mut makes, arms.len());
        if let Some(known) = waits {
            let nothing = vec![set(w, js::Expr::int(nothing))];
            stmts = vec![Stmt::new(Js::If(known, stmts, nothing))];
        }
        let r = self.spot(place, js::Expr::Array(makes), is_owner, None, None);
        let all = bits | uses;
        self.make(Stmt::variable(w, None));
        if binds {
            self.make(Stmt::variable(v, None));
        }
        let mut before = Vec::new();
        self.up_to(r, &mut before);
        self.when_changed(bits, all, stmts, &mut before);
        let d = self.changed_cells();
        let mut args = vec![r.into(), w.into(), d];
        if binds {
            args.push(v.into());
        }
        let choose = self.call("choose", args, Span::default());
        before.push(Stmt::expr(choose));
        self.loud_piece(all, before);
    }

    fn for_place(
        &mut self,
        place: &Where,
        iter: &'p Code,
        range: Option<bool>,
        pattern: &'p Pattern,
        key: Option<&'p Code>,
        body: BlockId,
    ) {
        let comp = self.current_comp();
        let bits = self.bits_of(iter);
        let waits = self
            .waits_for_size(iter)
            .or_else(|| key.and_then(|key| self.waits_for_size(key)));
        let (item_ty, is_map) = self.item_type(iter.expr.ty, range.is_some());
        let (stmts, items) = self.apart(|g| match range {
            Some(is_exclusive) => g.range(iter, is_exclusive),
            None => {
                let list = g.seen(iter);
                g.items_of(list, iter.expr.ty)
            }
        });
        let items = match &waits {
            Some(known) => js::Expr::cond(known.clone(), items, js::Expr::Array(Vec::new())),
            None => items,
        };
        // What can change the key of an item that stays the same.
        let key_bits = key.map_or(0, |key| self.bits_of(key));
        // A function that gives the key of an item.
        let key = key.map(|key| {
            let item = self.var("item");
            let (mut stmts, value) = self.apart(|g| {
                let test = g.test(pattern, &Subject::One(item.into()), item_ty);
                debug_assert!(test.is_none(), "every item has a place");
                let value = g.code(Some(comp), key, Want::Read);
                let is_simple = g.types.is_simple_key(key.expr.ty);
                if is_simple {
                    value
                } else {
                    let f = g.key(key.expr.ty);
                    js::Expr::call(f, vec![value], Span::default())
                }
            });
            stmts.push(Stmt::new(Js::Return(Some(value))));
            js::Expr::from(js::Func::arrow(vec![item], stmts))
        });
        let in_place = if is_map || !self.types.owns(item_ty) {
            0
        } else {
            bits
        };
        let bound = self.bind_item(pattern, item_ty, in_place);
        let made = self.knowing_size(waits.is_some(), |g| g.block_maker(body, bound));
        let Maker {
            func,
            uses,
            is_owner,
        } = made;
        let has_key = key.is_some();
        let r = self.spot(place, func, is_owner, Some(uses | in_place), key);
        self.note_items(r, body);
        let all = bits | uses | key_bits;
        let mut before = Vec::new();
        self.up_to(r, &mut before);
        let items = self.kept(stmts, items, bits, all, &mut before);
        let name = match (place.is_lazy, has_key) {
            (true, _) => "eachLazy",
            (_, true) => "eachKeyed",
            _ => "each",
        };
        let d = self.changed_cells();
        let each = if key_bits == 0 {
            self.call(name, vec![r.into(), items, d], iter.expr.span)
        } else {
            let each = self.of_runtime(name);
            self.call(
                "eachVarying",
                vec![r.into(), each, items, d],
                iter.expr.span,
            )
        };
        before.push(Stmt::expr(each));
        self.loud_piece(all, before);
    }

    /// The type of the items, and whether each is made anew, as pairs of a map are.
    fn item_type(&self, ty: mosaic_ir::TyId, is_range: bool) -> (mosaic_ir::TyId, bool) {
        match self.types.get(ty) {
            Ty::Tuple(ends) if is_range => (ends[0], false),
            Ty::List(item) | Ty::Set(item) => (*item, false),
            Ty::Map(..) => (ty, true),
            Ty::Str => (mosaic_ir::TypeTable::CHAR, false),
            other => unreachable!("{other:?} has no items"),
        }
    }

    /// The numbers from the first to the last as a list.
    fn range(&mut self, iter: &'p Code, is_exclusive: bool) -> js::Expr {
        let comp = self.current_comp();
        self.with_code(Some(comp), iter, |g| {
            let parts = match &iter.expr.kind {
                ExprKind::Tuple(parts) => {
                    let parts: Vec<_> = parts.iter().map(|part| (part, Want::Read)).collect();
                    g.values(&parts)
                }
                _ => {
                    let both = g.value(&iter.expr, Want::Read);
                    let both = g.stable("ends", both);
                    (0..2)
                        .map(|i| both.clone().index(js::Expr::int(i)))
                        .collect()
                }
            };
            let [first, last] = <[_; 2]>::try_from(parts).expect("two ends");
            let first = g.stable("first", first);
            let is_zero = matches!(first, js::Expr::Num(x) if x == 0.0);
            let mut count = match is_zero {
                true => last,
                false => js::Expr::binary(Binary::Sub, last, first.clone()),
            };
            // The length and the positions are numbers in any case.
            let is_big = match g.types.get(iter.expr.ty) {
                Ty::Tuple(ends) => g.types.is_big(ends[0]),
                _ => false,
            };
            if is_big {
                count = js::Expr::call(js::Expr::global("Number"), vec![count], Span::default());
            }
            if !is_exclusive {
                count = js::Expr::binary(Binary::Add, count, js::Expr::int(1));
            }
            let max = js::Expr::method(
                js::Expr::global("Math"),
                "max",
                vec![count, js::Expr::int(0)],
            );
            let of = js::Expr::Object(vec![js::tree::Prop::Named(js::Name::new("length"), max)]);
            let (x, i) = (g.var("_"), g.var("i"));
            let value = match is_zero {
                true => i.into(),
                false if is_big => {
                    js::Expr::binary(Binary::Add, first, super::super::ops::big(i.into()))
                }
                false => js::Expr::binary(Binary::Add, first, i.into()),
            };
            let f = js::Func::giving(vec![x, i], value);
            js::Expr::method(js::Expr::global("Array"), "from", vec![of, f.into()])
        })
    }

    /// The items of a collection as a list.
    fn items_of(&mut self, list: js::Expr, ty: mosaic_ir::TyId) -> js::Expr {
        let spread = |of| js::Expr::Array(vec![js::Expr::Spread(Box::new(of))]);
        match self.types.get(ty) {
            Ty::Map(key, _) if self.types.is_simple_key(*key) => spread(list),
            Ty::Map(..) => spread(js::Expr::method(list, "values", Vec::new())),
            Ty::Set(item) if self.types.is_simple_key(*item) => spread(list),
            Ty::Set(_) => spread(js::Expr::method(list, "values", Vec::new())),
            Ty::Str => {
                let c = self.var("c");
                let code = js::Expr::method(c.into(), "codePointAt", Vec::new());
                let f = js::Func::giving(vec![c], code);
                js::Expr::method(js::Expr::global("Array"), "from", vec![list, f.into()])
            }
            // Whoever goes through them asks for new lists, which `map` of bytes doesn't give.
            _ if self.types.is_bytes(ty) => spread(list),
            _ => list,
        }
    }

    /// The names of a loop.
    fn bind_item(&mut self, pattern: &'p Pattern, ty: mosaic_ir::TyId, in_place: u32) -> Bound {
        let comp = self.current_comp();
        let name = |g: &Self, id: CellId| g.program.comps[comp].cells[id].name.as_str();
        let mut bound = Bound {
            in_place,
            ..Bound::default()
        };
        // Each part of a pair is compared by itself, because the pair is a new one each time.
        if let Pattern::Tuple(parts) = pattern
            && parts
                .iter()
                .all(|part| matches!(part, Pattern::Any | Pattern::Bind(PatternVar::Cell(_))))
        {
            let mut shape = Vec::with_capacity(parts.len());
            for part in parts {
                let Pattern::Bind(PatternVar::Cell(id)) = part else {
                    shape.push(None);
                    continue;
                };
                let var = self.changing_var(name(self, *id));
                shape.push(Some(bound.vars.len()));
                bound.vars.push(var);
                bound.types.push(self.program.comps[comp].cells[*id].ty);
                bound.cells.push(vec![(*id, var.into())]);
            }
            if !bound.vars.is_empty() {
                bound.shape = Shape::List(shape);
            }
            return bound;
        }
        let mut found = Vec::new();
        cells_of(pattern, &mut found);
        if found.is_empty() {
            return bound;
        }
        let var = match pattern {
            Pattern::Bind(PatternVar::Cell(id)) => self.changing_var(name(self, *id)),
            _ => self.changing_var("item"),
        };
        let test = self.test(pattern, &Subject::One(var.into()), ty);
        debug_assert!(test.is_none(), "every item has a place");
        let parts = found.iter().map(|id| (*id, self.body.cells.read(*id)));
        bound.cells.push(parts.collect());
        bound.vars.push(var);
        bound.types.push(ty);
        bound
    }

    /// A view that is a value.
    fn slot_place(&mut self, place: &Where, value: &'p Code) {
        let bits = self.bits_of(value);
        let (stmts, view) = self.apart(|g| g.seen(value));
        self.frame().is_owner = true;
        let r = self.spot(place, js::Expr::Undefined, true, None, None);
        let mut before = Vec::new();
        self.up_to(r, &mut before);
        before.extend(stmts);
        let d = self.changed_cells();
        self.uses(runtime::Part::SLOT);
        let show = self.call("show", vec![r.into(), view, d], value.expr.span);
        before.push(Stmt::expr(show));
        self.loud_piece(bits, before);
    }

    // `provide`

    /// `provide level = value { … }`: gives the owner of what is around it.
    pub(super) fn provide_context(&mut self, context: ContextId, value: &'p Code) -> Var {
        let outer = self.new_owner();
        let bits = self.bits_of(value);
        let owner = self.frame().owner;
        let name = js::Expr::Str(self.context_name(context).text);
        let comp = self.current_comp();
        let (stmts, value) = self.apart(|g| g.code(Some(comp), value, Want::Keep));
        if bits == 0 {
            let provide = self.call("provide", vec![owner.into(), name, value], Span::default());
            let mut all = stmts;
            all.push(Stmt::expr(provide));
            self.when_new(all);
            return outer;
        }
        let holder = self.changing_var("holder");
        self.make(Stmt::variable(holder, None));
        let mut before = Vec::new();
        self.up_to(owner, &mut before);
        before.extend(stmts);
        let value = self.var_of(value, &mut before);
        let provide = self.call(
            "provide",
            vec![owner.into(), name, value.clone()],
            Span::default(),
        );
        let first = js::Expr::assign(holder.into(), provide);
        let next = self.call("setContext", vec![holder.into(), value], Span::default());
        let test = self.is_new();
        before.push(Stmt::new(Js::If(
            test,
            vec![Stmt::expr(first)],
            vec![Stmt::expr(next)],
        )));
        self.loud_piece(bits, before);
        outer
    }

    /// The value in a variable, if it isn't in one.
    fn var_of(&mut self, value: js::Expr, before: &mut Vec<Stmt>) -> js::Expr {
        if matches!(value, js::Expr::Var(_)) {
            return value;
        }
        let var = self.var("v");
        before.push(Stmt::constant(var, value));
        var.into()
    }

    /// `provide bank = TestBank() { … }`
    pub(super) fn provide_service(&mut self, service: ServiceId, value: &'p Provided) -> Var {
        let outer = self.new_owner();
        let owner = self.frame().owner;
        let facts = self.view_facts();
        let moving = (self.program.comps[value.comp].props.iter())
            .filter(|prop| facts.moving.contains(&(value.comp, prop.cell)));
        let changes: Vec<(usize, u32, &'p Code)> = (moving.enumerate())
            .filter_map(|(i, prop)| {
                let (_, code) = value.props.iter().find(|(cell, _)| *cell == prop.cell)?;
                let bits = self.bits_of(code);
                (bits != 0).then_some((i, bits, code))
            })
            .collect();
        let made = (!changes.is_empty()).then(|| self.changing_var("made"));
        if let Some(made) = made {
            self.make(Stmt::variable(made, None));
        }
        let (stmts, make) = self.apart(|g| g.provided_service(value, made));
        let name = self.service_name(service);
        let makes = js::Expr::Object(vec![js::tree::Prop::Named(name, make)]);
        let serve = self.call("serve", vec![owner.into(), makes], Span::default());
        let mut all = stmts;
        all.push(Stmt::expr(serve));
        self.when_new(all);
        let comp = self.current_comp();
        for (i, bits, code) in changes {
            // As long as nobody needs the service, nothing is computed for it.
            let made: js::Expr = made.expect("it can change").into();
            let mut all = Vec::new();
            self.up_to(owner, &mut all);
            let (mut stmts, new) = self.apart(|g| g.code(Some(comp), code, Want::Keep));
            let set = Self::member(made.clone(), "_p").index(js::Expr::int(i as i64));
            stmts.push(Stmt::expr(js::Expr::call(set, vec![new], Span::default())));
            all.push(Stmt::new(Js::If(made, stmts, Vec::new())));
            self.loud_piece(bits, all);
        }
        outer
    }

    /// A function that makes the implementation of a service: `up => TestBank(up, …)`. It also puts it into the variable `made`.
    pub(super) fn provided_service(&mut self, value: &'p Provided, made: Option<Var>) -> js::Expr {
        if value.props.is_empty() {
            return self.default_maker(value.comp);
        }
        let comp = self.body.cells.comp();
        let up = self.var("up");
        // Nobody may ever need the service, so its values are asked for when it is made. They see what is around the `provide`.
        let (mut stmts, instance) = self.apart(|g| {
            let mut values = Vec::with_capacity(value.props.len());
            for (cell, code) in &value.props {
                let found = g.code(comp, code, Want::Keep);
                values.push((*cell, g.stable("value", found)));
            }
            let outer = g.body.owner.replace(up.into());
            let instance = g.instance_with(value.comp, &mut values);
            g.body.owner = outer;
            match made {
                Some(made) => js::Expr::assign(made.into(), instance),
                None => instance,
            }
        });
        stmts.push(Stmt::new(Js::Return(Some(instance))));
        js::Func::arrow(vec![up], stmts).into()
    }

    /// Puts what follows under an owner of its own. Gives the one until now.
    pub(super) fn new_owner(&mut self) -> Var {
        self.frame().is_owner = true;
        let outer = self.frame().owner;
        let made = self.call("child", vec![outer.into()], Span::default());
        let is_late = self.frame().is_loud();
        let p = self.made("p", made);
        self.frame().late_owners.extend(is_late.then_some(p));
        self.frame().owner = p;
        outer
    }

    /// Whether a value needs the size of the instance, which nobody knows at first. Gives what tells whether it is known.
    pub(in crate::code) fn waits_for_size(&self, code: &Code) -> Option<js::Expr> {
        let known = self.body.cells.size()?.known;
        let is_known = (self.views.frames.last()).is_some_and(|frame| frame.knows_size);
        (code.needs_size && !is_known).then(|| known.into())
    }

    /// The same for a view that isn't a place, or whose place can't tell what stands in for it.
    pub(super) fn view_waits(&mut self, view: &View) -> Option<js::Expr> {
        match view {
            View::Comp(usage) => usage
                .props
                .iter()
                .find_map(|(_, code)| self.waits_for_size(code)),
            View::ProvideContext { value, .. } | View::Slot { value, .. } => {
                self.waits_for_size(value)
            }
            View::ProvideService { value, .. } => value
                .props
                .iter()
                .find_map(|(_, code)| self.waits_for_size(code)),
            View::For { iter, key, .. } if self.frame().at_root => self
                .waits_for_size(iter)
                .or_else(|| key.as_ref().and_then(|key| self.waits_for_size(key))),
            _ => None,
        }
    }

    /// A view that is only made when the size of the component is known.
    fn when_known(&mut self, place: &Where, view: &'p View, known: js::Expr) {
        let bits = self.body.cells.size().map_or(0, |size| size.bits);
        let block = self.frame().block;
        let made = self.knowing_size(true, |g| {
            g.maker_of(block, Bound::default(), |g, b| {
                let parts = g.views_in(std::slice::from_ref(view), None, true);
                g.finish_parts(b, parts)
            })
        });
        let mut makes = vec![made.func];
        let nothing = self.while_waiting(true, &mut makes, 1);
        let r = self.spot(place, js::Expr::Array(makes), made.is_owner, None, None);
        let mut before = Vec::new();
        self.up_to(r, &mut before);
        let which = js::Expr::cond(known, js::Expr::int(0), js::Expr::int(nothing));
        let args = vec![r.into(), which, self.changed_cells()];
        before.push(Stmt::expr(self.call("choose", args, Span::default())));
        self.loud_piece(bits | made.uses, before);
    }

    /// Generates something in the current frame, which exists only when the size is known, if `is_so`.
    fn knowing_size<T>(&mut self, is_so: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.frame().knows_size;
        self.frame().knows_size |= is_so;
        let result = f(self);
        self.frame().knows_size = outer;
        result
    }
}

/// `x`, or `[x, y]` for several.
fn one_or_list(mut values: Vec<js::Expr>) -> js::Expr {
    if values.len() == 1 {
        return values.pop().expect("one");
    }
    js::Expr::Array(values)
}

/// The cells that a pattern binds.
pub(super) fn cells_of(pattern: &Pattern, out: &mut Vec<CellId>) {
    match pattern {
        Pattern::Bind(PatternVar::Cell(id)) => out.push(*id),
        Pattern::Some(inner) => cells_of(inner, out),
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
            parts.iter().for_each(|part| cells_of(part, out));
        }
        Pattern::Or(parts) => parts.iter().take(1).for_each(|part| cells_of(part, out)),
        _ => {}
    }
}

/// Whether a node is a list that makes only what is near.
pub(super) fn is_lazy(style: &mosaic_ir::style::Style) -> bool {
    super::element::constant(style, PropId::Lazy).and_then(super::element::boolean) == Some(true)
}
