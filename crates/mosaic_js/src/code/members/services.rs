//! Services: their instances, and who gives which.

use mosaic_base::Span;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::{CellId, CellKind, CompId, CompKind, Expr, FuncId, ServiceId};

use super::{is_cheap, reads_cells};
use crate::code::calls::own_bits;
use crate::code::view::take_bit;
use crate::code::{Gen, Todo, Want, short_name};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var};

impl<'p> Gen<'p> {
    /// The function that makes a service: `(up, …properties) => instance`.
    pub(in crate::code) fn service_maker(&mut self, comp: CompId) -> Var {
        if let Some(var) = self.makers.get(&comp) {
            return *var;
        }
        let var = self.var(self.program.comps[comp].name.as_str());
        self.makers.insert(comp, var);
        self.todo.push_back(Todo::Service(comp));
        var
    }

    pub(in crate::code) fn service(&mut self, comp: CompId) -> js::Func {
        let program = self.program;
        let of = &program.comps[comp];
        assert!(matches!(of.kind, CompKind::Service), "only services");
        // What is used from outside.
        let (mut funcs, mut cells) = (Vec::new(), Vec::new());
        let mut is_followed = false;
        if let Some(of) = &of.implements {
            let service = of.service;
            is_followed = self.services.is_followed(service);
            let called = |i| self.members.called.contains(&(service, i));
            let read = |i| self.members.read.contains(&(service, i));
            funcs.extend(
                (0..)
                    .zip(&of.methods)
                    .filter(|(i, _)| called(*i))
                    .map(|(_, id)| *id),
            );
            cells.extend(
                (0..)
                    .zip(&of.cells)
                    .filter(|(i, _)| read(*i))
                    .map(|(_, id)| *id),
            );
        }
        for (id, func) in program.funcs.iter_enumerated() {
            let is_own = func.owner.is_some_and(|(owner, _)| owner == comp);
            if is_own && self.members.held_funcs.contains(&id) && !funcs.contains(&id) {
                funcs.push(id);
            }
        }
        for id in of.cells.indices() {
            if self.members.held_cells.contains(&(comp, id)) && !cells.contains(&id) {
                cells.push(id);
            }
        }
        self.instance(comp, &funcs, &cells, is_followed)
    }

    /// A function `(up, …properties) => instance` for a component without its views and the cells that views have. `funcs` and `cells` are what others
    /// use of it, as `o.$name(…)`.
    /// `is_followed` if somebody wants to know about its changes.
    pub fn instance(
        &mut self,
        comp: CompId,
        funcs: &[FuncId],
        cells: &[CellId],
        is_followed: bool,
    ) -> js::Func {
        let program = self.program;
        let of = &program.comps[comp];
        let up = self.var("up");
        let o = self.var("o");
        let outer = self.open(comp, o);
        let made = self.new_instance(comp, up);
        self.out.push(Stmt::constant(o, made));
        let mut own = of.cells.iter().filter(|cell| cell.block.is_none());
        let facts = self.view_facts();
        let is_moving = |prop: &mosaic_ir::Prop| facts.moving.contains(&(comp, prop.cell));
        let moving: Vec<bool> = of.props.iter().map(is_moving).collect();
        // Changes matter where somebody follows them, and for what the instance computes itself.
        let notices = is_followed
            || !of.watches.is_empty()
            || moving.contains(&true)
            || self.history_of(comp).is_some()
            || own.any(|cell| match &cell.kind {
                CellKind::Async { .. } => true,
                CellKind::Computed(code) => !is_cheap(&code.expr, 12),
                _ => false,
            });
        let mut next_bit = 1;
        if notices {
            for (id, bits) in of.cells.indices().zip(own_bits(of)) {
                self.body.cells.set_bits(id, bits);
                if bits >= next_bit {
                    next_bit = bits;
                    take_bit(&mut next_bit);
                }
            }
        }
        let mut params = vec![up];
        for prop in &of.props {
            let cell = &of.cells[prop.cell];
            let var = self.changing_var(cell.name.as_str());
            params.push(var);
            self.body.cells.bind(prop.cell, var.into());
            if let Some(default) = &prop.default
                && reads_cells(default)
            {
                let (mut stmts, value) = self.apart(|g| g.code(Some(comp), default, Want::Keep));
                stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
                let is_missing = js::Expr::binary(Binary::Eq, var.into(), js::Expr::Null);
                self.out
                    .push(Stmt::new(Js::If(is_missing, stmts, Vec::new())));
            }
        }
        if notices {
            self.follow_services(comp, &mut next_bit);
        } else {
            for service in &of.consumes {
                if self.services.is_noticed(*service) {
                    self.follow_service(comp, *service, 0, 0);
                }
            }
        }
        self.declare_sight(comp);
        self.declare_cells(comp);
        if (of.cells.iter()).any(|cell| matches!(cell.kind, CellKind::Async { .. })) {
            let start = self.call("startLoads", vec![o.into()], Span::default());
            self.out.push(Stmt::expr(start));
        }
        let expose = |g: &mut Self, name: &str, value: js::Expr| {
            let member = js::Expr::from(o).named(Name::field(name));
            let set = js::Expr::assign(member, value);
            g.out.push(Stmt::expr(set));
        };
        for id in cells {
            let read = js::Func::giving(Vec::new(), self.body.cells.read(*id));
            expose(self, of.cells[*id].name.as_str(), read.into());
        }
        for id in funcs {
            let var = self.member_func(*id).expect("a function of the instance");
            self.declare_functions();
            let name = short_name(program.funcs[*id].name.as_str());
            expose(self, name, var.into());
        }
        self.declare_effects(comp);
        self.hear_of_journeys(comp);
        self.follow_history(comp);
        self.declare_functions();
        if moving.contains(&true) {
            self.declare_setters(comp, o, &params[1..], &moving);
        }
        self.out.push(Stmt::new(Js::Return(Some(o.into()))));
        let stmts = self.close(outer);
        js::Func::arrow(params, stmts)
    }

    /// `o._p = [new => changed(o, …), …]`, with a function for each property that a `provide` in a view can change, in their order.
    fn declare_setters(&mut self, comp: CompId, o: Var, params: &[Var], moving: &[bool]) {
        let of = &self.program.comps[comp];
        let mut setters = Vec::new();
        for ((prop, var), _) in (of.props.iter().zip(params).zip(moving)).filter(|(_, is)| **is) {
            let cell = &of.cells[prop.cell];
            let new = self.var(cell.name.as_str());
            let set = js::Expr::assign((*var).into(), new.into());
            let is_other = match self.same(cell.ty) {
                Some(same) => {
                    js::Expr::call(same, vec![(*var).into(), set], Span::default()).negated()
                }
                None => js::Expr::binary(Binary::Ne, (*var).into(), set),
            };
            let bits = self.body.cells.bits(prop.cell).map_or(0, |(_, bits)| bits);
            let args = vec![o.into(), js::Expr::int(bits.into())];
            let tell = Stmt::expr(self.call("changed", args, Span::default()));
            let body = vec![Stmt::new(Js::If(is_other, vec![tell], Vec::new()))];
            setters.push(js::Func::arrow(vec![new], body).into());
        }
        let all = js::Expr::assign(Self::member(o, "_p"), js::Expr::Array(setters));
        self.out.push(Stmt::expr(all));
    }

    /// Lets the service that knows the time zone hear when it is another one. What else is called from outside, `router.push`, links call themselves.
    fn hear_of_journeys(&mut self, comp: CompId) {
        let program = self.program;
        let Some((service, method)) = FromOutside::Travelled.find(program) else {
            return;
        };
        let of = program.comps[comp].implements.as_ref();
        let Some(of) = of.filter(|of| of.service == service) else {
            return;
        };
        let func = self.member_func(of.methods[method as usize]);
        let func = func.expect("a function of the instance").into();
        self.declare_functions();
        let hear = self.call("followClocks", vec![func], Span::default());
        self.out.push(Stmt::expr(hear));
    }

    /// The places that were visited, if this is the router of a page. The browser has the same list, and the first place is that of the page.
    /// A router that the program has written itself only hears of links.
    pub(in crate::code) fn history_of(&self, comp: CompId) -> Option<CellId> {
        let program = self.program;
        let (service, _) = FromOutside::Push.find(program)?;
        if self.options.entry != crate::Entry::App || self.defaults[service] != Some(comp) {
            return None;
        }
        let mut cells = program.comps[comp].cells.iter_enumerated();
        let is_it = |cell: &mosaic_ir::Cell| {
            matches!(cell.kind, CellKind::State(_)) && cell.name.as_str() == "history"
        };
        cells.find(|(_, cell)| is_it(cell)).map(|(id, _)| id)
    }

    fn follow_history(&mut self, comp: CompId) {
        let Some(cell) = self.history_of(comp) else {
            return;
        };
        let cells = self.cells();
        let list = cells.read(cell);
        let (owner, bits) = cells.bits(cell).expect("it is followed");
        let read = js::Func::giving(Vec::new(), list.clone());
        let visit = FromOutside::Visit
            .find(self.program)
            .and_then(|(service, method)| {
                let of = self.program.comps[comp].implements.as_ref();
                let of = of.filter(|of| of.service == service)?;
                of.methods.get(method as usize).copied()
            });
        if let Some(visit) = visit
            && let Some(visit) = self.member_func(visit)
        {
            self.declare_functions();
            let args = vec![owner, read.into(), visit.into()];
            let follow = self.call("followHistory", args, Span::default());
            self.out.push(Stmt::expr(follow));
            return;
        }
        let new = self.var("list");
        let mark = vec![owner.clone(), js::Expr::int(bits.into())];
        let mark = self.call("mark", mark, Span::default());
        let write = vec![
            Stmt::expr(js::Expr::assign(list, new.into())),
            Stmt::expr(mark),
        ];
        let write = js::Func::arrow(vec![new], write);
        let args = vec![owner, read.into(), write.into()];
        let follow = self.call("followHistory", args, Span::default());
        self.out.push(Stmt::expr(follow));
    }

    /// A function that makes a service without giving it any properties: `up => instance`.
    pub fn default_maker(&mut self, comp: CompId) -> js::Expr {
        let maker = self.service_maker(comp);
        if self.program.comps[comp].props.is_empty() {
            return maker.into();
        }
        if let Some(var) = self.default_makers.get(&comp) {
            return (*var).into();
        }
        let var = self.var(self.program.comps[comp].name.as_str());
        self.default_makers.insert(comp, var);
        let up = self.var("up");
        let make = self.outside(|g| {
            let mut args = vec![up.into()];
            args.extend(g.properties(comp, &mut Vec::new()));
            let mut stmts = std::mem::take(&mut g.out);
            let made = js::Expr::call(maker.into(), args, g.at);
            stmts.push(Stmt::new(Js::Return(Some(made))));
            js::Func::arrow(vec![up], stmts)
        });
        self.constant_item(var, make.into());
        var.into()
    }

    /// The implementation of a service in the scope of the code.
    pub(in crate::code) fn service_of(&mut self, id: ServiceId) -> js::Expr {
        if let Some(scope) = &self.body.cells.0
            && let Some(var) = scope.services.borrow().get(&id)
        {
            return (*var).into();
        }
        let owner = self.owner();
        let mut args = vec![owner, js::Expr::Str(self.service_name(id).text)];
        if let Some(default) = self.defaults[id] {
            args.push(self.default_maker(default));
        }
        self.call("service", args, self.at)
    }

    /// Calls a function of the service in scope. An async one gives its steps.
    pub(in crate::code) fn call_service(
        &mut self,
        id: ServiceId,
        method: u32,
        args: &'p [Expr],
    ) -> js::Expr {
        let service = &self.program.services[id];
        if self.tasks.is_direct(id, method) {
            let default = self.defaults[id].expect("those have one");
            let of = self.program.comps[default].implements.as_ref();
            let func = of.expect("it implements the service").methods[method as usize];
            let parts = self.arguments(func, args);
            let values = self.values(&parts);
            return self.call_with(func, values, self.program.funcs[func].ret, self.at);
        }
        let parts: Vec<_> = args.iter().map(|arg| (arg, Want::Keep)).collect();
        let values = self.values(&parts);
        let instance = self.service_of(id);
        let name = short_name(
            self.program.funcs[service.methods[method as usize]]
                .name
                .as_str(),
        );
        js::Expr::call(instance.named(Name::field(name)), values, self.at)
    }

    /// Reads a cell of the service in scope.
    pub(in crate::code) fn service_cell(&mut self, id: ServiceId, cell: u32) -> js::Expr {
        let name = self.program.services[id].cells[cell as usize].0;
        let instance = self.service_of(id);
        js::Expr::call(
            instance.named(Name::field(name.as_str())),
            Vec::new(),
            Span::default(),
        )
    }

    /// Reads a cell of an instance that code holds in its hands.
    pub(in crate::code) fn cell_of(&self, instance: js::Expr, comp: CompId, cell: u32) -> js::Expr {
        let name = self.program.comps[comp].cells[CellId(cell)].name;
        js::Expr::call(
            instance.named(Name::field(name.as_str())),
            Vec::new(),
            Span::default(),
        )
    }

    /// Calls a function of an instance that code holds in its hands.
    pub(in crate::code) fn call_member(
        &self,
        instance: js::Expr,
        id: FuncId,
        args: Vec<js::Expr>,
    ) -> js::Expr {
        let name = short_name(self.program.funcs[id].name.as_str());
        js::Expr::call(instance.named(Name::field(name)), args, self.at)
    }

    /// `FakePayments(limit: 3)`
    pub(in crate::code) fn make_service(
        &mut self,
        comp: CompId,
        given: &'p [(CellId, Expr)],
    ) -> js::Expr {
        let parts: Vec<_> = given.iter().map(|(_, e)| (e, Want::Keep)).collect();
        let values = self.values(&parts);
        let mut values: Vec<_> = given.iter().map(|(cell, _)| *cell).zip(values).collect();
        self.instance_with(comp, &mut values)
    }

    /// The same with the values of some properties.
    pub(in crate::code) fn instance_with(
        &mut self,
        comp: CompId,
        given: &mut Vec<(CellId, js::Expr)>,
    ) -> js::Expr {
        let maker = self.service_maker(comp);
        let mut args = vec![self.owner()];
        args.extend(self.properties(comp, given));
        js::Expr::call(maker.into(), args, self.at)
    }

    /// The values of all properties, from those that are given or their defaults. `null` is one that the instance computes itself.
    fn properties(&mut self, comp: CompId, given: &mut Vec<(CellId, js::Expr)>) -> Vec<js::Expr> {
        let program = self.program;
        let mut values = Vec::with_capacity(program.comps[comp].props.len());
        for prop in &program.comps[comp].props {
            let at = given.iter().position(|(cell, _)| *cell == prop.cell);
            values.push(match (at, &prop.default) {
                (Some(i), _) => given.swap_remove(i).1,
                (None, Some(default)) if !reads_cells(default) => {
                    self.code(None, default, Want::Keep)
                }
                _ => js::Expr::Null,
            });
        }
        values
    }
}
