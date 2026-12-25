//! Components and their views.

use super::*;

impl<'a> Printer<'a> {
    pub(super) fn component(&mut self, id: CompId) {
        let program = self.program;
        let c: &'a Component = &program.comps[id];
        self.comp = Some(id);
        put!(self, "component {}", c.path);
        self.generics(&c.generics);
        match &c.kind {
            CompKind::View => {}
            CompKind::Service => self.out.push_str(" service"),
            CompKind::Gesture { .. } => self.out.push_str(" gesture"),
            CompKind::Layout(f) => {
                self.out.push_str(" layout ");
                self.func_name(*f);
            }
            CompKind::Draw(f) => {
                self.out.push_str(" draw ");
                self.func_name(*f);
            }
            CompKind::Platform(impls) => {
                self.out.push_str(" platform");
                for (target, name) in impls {
                    put!(self, " {target} {name:?}");
                }
            }
        }
        if let Some(pixel) = &c.pixel {
            self.out
                .push_str(if pixel.behind { " effect " } else { " pixel " });
            self.func_name(pixel.func);
        }
        if c.exported {
            self.out.push_str(" export");
        }
        self.out.push_str(" {");
        self.indent += 1;
        if let Some(implements) = &c.implements {
            self.line();
            put!(
                self,
                "implements {} ",
                program.services[implements.service].name
            );
            let cells = implements.cells.iter().map(Err);
            self.braces(
                implements.methods.iter().map(Ok).chain(cells),
                |p, item| match item {
                    Ok(f) => p.func_name(*f),
                    Err(cell) => p.cell(*cell),
                },
            );
        }
        for (cell, _) in c.cells.iter_enumerated() {
            self.line();
            self.cell_decl(c, cell);
        }
        for event in &c.events {
            self.line();
            put!(
                self,
                "event {}{}(",
                event.name,
                if event.optional { "?" } else { "" }
            );
            self.commas(&event.params, |p, (name, ty)| {
                put!(p, "{name}: ");
                p.ty(*ty);
            });
            self.out.push(')');
        }
        if !c.consumes.is_empty() {
            self.line();
            self.out.push_str("consumes ");
            self.commas(&c.consumes, |p, s| {
                put!(p, "{}", program.services[*s].name);
            });
        }
        for (name, f) in &c.funcs {
            self.line();
            put!(self, "func {name} = ");
            self.func_name(*f);
        }
        for watch in &c.watches {
            self.line();
            self.out.push_str("watch ");
            self.code(&watch.value);
            self.out.push_str(" => ");
            self.func_name(watch.func);
        }
        for f in &c.mounts {
            self.line();
            self.out.push_str("mount ");
            self.func_name(*f);
        }
        for (fact, code) in &c.page {
            self.line();
            put!(self, "page {} = ", fact.name());
            self.code(code);
        }
        if let CompKind::Gesture { phases, .. } = &c.kind {
            for (i, handlers) in phases.iter().enumerate() {
                self.line();
                put!(self, "phase {i} ");
                self.braces(handlers, |p, h| p.handler(None, h));
            }
        }
        for spec in &c.specs {
            self.line();
            self.out.push_str("spec ");
            let givens = spec.givens.iter().map(|c| ("given", c, None));
            let asserts = spec.asserts.iter().map(|c| ("assert", c, None));
            let budgets = spec.budgets.iter().map(|(c, on)| ("budget", c, *on));
            self.braces(
                givens.chain(asserts).chain(budgets),
                |p, (kind, code, on)| {
                    put!(p, "{kind} ");
                    p.code(code);
                    if let Some(on) = on {
                        put!(p, " on {on}");
                    }
                },
            );
        }
        for (i, block) in c.blocks.iter_enumerated() {
            self.line();
            put!(self, "block {}", i.0);
            if let Some(parent) = block.parent {
                put!(self, " in {}", parent.0);
            }
            self.out.push('(');
            self.commas(&block.params, |p, cell| p.cell(*cell));
            self.out.push(')');
            if !block.lets.is_empty() {
                self.out.push_str(" let ");
                self.commas(&block.lets, |p, cell| p.cell(*cell));
            }
            self.out.push(' ');
            self.braces(&block.views, |p, view| p.view(view));
        }
        self.indent -= 1;
        self.line();
        self.out.push_str("}\n");
        self.comp = None;
    }

    fn cell_decl(&mut self, c: &'a Component, id: CellId) {
        let cell = &c.cells[id];
        let (kind, value) = match &cell.kind {
            CellKind::Prop => (
                "property",
                c.props
                    .iter()
                    .find(|p| p.cell == id)
                    .and_then(|p| p.default.as_ref()),
            ),
            CellKind::State(code) => ("state", Some(code)),
            CellKind::Computed(code) => ("computed", Some(code)),
            CellKind::Let(code) => ("let", Some(code)),
            CellKind::Async { call, fallible, .. } => (
                if *fallible { "async fallible" } else { "async" },
                Some(call),
            ),
            CellKind::LastValue(_) => ("last", None),
            CellKind::Context(_) => ("context", None),
            CellKind::Service(..) => ("service", None),
            CellKind::Item => ("item", None),
            CellKind::Bound => ("bound", None),
            CellKind::SlotParam => ("slot", None),
            CellKind::SelfWidth => ("self.width", None),
            CellKind::SelfHeight => ("self.height", None),
            CellKind::SelfIs(_) => ("interaction", None),
            CellKind::Environment(_) => ("environment", None),
        };
        put!(self, "{kind} ");
        self.cell(id);
        self.out.push_str(": ");
        self.ty(cell.ty);
        if let Some(block) = cell.block {
            put!(self, " in {}", block.0);
        }
        match &cell.kind {
            CellKind::LastValue(of) => {
                self.out.push_str(" of ");
                self.cell(*of);
            }
            CellKind::Context(id) => put!(self, " of {}", self.program.contexts[*id].name),
            CellKind::Service(id, i) => {
                let service = &self.program.services[*id];
                match service.cells.get(*i as usize) {
                    Some((name, _)) => put!(self, " of {}.{name}", service.name),
                    None => put!(self, " of {}.?{i}", service.name),
                }
            }
            CellKind::Environment(name) => put!(self, " of {name}"),
            _ => {}
        }
        if let Some(value) = value {
            self.out.push_str(" = ");
            self.code(value);
        }
    }

    // Views

    fn view(&mut self, view: &'a View) {
        match view {
            View::Node(node) => self.node(node),
            View::Comp(usage) => self.comp_use(usage),
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                self.out.push_str("if ");
                self.code(cond);
                put!(self, " => block {}", then.0);
                if let Some(or_else) = or_else {
                    put!(self, " else block {}", or_else.0);
                }
            }
            View::Match { value, arms, .. } => {
                self.out.push_str("match ");
                self.code(value);
                self.out.push(' ');
                self.braces(arms, |p, arm| {
                    p.pattern(&arm.pattern, value.expr.ty);
                    if let Some(guard) = &arm.guard {
                        p.out.push_str(" if ");
                        p.code(guard);
                    }
                    put!(p, " => block {}", arm.body.0);
                });
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                ..
            } => {
                self.out.push_str("for ");
                self.pattern(pattern, TyId(0));
                self.out.push_str(match range {
                    None => " in ",
                    Some(false) => " in range ",
                    Some(true) => " in range (end excluded) ",
                });
                self.code(iter);
                if let Some(key) = key {
                    self.out.push_str(" key ");
                    self.code(key);
                }
                put!(self, " => block {}", body.0);
            }
            View::Slot { value, .. } => {
                self.out.push_str("slot ");
                self.code(value);
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                put!(self, "provide {} = ", self.program.contexts[*context].name);
                self.code(value);
                put!(self, " => block {}", body.0);
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                put!(self, "provide {} = ", self.program.services[*service].name);
                self.provided(value);
                put!(self, " => block {}", body.0);
            }
        }
    }

    fn node(&mut self, node: &'a Node) {
        put!(self, "{}", node.kind.name());
        if node.is_root {
            self.out.push_str(" root");
        }
        if let Some(usage) = &node.comp {
            self.out.push(' ');
            self.comp_use(usage);
        }
        self.out.push(' ');
        enum Part<'a> {
            Attr(&'a Attr),
            Rule(&'a Rule),
            Handler(&'a Handler),
            Gesture(&'a CompUse),
            Child(&'a View),
        }
        let parts = (node.attrs.iter().map(Part::Attr))
            .chain(node.rules.iter().map(Part::Rule))
            .chain(node.handlers.iter().map(Part::Handler))
            .chain(node.gestures.iter().map(Part::Gesture))
            .chain(node.children.iter().map(Part::Child));
        self.braces(parts, |p, part| match part {
            Part::Attr(attr) => p.attr(attr),
            Part::Rule(rule) => p.rule(rule),
            Part::Handler(handler) => p.handler(None, handler),
            Part::Gesture(usage) => {
                p.out.push_str("use ");
                p.comp_use(usage);
            }
            Part::Child(view) => p.view(view),
        });
    }

    fn attr(&mut self, attr: &'a Attr) {
        put!(self, "{} = ", attr.prop.name());
        self.code(&attr.value);
    }

    fn rule(&mut self, rule: &'a Rule) {
        self.out.push_str("when ");
        self.style_cond(&rule.cond);
        self.out.push(' ');
        self.braces(&rule.attrs, |p, attr| p.attr(attr));
    }

    fn style_cond(&mut self, cond: &'a StyleCond) {
        let mut sides = |name: &str, low: &Option<f64>, high: &Option<f64>| {
            put!(self, "{name} {low:?}..<{high:?}");
        };
        match cond {
            StyleCond::Interaction(i) => put!(self, "{}", i.name()),
            StyleCond::Dark => self.out.push_str("dark"),
            StyleCond::ReducedMotion => self.out.push_str("reduced_motion"),
            StyleCond::CanHover => self.out.push_str("can_hover"),
            StyleCond::SelfWidth(low, high) => sides("self.width", low, high),
            StyleCond::WindowWidth(low, high) => sides("window.width", low, high),
            StyleCond::Code(code) => self.code(code),
            StyleCond::Not(c) => {
                self.out.push('!');
                self.style_cond(c);
            }
            StyleCond::All(cs) | StyleCond::Any(cs) => {
                let all = matches!(cond, StyleCond::All(_));
                self.out.push_str(if all { "all(" } else { "any(" });
                self.commas(cs, |p, c| p.style_cond(c));
                self.out.push(')');
            }
        }
    }

    /// `of` is the component whose events numbers refer to.
    fn handler(&mut self, of: Option<CompId>, handler: &Handler) {
        match handler.event {
            HandlerEvent::Scene(event) => put!(self, "on {}", event.name()),
            HandlerEvent::Comp(i) => {
                match of.and_then(|of| self.program.comps[of].events.get(i as usize)) {
                    Some(event) => put!(self, "on {}", event.name),
                    None => put!(self, "on event {i}"),
                }
            }
        }
        self.out.push_str(" => ");
        self.func_name(handler.func);
    }

    pub(super) fn comp_use(&mut self, u: &'a CompUse) {
        put!(self, "{}", self.program.comps[u.comp].path);
        self.type_args(&u.type_args);
        self.out.push(' ');
        enum Part<'a> {
            Prop(&'a (CellId, Code)),
            Handler(Option<CompId>, &'a Handler),
            Attr(&'a Attr),
            Rule(&'a Rule),
            Gesture(&'a CompUse),
        }
        let parts = (u.props.iter().map(Part::Prop))
            .chain(u.handlers.iter().map(|h| Part::Handler(Some(u.comp), h)))
            .chain(u.outer.iter().map(Part::Attr))
            .chain(u.outer_rules.iter().map(Part::Rule))
            .chain(u.outer_handlers.iter().map(|h| Part::Handler(None, h)))
            .chain(u.outer_gestures.iter().map(Part::Gesture));
        self.braces(parts, |p, part| match part {
            Part::Prop((cell, value)) => {
                p.cell_of(u.comp, *cell);
                p.out.push_str(": ");
                p.code(value);
            }
            Part::Handler(of, handler) => p.handler(of, handler),
            Part::Attr(attr) => p.attr(attr),
            Part::Rule(rule) => p.rule(rule),
            Part::Gesture(usage) => {
                p.out.push_str("use ");
                p.comp_use(usage);
            }
        });
    }

    pub(super) fn provided(&mut self, provided: &'a Provided) {
        put!(self, "{}(", self.program.comps[provided.comp].path);
        self.commas(&provided.props, |p, (cell, value)| {
            p.cell_of(provided.comp, *cell);
            p.out.push_str(": ");
            p.code(value);
        });
        self.out.push(')');
    }
}
