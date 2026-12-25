//! Components: the function that makes an instance, by section 2 of the runtime's README.

use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::{BlockId, CellId, CellKind, CompId, CompKind, CompUse, View};

use super::html::{self, Hole, NodeRef, Part};
use super::plan::{UseIx, What};
use super::take_bit;
use crate::code::{Gen, Order, Todo, Want};
use crate::js::tree::{Binary, Binding, StmtKind as Js};
use crate::js::walk::{VisitMut, write as walk_mut};
use crate::js::{self, Stmt, Var};

impl<'p> Gen<'p> {
    /// The function that makes instances of a component: `(up, …properties, …events, dress) => instance`.
    pub(in crate::code) fn component_maker(&mut self, comp: CompId) -> Var {
        if let Some(var) = self.views.makers.get(&comp) {
            return *var;
        }
        let var = self.var(self.program.comps[comp].name.as_str());
        self.views.makers.insert(comp, var);
        self.todo.push_back(Todo::Component(comp));
        var
    }

    /// Whether whoever calls a component has to tell it what to do with its root, because that can be another one each time.
    pub(super) fn is_dressed(&mut self, comp: CompId) -> bool {
        if self.views.dressed.is_none() {
            let plan = self.plan();
            let mut found = std::collections::HashSet::new();
            let mut goes_on = true;
            while goes_on {
                goes_on = false;
                for (id, of) in plan.uses.iter_enumerated() {
                    let comp = of.usage.comp;
                    if plan.is_fixed(comp) || found.contains(&comp) {
                        continue;
                    }
                    // What is done to the root of a component is done to that of the component which is its root.
                    let is_root = found.contains(&of.comp) && plan.is_root(of.comp, What::Use(id));
                    if of.outer.is_some() || is_root {
                        found.insert(comp);
                        goes_on = true;
                    }
                }
            }
            self.views.dressed = Some(found);
        }
        (self.views.dressed.as_ref()).is_some_and(|dressed| dressed.contains(&comp))
    }

    /// Bits for the cells of a component that something wants to know about. Gives the first that is left.
    fn give_bits(&mut self, comp: CompId) -> u32 {
        let program = self.program;
        let of = &program.comps[comp];
        let mut read = BitSet::new();
        mosaic_ir::visit::each_code(of, &mut |_, code| self.reads(code, &mut read));
        for (_, cell) in of.cells.iter_enumerated() {
            if let CellKind::LastValue(of) = &cell.kind {
                read.insert(of.index());
            }
        }
        if let CompKind::Layout(func) | CompKind::Draw(func) = of.kind {
            read.union_with(&program.funcs[func].reads);
        }
        let mut next = 1;
        for (id, cell) in of.cells.iter_enumerated() {
            let is_derived = matches!(
                cell.kind,
                CellKind::Computed(_) | CellKind::LastValue(_) | CellKind::Let(_)
            );
            if cell.block.is_none() && !is_derived && read.contains(id.index()) {
                self.body.cells.set_bits(id, take_bit(&mut next));
            }
        }
        next
    }

    fn component(&mut self, comp: CompId) -> js::Func {
        let program = self.program;
        let (up, o) = (self.var("up"), self.var("o"));
        let outer = self.open(comp, o);
        let mut params = vec![up];
        let (next_bit, set) = self.declare_members(comp, up, &mut params);

        // Views. The watches come after them, but the size of the root tells them something.
        let out = std::mem::take(&mut self.out);
        self.declare_watches(comp);
        let watches = std::mem::replace(&mut self.out, out);
        let root = BlockId::new(0);
        let (mut frame, template) = self.in_frame(root, o, next_bit, |g| {
            let parts = match program.comps[comp].blocks.raw.first() {
                Some(block) => g.block_views(root, &block.views, None),
                None => Vec::new(),
            };
            g.views_of_functions();
            g.finish_parts(o, parts)
        });
        let update = self.updater(o, &mut frame, Vec::new(), Vec::new(), Vec::new());
        self.declare_functions();
        self.out.append(&mut frame.first);
        self.out.extend(self.body.cells.late());
        self.out.extend(template);
        self.out.append(&mut frame.make);
        self.out.extend(set);
        self.out.extend(update);
        self.out.append(&mut frame.last);
        self.out.extend(watches);
        self.finish_theme();
        self.out.push(Stmt::new(Js::Return(Some(o.into()))));
        let stmts = self.close(outer);
        js::Func::arrow(params, stmts)
    }

    /// Everything that an instance has before its views: properties, events and cells, in the order of runtime.md. Gives the first bit that no cell has, and
    /// the function that sets properties, which works when the views are there.
    pub(super) fn declare_members(
        &mut self,
        comp: CompId,
        up: Var,
        params: &mut Vec<Var>,
    ) -> (u32, Option<Stmt>) {
        let program = self.program;
        let of = &program.comps[comp];
        let facts = self.view_facts();
        let js::Expr::Var(o) = self.owner() else {
            unreachable!("an instance is a variable");
        };
        let made = self.call("child", vec![up.into()], Span::default());
        self.out.push(Stmt::constant(o, made));
        let mut next_bit = self.give_bits(comp);

        // Properties and events.
        let mut setters = Vec::new();
        let mut set_params = Vec::new();
        for prop in &of.props {
            let cell = &of.cells[prop.cell];
            let var = self.changing_var(cell.name.as_str());
            params.push(var);
            self.body.cells.bind(prop.cell, var.into());
            let default = prop.default.as_ref();
            if let Some(default) = default.filter(|code| super::super::members::reads_cells(code)) {
                let (mut stmts, value) = self.apart(|g| g.code(Some(comp), default, Want::Keep));
                stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
                let is_missing = js::Expr::binary(Binary::Eq, var.into(), js::Expr::Null);
                let set = Stmt::new(Js::If(is_missing, stmts, Vec::new()));
                if super::super::members::has_views(default) {
                    // The views are there later than anything else.
                    self.body.cells.add_late(set);
                } else {
                    self.out.push(set);
                }
            }
            if facts.moving.contains(&(comp, prop.cell)) {
                let new = self.var(cell.name.as_str());
                set_params.push(new);
                let set = js::Expr::assign(var.into(), new.into());
                let bits = self.body.cells.bits(prop.cell).map_or(0, |(_, bits)| bits);
                if bits == 0 {
                    setters.push((0, set));
                } else {
                    let is_other = match self.same(cell.ty) {
                        Some(same) => {
                            js::Expr::call(same, vec![var.into(), set], Span::default()).negated()
                        }
                        None => js::Expr::binary(Binary::Ne, var.into(), set),
                    };
                    setters.push((bits, is_other));
                }
            }
        }
        for event in &of.events {
            let var = self.var(event.name.as_str());
            params.push(var);
            self.body.cells.add_event(var.into());
        }
        if matches!(of.kind, CompKind::View) && self.is_dressed(comp) {
            let var = self.var("dress");
            params.push(var);
            self.body.cells.set_dress(var);
        }

        // Cells.
        self.declare_surroundings(comp, &mut next_bit);
        self.follow_services(comp, &mut next_bit);
        self.declare_cells(comp);
        if (of.cells.iter()).any(|cell| matches!(cell.kind, CellKind::Async { .. })) {
            let start = self.call("startLoads", vec![o.into()], Span::default());
            self.out.push(Stmt::expr(start));
        }
        self.declare_mounts(comp);
        let set = (!setters.is_empty()).then(|| self.setter(o, set_params, setters));
        (next_bit, set)
    }

    /// Declares the views that functions of the instance give as values.
    fn views_of_functions(&mut self) {
        loop {
            self.declare_functions();
            let blocks = self.body.cells.waiting_blocks();
            if blocks.is_empty() {
                return;
            }
            for (var, id) in blocks {
                self.declare_view(var, id);
            }
        }
    }

    /// `o._p = (…) => changed(o, …)`
    pub(in crate::code) fn setter(
        &mut self,
        o: Var,
        params: Vec<Var>,
        parts: Vec<(u32, js::Expr)>,
    ) -> Stmt {
        let mut body = Vec::new();
        let mut all: Option<js::Expr> = None;
        for (bits, test) in parts {
            if bits == 0 {
                body.push(Stmt::expr(test));
                continue;
            }
            let bits = js::Expr::cond(test, js::Expr::int(bits.into()), js::Expr::int(0));
            all = Some(match all {
                Some(all) => js::Expr::binary(Binary::BitOr, all, bits),
                None => bits,
            });
        }
        if let Some(all) = all {
            let changed = self.call("changed", vec![o.into(), all], Span::default());
            body.push(Stmt::expr(changed));
        }
        let func = js::Func::arrow(params, body);
        Stmt::expr(js::Expr::assign(Self::member(o, "_p"), func.into()))
    }

    /// The views of a block, with its `let`s.
    pub(super) fn block_views(
        &mut self,
        id: BlockId,
        views: &'p [View],
        parent: Option<&NodeRef>,
    ) -> Vec<Part> {
        self.start_lets(id);
        self.views_in(views, parent, true)
    }

    /// Views next to each other. `parent` is the element that they are in, unless they are the outermost of a frame. `is_alone` if nothing else can be in it.
    pub(super) fn views_in(
        &mut self,
        views: &'p [View],
        parent: Option<&NodeRef>,
        is_alone: bool,
    ) -> Vec<Part> {
        let mut out = Vec::new();
        let is_alone = is_alone && views.len() == 1;
        let is_lazy = self.frame().is_lazy;
        // The outermost views of the component, wherever blocks begin.
        let at_root = self.frame().is_root && parent.is_none();
        let around = std::mem::replace(&mut self.frame().at_root, at_root);
        for view in views {
            match view {
                _ if self.view_waits(view).is_some() => {
                    let alone = is_alone.then_some(parent).flatten();
                    out.extend(self.place(view, alone, is_lazy));
                }
                View::Node(node) => {
                    let plan = self.plan();
                    let id = plan.node_at(node);
                    if !at_root && Self::is_hint(&plan.nodes[id].style) {
                        out.extend(self.hint(parent, |g| vec![g.node(id)]));
                        continue;
                    }
                    let part = self.node(id);
                    if at_root && let Part::Element(e) = &part {
                        let n = e.node.clone();
                        self.dress_root(What::Node(id), |g| n.var(&mut g.script.vars).into());
                    }
                    out.push(part);
                }
                View::Comp(usage) if !at_root && self.is_hint_comp(usage.comp) => {
                    out.extend(self.hint(parent, |g| vec![g.comp_use(usage, None)]));
                }
                View::Comp(usage) => out.push(self.comp_use(usage, parent)),
                View::ProvideContext {
                    context,
                    value,
                    body,
                } => {
                    let outer = self.provide_context(*context, value);
                    out.extend(self.provided_views(*body, parent, is_alone));
                    self.frame().owner = outer;
                }
                View::ProvideService {
                    service,
                    value,
                    body,
                } => {
                    let outer = self.provide_service(*service, value);
                    out.extend(self.provided_views(*body, parent, is_alone));
                    self.frame().owner = outer;
                }
                _ => {
                    let alone = is_alone.then_some(parent).flatten();
                    out.extend(self.place(view, alone, is_lazy));
                }
            }
        }
        self.frame().at_root = around;
        out
    }

    /// The views in a `provide`, which are as much a part of what is around as others, but belong to an owner of their own.
    fn provided_views(
        &mut self,
        id: BlockId,
        parent: Option<&NodeRef>,
        is_alone: bool,
    ) -> Vec<Part> {
        let comp = self.current_comp();
        let outer = std::mem::replace(&mut self.frame().block, id);
        self.start_lets(id);
        let views = &self.program.comps[comp].blocks[id].views;
        let parts = self.views_in(views, parent, is_alone);
        self.frame().block = outer;
        parts
    }

    /// Ends the parts that a frame is made of: writes the template, finds the nodes, and tells `owner` what its first and last nodes are. Gives the
    /// statements for that, which come before those that make the rest.
    pub(super) fn finish_parts(&mut self, owner: Var, mut parts: Vec<Part>) -> Vec<Stmt> {
        let mut same = Vec::new();
        add_markers(&mut parts, true, &mut same);
        if let [Part::Hole(hole)] = &*parts
            && let Some((c, is_fixed)) = hole.made
        {
            // A component alone: its nodes are those of the frame.
            self.settle_nodes(None, &same);
            let set = |g: &mut Self, name: &str| {
                let value = Self::member(c, name);
                let set = js::Expr::assign(Self::member(owner, name), value);
                g.frame().last.insert(0, Stmt::expr(set));
            };
            if !is_fixed {
                set(self, "_e");
            }
            set(self, "_n");
            if is_fixed {
                self.watch_frame(owner);
            }
            return Vec::new();
        }
        if matches!(parts.first(), None | Some(Part::Hole(_))) {
            parts.insert(0, Part::Marker(NodeRef::default()));
        }
        if matches!(parts.last(), Some(Part::Hole(_))) {
            parts.push(Part::Marker(NodeRef::default()));
        }
        html::settle_holes(&parts);
        let mut text = String::new();
        html::write(&parts, &mut text);
        let nodes = parts.iter().filter(|part| part.is_node()).count();
        let template = self.template(text, nodes > 1);
        let made = js::Expr::call(template.into(), Vec::new(), Span::default());
        let mut out = Vec::new();
        if let [part] = &*parts {
            self.settle_nodes(None, &same);
            let (node, inside) = match part {
                Part::Element(e) => (&e.node, &e.children[..]),
                Part::Live(node) | Part::Marker(node) => (node, &[][..]),
                Part::Text(_) | Part::Spot(_) | Part::Hole(_) => {
                    unreachable!("those are never alone")
                }
            };
            let set = js::Expr::assign(Self::member(owner, "_n"), made);
            let is_element = matches!(part, Part::Element(_));
            if node.is_named() || html::needed(inside) > 0 {
                let var = node.var(&mut self.script.vars);
                let mut found = vec![(var, set)];
                html::find(inside, &var.into(), &mut found, &mut self.script.vars);
                out.extend(html::declaration(found));
            } else {
                out.push(Stmt::expr(set));
            }
            // Where blocks come and go, each of them does it.
            if is_element {
                self.watch_frame(owner);
            }
            return out;
        }
        let mut end = |part: Option<&Part>| match part {
            Some(Part::Element(e)) => e.node.var(&mut self.script.vars),
            Some(Part::Live(node) | Part::Marker(node)) => node.var(&mut self.script.vars),
            _ => unreachable!("a block doesn't begin or end with one"),
        };
        let ends = [("_n", end(parts.first())), ("_e", end(parts.last()))];
        let fragment = self.var("f");
        self.settle_nodes(Some(fragment), &same);
        let mut found = vec![(fragment, made)];
        html::find(&parts, &fragment.into(), &mut found, &mut self.script.vars);
        out.extend(html::declaration(found));
        for (name, var) in ends {
            let set = js::Expr::assign(Self::member(owner, name), var.into());
            out.push(Stmt::expr(set));
        }
        out
    }

    /// If these are the outermost views of a component that asks for its size, the program watches it.
    fn watch_frame(&mut self, owner: Var) {
        if self.frame().is_root
            && let Some(watch) = self.watch_root(owner, Self::member(owner, "_n"))
        {
            self.frame().last.push(watch);
        }
    }

    /// Puts what variables have stood for in their place: the nodes that components go before, and places that share a node.
    fn settle_nodes(&mut self, fragment: Option<Var>, same: &[(Var, Var)]) {
        let holes = std::mem::take(&mut self.frame().holes);
        let mut found = Vec::with_capacity(holes.len());
        for (var, hole) in &holes {
            let before = hole.before.borrow().clone();
            let before = before.map(|node| node.var(&mut self.script.vars));
            let parent = match &hole.parent {
                Some(node) => Some(node.var(&mut self.script.vars)),
                None => fragment,
            };
            found.push((*var, before, parent));
        }
        struct Fill<'a> {
            holes: Vec<(Var, Option<Var>, Option<Var>)>,
            same: &'a [(Var, Var)],
        }
        impl VisitMut for Fill<'_> {
            fn expr(&mut self, e: &mut js::Expr) {
                if let js::Expr::Call(call) = e
                    && let Some(js::Expr::Var(var)) = call.args.last()
                    && let Some((_, before, parent)) =
                        self.holes.iter().find(|(v, ..)| v == var).copied()
                {
                    // `put(parent, component, before)`, or just the component where it is alone.
                    call.args.pop();
                    let component = call.args.pop().expect("the component");
                    match parent {
                        Some(parent) => {
                            call.args = vec![parent.into(), component];
                            call.args.extend(before.map(js::Expr::from));
                        }
                        None => *e = component,
                    }
                }
                if let js::Expr::Var(var) = e
                    && let Some((_, by)) = self.same.iter().find(|(own, _)| own == var)
                {
                    *var = *by;
                }
                walk_mut::expr(self, e);
            }
        }
        let mut fill = Fill { holes: found, same };
        let frame = self.frame();
        let pieces = frame.update.iter_mut().map(|piece| &mut piece.stmts);
        let rest = [&mut frame.first, &mut frame.make, &mut frame.last];
        for stmts in pieces.chain(rest) {
            fill.stmts(stmts);
            // A component that isn't put anywhere.
            stmts.retain(|stmt| !matches!(stmt.kind, Js::Expr(js::Expr::Var(_))));
        }
    }

    // Calls

    /// A component in a view.
    pub(super) fn comp_use(&mut self, usage: &'p CompUse, parent: Option<&NodeRef>) -> Part {
        self.frame().is_owner = true;
        let plan = self.plan();
        let is_fixed = plan.is_fixed(usage.comp);
        let id = plan.use_at(usage);
        let owner = self.frame().owner;
        let call = self.use_values(usage);
        let has_outer = plan.uses[id].outer.is_some();
        let mut args = call.args;
        let mut dress_bits = None;
        if !is_fixed {
            let (dress, bits) = self.dress(id);
            if let Some(dress) = dress {
                args.push(dress);
            }
            dress_bits = bits;
        }
        while matches!(args.last(), Some(js::Expr::Undefined)) {
            args.pop();
        }
        let maker = self.component_maker(usage.comp);
        args.insert(0, owner.into());
        let made = js::Expr::call(maker.into(), args, usage.span);
        let var = self.var("hole");
        let changes = !call.set.is_empty() && call.bits != 0;
        let is_loud = changes || self.frame().is_loud();
        let c = if is_loud {
            self.changing_var("c")
        } else {
            self.var("c")
        };
        let hole = Hole {
            parent: parent.cloned(),
            made: Some((c, is_fixed)),
            ..Hole::default()
        };
        self.frame().holes.push((var, hole.clone()));
        let put = self.call("put", vec![c.into(), var.into()], Span::default());
        let mut after = vec![Stmt::expr(put)];
        if is_fixed {
            after.extend(self.claim_root(id, Self::member(c, "_n")));
        }
        let make = if is_loud {
            self.make(Stmt::variable(c, None));
            Stmt::expr(js::Expr::assign(c.into(), made))
        } else {
            Stmt::constant(c, made)
        };
        if changes {
            let mut stmts = Vec::new();
            self.up_to(c, &mut stmts);
            stmts.extend(call.before);
            let update = js::Expr::call(Self::member(c, "_p"), call.set, usage.span);
            let test = self.is_new();
            after.insert(0, make);
            let (first, again) = (after, vec![Stmt::expr(update)]);
            stmts.push(Stmt::new(Js::If(test, first, again)));
            self.loud_piece(call.bits, stmts);
        } else {
            let mut stmts = call.before;
            stmts.push(make);
            stmts.append(&mut after);
            self.when_new(stmts);
        }
        if is_fixed {
            if has_outer {
                self.outer_of_fixed(id, c);
            }
            if self.frame().at_root {
                self.dress_root(What::Use(id), |_| Self::member(c, "_n"));
            }
        }
        if let Some((update, bits)) = dress_bits {
            let d = self.changed_cells();
            let call = js::Expr::Call(Box::new(js::tree::Call {
                callee: update.into(),
                args: vec![d],
                optional: true,
                at: Span::default(),
            }));
            self.piece(bits, vec![Stmt::expr(call)]);
        }
        Part::Hole(hole)
    }

    /// Lets whoever calls the component do something with a root that has just been made.
    fn dress_root(&mut self, what: What, node: impl FnOnce(&mut Self) -> js::Expr) {
        let Some(dress) = self.body.cells.dress() else {
            return;
        };
        let comp = self.current_comp();
        let Some(i) = self.plan().root_index(comp, what) else {
            return;
        };
        let owner = self.frame().owner;
        let args = vec![owner.into(), node(self), js::Expr::int(i as i64)];
        self.frame()
            .last
            .push(Stmt::expr(js::Expr::Call(Box::new(js::tree::Call {
                callee: dress.into(),
                args,
                optional: true,
                at: Span::default(),
            }))));
    }

    /// `(b, n, i) => { … }`: what is done with each root that a component makes. The second is a function that brings it up to date.
    fn dress(&mut self, id: UseIx) -> (Option<js::Expr>, Option<(Var, u32)>) {
        let plan = self.plan();
        let of = &plan.uses[id];
        // A root of this component is one of the component around it too.
        let around = (self.body.cells.dress())
            .filter(|_| self.frame().at_root)
            .and_then(|dress| Some((dress, plan.root_index(of.comp, What::Use(id))?)));
        // The size of a component that shows one whose root can be another one later.
        let b = self.var("b");
        let n = self.var("n");
        let mut also = Vec::from_iter(self.claim_root(id, n.into()));
        if self.frame().at_root {
            also.extend(self.watch_root(b, n.into()));
        }
        if of.outer.is_none() {
            return match around {
                _ if !also.is_empty() => {
                    let i = self.var("i");
                    let mut body = also;
                    body.extend(around.map(|(dress, first)| dress_with(dress, b, n, i, first)));
                    (Some(js::Func::arrow(vec![b, n, i], body).into()), None)
                }
                None => (None, None),
                Some((dress, 0)) => (Some(dress.into()), None),
                Some((dress, first)) => {
                    let [b, n, i] = ["b", "n", "i"].map(|name| self.var(name));
                    let call = dress_with(dress, b, n, i, first);
                    (
                        Some(js::Func::arrow(vec![b, n, i], vec![call]).into()),
                        None,
                    )
                }
            };
        }
        let i = self.var("i");
        let update = self.changing_var("again");
        let next_bit = self.frame().next_bit;
        let block = self.frame().block;
        let mut all = 0;
        let mut choices = Vec::with_capacity(of.views.len());
        for at in 0..of.views.len() {
            let (mut frame, ()) = self.in_frame(block, b, next_bit, |g| {
                g.frame().is_root = false;
                g.outer(id, at, n.into());
            });
            let bits = frame.uses();
            all |= bits;
            let run = self.updater(b, &mut frame, Vec::new(), Vec::new(), Vec::new());
            let mut stmts = std::mem::take(&mut frame.first);
            stmts.append(&mut frame.make);
            // The function is this one's, and not that of the block.
            match run.map(|run| run.kind) {
                Some(Js::Expr(js::Expr::Call(mut call))) => {
                    if let js::Expr::Assign(_, sides) = &mut call.callee {
                        sides.0 = update.into();
                    }
                    stmts.push(Stmt::expr(js::Expr::Call(call)));
                }
                _ => stmts.push(Stmt::expr(js::Expr::assign(
                    update.into(),
                    js::Expr::Undefined,
                ))),
            }
            stmts.append(&mut frame.last);
            choices.push(stmts);
        }
        let mut body = Vec::new();
        let mut rest = Vec::new();
        for (at, stmts) in choices.into_iter().enumerate().rev() {
            if rest.is_empty() && at > 0 || at > 0 {
                let test = js::Expr::binary(Binary::Eq, i.into(), js::Expr::int(at as i64));
                rest = vec![Stmt::new(Js::If(test, stmts, rest))];
            } else if rest.is_empty() {
                rest = stmts;
            } else {
                let test = js::Expr::binary(Binary::Eq, i.into(), js::Expr::int(0));
                rest = vec![Stmt::new(Js::If(test, stmts, rest))];
            }
        }
        body.append(&mut rest);
        body.append(&mut also);
        if let Some((dress, first)) = around {
            body.push(dress_with(dress, b, n, i, first));
        }
        self.make(Stmt::variable(update, None));
        let func = js::Func::arrow(vec![b, n, i], body);
        (Some(func.into()), (all != 0).then_some((update, all)))
    }

    /// The values of the properties and events of a call.
    pub(super) fn use_values(&mut self, usage: &'p CompUse) -> UseValues {
        let program = self.program;
        let facts = self.view_facts();
        let of = &program.comps[usage.comp];
        let mut out = UseValues::default();
        // The cells that any of the moving properties depend on.
        for (cell, code) in &usage.props {
            if facts.moving.contains(&(usage.comp, *cell)) {
                out.bits |= self.bits_of(code);
            }
        }
        for prop in &of.props {
            let is_moving = facts.moving.contains(&(usage.comp, prop.cell));
            let given = usage.props.iter().find(|(cell, _)| *cell == prop.cell);
            let comp = self.body.cells.comp();
            let Some((_, code)) = given else {
                let value = match &prop.default {
                    Some(default) if !super::super::members::reads_cells(default) => {
                        let (stmts, value) = self.apart(|g| g.code(None, default, Want::Keep));
                        self.frame().make.extend(stmts);
                        value
                    }
                    _ => js::Expr::Null,
                };
                if is_moving {
                    out.set.push(value.clone());
                }
                out.args.push(value);
                continue;
            };
            let bits = self.bits_of(code);
            if bits == 0 || !is_moving || out.bits == 0 {
                let value = self.making(|g| g.code(comp, code, Want::Keep));
                let value = if is_moving && !self.is_stable(&value) {
                    let var = self.var(of.cells[prop.cell].name.as_str());
                    self.make(Stmt::constant(var, value));
                    var.into()
                } else {
                    value
                };
                if is_moving {
                    out.set.push(value.clone());
                }
                out.args.push(value);
                continue;
            }
            let (stmts, value) = self.apart(|g| g.code(comp, code, Want::Keep));
            let is_simple = stmts.is_empty() && matches!(value, js::Expr::Var(_));
            let value = if is_simple {
                value
            } else if bits == out.bits {
                // It is computed exactly when it is needed.
                out.before.extend(stmts);
                let var = self.var("v");
                out.before.push(Stmt::constant(var, value));
                var.into()
            } else {
                let var = self.changing_var("v");
                self.make(Stmt::variable(var, None));
                let test = self.has_changed(bits);
                let mut then = stmts;
                then.push(Stmt::expr(js::Expr::assign(var.into(), value)));
                out.before.push(Stmt::new(Js::If(test, then, Vec::new())));
                var.into()
            };
            out.set.push(value.clone());
            out.args.push(value);
        }
        for i in 0..of.events.len() as u32 {
            let event = mosaic_ir::HandlerEvent::Comp(i);
            let mut handlers = usage
                .handlers
                .iter()
                .filter(|handler| handler.event == event);
            let value = match handlers.next() {
                Some(handler) => self.event_function(handler),
                None => js::Expr::Undefined,
            };
            out.args.push(value);
        }
        if out.set.is_empty() {
            out.bits = 0;
        }
        out
    }

    /// Declares the variables that `let`s of a block have in its views.
    fn start_lets(&mut self, id: BlockId) {
        let comp = self.current_comp();
        let program = self.program;
        for cell in &program.comps[comp].blocks[id].lets {
            let of = &program.comps[comp].cells[*cell];
            let CellKind::Let(code) = &of.kind else {
                continue;
            };
            let bits = self.bits_of(code);
            let var = self.changing_var(of.name.as_str());
            let fresh = self.var(of.name.as_str());
            let is_used = std::rc::Rc::new(std::cell::Cell::new(false));
            let (mut stmts, value) = self.apart(|g| g.code(Some(comp), code, Want::Read));
            if bits == 0 {
                self.frame().make.extend(stmts);
                self.make(Stmt::constant(var, value));
                self.body.cells.bind(*cell, var.into());
                continue;
            }
            self.make(Stmt::variable(var, None));
            stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
            self.piece(bits, stmts);
            self.body.cells.bind(*cell, var.into());
            let call = js::Expr::call(fresh.into(), Vec::new(), Span::default());
            self.body.cells.bind_later(*cell, call, is_used.clone());
            self.frame().lets.push((*cell, fresh, is_used));
        }
    }

    /// Declares functions for `let`s that code reads at any time.
    pub(super) fn declare_lets(&mut self) {
        let program = self.program;
        while let Some(at) = self.frame().lets.iter().position(|(_, _, used)| used.get()) {
            let (cell, fresh, _) = self.frame().lets.remove(at);
            let comp = self.current_comp();
            let CellKind::Let(code) = &program.comps[comp].cells[cell].kind else {
                continue;
            };
            let outer = std::mem::replace(&mut self.body.is_later, true);
            let (mut stmts, value) = self.apart(|g| g.code(Some(comp), code, Want::Read));
            self.body.is_later = outer;
            stmts.push(Stmt::new(Js::Return(Some(value))));
            let func = js::Func::arrow(Vec::new(), stmts);
            self.frame().first.push(Stmt::constant(fresh, func.into()));
        }
    }

    /// A block as a function that makes it: `(b, …values) => { … }`. `params` are the names that it binds, with what makes them another value.
    pub(super) fn block_maker(&mut self, id: BlockId, bound: Bound) -> Maker {
        let comp = self.current_comp();
        self.maker_of(id, bound, |g, b| {
            let views = &g.program.comps[comp].blocks[id].views;
            let parts = g.block_views(id, views, None);
            g.finish_parts(b, parts)
        })
    }

    /// The same for anything that is shown like a block.
    pub(super) fn maker_of(
        &mut self,
        id: BlockId,
        bound: Bound,
        views: impl FnOnce(&mut Self, Var) -> Vec<Stmt>,
    ) -> Maker {
        let b = self.var("b");
        let mut next_bit = self.views.frames.last().map_or(1, |frame| frame.next_bit);
        let mut own = 0;
        let mut bits = Vec::with_capacity(bound.cells.len());
        for names in &bound.cells {
            let bit = take_bit(&mut next_bit);
            own |= bit;
            bits.push(bit);
            for (cell, value) in names {
                self.body.cells.bind(*cell, value.clone());
                self.body.cells.set_bits(*cell, bit);
            }
        }
        let is_read = std::rc::Rc::new(std::cell::Cell::new(false));
        for (cell, value) in bound.cells.iter().flatten() {
            self.body
                .cells
                .bind_later(*cell, value.clone(), is_read.clone());
        }
        let (mut frame, template) = self.in_frame(id, b, next_bit, |g| views(g, b));
        let uses = frame.uses();
        // A new value may have to be remembered even if no view shows it, because a handler reads it.
        let mut first = Vec::new();
        let mut params = Vec::new();
        let mut args = Vec::new();
        if !bound.vars.is_empty() {
            let news: Vec<Var> = bound.vars.iter().map(|_| self.var("v")).collect();
            for ((var, new), bit) in bound.vars.iter().zip(&news).zip(&bits) {
                let mut test = js::Expr::binary(Binary::Ne, (*var).into(), (*new).into());
                if bound.in_place != 0 {
                    let d = js::Expr::from(frame.changed);
                    let is_in =
                        js::Expr::binary(Binary::BitAnd, d, js::Expr::int(bound.in_place.into()));
                    test = js::Expr::binary(Binary::Or, test, is_in);
                }
                let mut then = vec![Stmt::expr(js::Expr::assign((*var).into(), (*new).into()))];
                if uses & bit != 0 {
                    then.push(Stmt::expr(js::Expr::Assign(
                        Some(Binary::BitOr),
                        Box::new((frame.changed.into(), js::Expr::int((*bit).into()))),
                    )));
                }
                first.push(Stmt::new(Js::If(test, then, Vec::new())));
            }
            params.push((bound.binding(&news), None));
            args.push(bound.value());
        }
        // Handlers need the last values, even if no view shows them.
        if uses & own == 0 && !is_read.get() {
            first.clear();
        }
        let update = self.updater(b, &mut frame, params, first, args);
        let mut body = std::mem::take(&mut frame.first);
        body.extend(template);
        body.append(&mut frame.make);
        body.extend(update);
        body.append(&mut frame.last);
        let mut func = js::Func::arrow(vec![b], body);
        if !bound.vars.is_empty() {
            let param = bound.binding(&bound.vars);
            func.params.push((param, None));
        }
        if let Some(outer) = self.views.frames.last_mut() {
            outer.is_owner |= frame.is_owner;
        }
        Maker {
            func: func.into(),
            uses: uses & !own,
            is_owner: frame.is_owner,
        }
    }

    /// Generates a component that something has asked for.
    pub(in crate::code) fn finish_component(&mut self, comp: CompId) {
        let value = match &self.program.comps[comp].kind {
            CompKind::View => self.component(comp),
            _ => self.attached(comp),
        };
        let item = js::Item {
            var: self.views.makers[&comp],
            value: value.into(),
            at: self.program.comps[comp].span,
            pure: true,
        };
        self.items.push((Order::Service(comp), item));
    }
}

/// What a call gives to a component.
#[derive(Default)]
pub(super) struct UseValues {
    /// All properties and events.
    pub args: Vec<js::Expr>,
    /// The properties that can change.
    pub set: Vec<js::Expr>,
    /// The cells that those depend on.
    pub bits: u32,
    /// What computes them, whenever one of these has changed.
    pub before: Vec<Stmt>,
}

/// The names that a block binds.
#[derive(Default)]
pub(super) struct Bound {
    /// The variables that the block gets its values in.
    pub vars: Vec<Var>,
    /// For each of them, the cells that are read from it, and how.
    pub cells: Vec<Vec<(CellId, js::Expr)>>,
    /// How the values come.
    pub shape: Shape,
    /// Bits of cells that hold a value whose parts are changed in place, so that it is the same object before and after.
    pub in_place: u32,
}

/// A function that makes a block.
pub(super) struct Maker {
    pub func: js::Expr,
    /// The cells that its contents depend on, besides those that it binds.
    pub uses: u32,
    /// Something in it has to be told when it is removed.
    pub is_owner: bool,
}

/// How a block gets the values of its names.
#[derive(Default)]
pub(super) enum Shape {
    /// One value for the only variable.
    #[default]
    One,
    /// A list, with the number of the variable for each part that has one.
    List(Vec<Option<usize>>),
}

impl Bound {
    /// The parameter for these variables.
    fn binding(&self, vars: &[Var]) -> Binding {
        match &self.shape {
            Shape::One => Binding::Var(vars[0]),
            Shape::List(parts) => {
                let part = |at: &Option<usize>| at.map(|i| (Binding::Var(vars[i]), None));
                Binding::Array(parts.iter().map(part).collect(), None)
            }
        }
    }

    /// The value that the block got.
    fn value(&self) -> js::Expr {
        match &self.shape {
            Shape::One => self.vars[0].into(),
            Shape::List(parts) => {
                let part = |at: &Option<usize>| match at {
                    Some(i) => self.vars[*i].into(),
                    None => js::Expr::Undefined,
                };
                js::Expr::Array(parts.iter().map(part).collect())
            }
        }
    }
}

/// `dress?.(b, n, i + first)`
fn dress_with(dress: Var, b: Var, n: Var, i: Var, first: usize) -> Stmt {
    let i = match first {
        0 => i.into(),
        first => js::Expr::binary(Binary::Add, i.into(), js::Expr::int(first as i64)),
    };
    Stmt::expr(js::Expr::Call(Box::new(js::tree::Call {
        callee: dress.into(),
        args: vec![b.into(), n.into(), i],
        optional: true,
        at: Span::default(),
    })))
}

/// Gives places the node that they put their blocks before: the element that follows, or a marker.
fn add_markers(parts: &mut Vec<Part>, is_top: bool, same: &mut Vec<(Var, Var)>) {
    let mut i = 0;
    while i < parts.len() {
        if let Part::Element(e) = &mut parts[i] {
            add_markers(&mut e.children, false, same);
        }
        if let Part::Spot(at) = &parts[i] {
            let at = at.clone();
            let next = match parts.get(i + 1) {
                Some(Part::Element(e)) => Some(e.node.clone()),
                Some(Part::Live(node) | Part::Marker(node)) => Some(node.clone()),
                _ => None,
            };
            // The first node of a block never changes.
            if is_top && i == 0 {
                parts.insert(0, Part::Marker(NodeRef::default()));
                i += 1;
            }
            match next {
                Some(node) => {
                    same.extend(at.is_same(&node));
                    parts.remove(i);
                    continue;
                }
                None => parts[i] = Part::Marker(at),
            }
        }
        i += 1;
    }
}
