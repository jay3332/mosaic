//! What belongs to an element without being one: gestures, and what fills a `layout`, a `draw` or a platform view. Each is an instance like those of
//! components, made by a function that also gets the element: `(up, el, …properties, …events) => instance`.

use mosaic_abi::{EventId, PropId};
use mosaic_base::{Span, Symbol};
use mosaic_ir::style::Style;
use mosaic_ir::{CellId, CompId, CompKind, CompUse, FuncId, Handler, HandlerEvent};

use super::element::{case, constant};
use super::events::{Argument, Kind, kind};
use super::html::NodeRef;
use crate::code::Gen;
use crate::js::tree::{Binary, Prop, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var};
use crate::runtime::Part as Of;

impl<'p> Gen<'p> {
    /// Gestures of a view, whose handlers run before its own.
    pub(super) fn gestures(&mut self, gestures: &'p [CompUse], node: &NodeRef) {
        for gesture in gestures {
            self.attach(gesture, node, None);
        }
    }

    /// Makes the instance of something that belongs to an element.
    pub(super) fn attach(&mut self, usage: &'p CompUse, node: &NodeRef, style: Option<&Style>) {
        if let CompKind::Platform(impls) = &self.program.comps[usage.comp].kind
            && (self.options.entry == crate::Entry::Tests || class_for_web(impls).is_none())
        {
            // An empty box with its label.
            return;
        }
        self.frame().is_owner = true;
        let call = self.use_values(usage);
        let maker = self.component_maker(usage.comp);
        let owner = self.frame().owner;
        let n = self.node_var(node);
        let mut args = vec![owner.into(), n];
        if let Some(style) = style
            && matches!(self.program.comps[usage.comp].kind, CompKind::Layout(_))
        {
            args.push(js::Expr::int(fixed_sides(style)));
        }
        args.extend(call.args);
        while matches!(args.last(), Some(js::Expr::Undefined)) {
            args.pop();
        }
        let made = js::Expr::call(maker.into(), args, usage.span);
        // `focus.to` in a gesture looks for a view of this component.
        let is_gesture = matches!(
            self.program.comps[usage.comp].kind,
            CompKind::Gesture { .. }
        );
        let asks = is_gesture && self.view_facts().asks_focus.has(usage.comp);
        let here = asks.then(|| self.owner());
        if call.set.is_empty() || call.bits == 0 {
            let mut stmts = call.before;
            stmts.push(Stmt::expr(match here {
                Some(here) => js::Expr::assign(made.member("_for"), here),
                None => made,
            }));
            self.when_new(stmts);
            return;
        }
        let g = self.changing_var("g");
        self.make(Stmt::variable(g, None));
        let mut stmts = Vec::new();
        self.up_to(g, &mut stmts);
        stmts.extend(call.before);
        let mut first = vec![Stmt::expr(js::Expr::assign(g.into(), made))];
        if let Some(here) = here {
            first.push(Stmt::expr(js::Expr::assign(Self::member(g, "_for"), here)));
        }
        let again = js::Expr::call(Self::member(g, "_p"), call.set, usage.span);
        let test = self.is_new();
        stmts.push(Stmt::new(Js::If(test, first, vec![Stmt::expr(again)])));
        self.loud_piece(call.bits, stmts);
    }

    /// The function that makes such an instance.
    pub(super) fn attached(&mut self, comp: CompId) -> js::Func {
        let program = self.program;
        let [up, o, el] = ["up", "o", "n"].map(|name| self.var(name));
        let outer = self.open(comp, o);
        let mut params = vec![up, el];
        let fixed = matches!(program.comps[comp].kind, CompKind::Layout(_)).then(|| {
            let fixed = self.var("fixed");
            params.push(fixed);
            fixed
        });
        let gesture = matches!(program.comps[comp].kind, CompKind::Gesture { .. }).then(|| {
            let g = self.var("g");
            self.body.cells.set_dress(g);
            g
        });
        let (_, set) = self.declare_members(comp, up, &mut params);
        self.out.extend(set);
        match &program.comps[comp].kind {
            CompKind::Gesture { phase, phases } => {
                let g = gesture.expect("it was made");
                self.gesture(g, el, *phase, phases);
            }
            CompKind::Layout(func) => {
                let fixed = fixed.expect("it was made");
                self.again(o, "arranging", vec![el.into(), fixed.into()], *func);
            }
            CompKind::Draw(func) => match program.comps[comp].pixel {
                Some(pixel) => self.shading(o, el, comp, pixel),
                None => self.again(o, "drawing", vec![el.into()], *func),
            },
            CompKind::Platform(impls) => {
                let class = class_for_web(impls).expect("others have no instance");
                self.platform_view(o, el, comp, class);
            }
            CompKind::View | CompKind::Service => unreachable!("those have a maker of their own"),
        }
        self.declare_functions();
        self.declare_watches(comp);
        self.finish_theme();
        self.out.push(Stmt::new(Js::Return(Some(o.into()))));
        let stmts = self.close(outer);
        js::Func::arrow(params, stmts)
    }

    /// `o._u = platformView(o, el, "MapView", package.default, give, events)`
    fn platform_view(&mut self, o: Var, el: Var, comp: CompId, class: &str) {
        let of = &self.program.comps[comp];
        let class = self.foreign_class(class);
        let give = self.given_properties(comp);
        let events = self.foreign_events(comp);
        let name = js::Expr::str(of.name.as_str());
        let args = vec![o.into(), el.into(), name, class, give, events];
        let made = self.call("platformView", args, Span::default());
        let set = js::Expr::assign(Self::member(o, "_u"), made);
        self.declare_functions();
        self.out.push(Stmt::expr(set));
    }

    /// `const again = drawing(el, paint)`, which runs again when a cell that `paint` reads has changed.
    fn again(&mut self, o: Var, function: &'static str, mut args: Vec<js::Expr>, func: FuncId) {
        let paint = self.member_func(func).expect("a function of the instance");
        self.declare_functions();
        args.push(paint.into());
        self.paints_again(o, function, args, func);
    }

    /// The same for a function with these arguments.
    pub(in crate::code) fn paints_again(
        &mut self,
        o: Var,
        function: &'static str,
        args: Vec<js::Expr>,
        func: FuncId,
    ) {
        let bits = self.bits_of_function(func);
        let made = self.call(function, args, self.program.funcs[func].span);
        if bits == 0 {
            self.out.push(Stmt::expr(made));
            return;
        }
        let again = self.var("again");
        self.out.push(Stmt::constant(again, made));
        let d = self.var("d");
        let test = js::Expr::binary(Binary::BitAnd, d.into(), js::Expr::int(bits.into()));
        let call = Stmt::expr(js::Expr::call(again.into(), Vec::new(), Span::default()));
        let update = js::Func::arrow(
            vec![d],
            vec![Stmt::new(Js::If(test, vec![call], Vec::new()))],
        );
        let set = js::Expr::assign(Self::member(o, "_u"), update.into());
        self.out.push(Stmt::expr(set));
    }

    /// `const g = { _el, _down, … }`: what a gesture does with each event depends on the phase that it is in.
    fn gesture(&mut self, g: Var, el: Var, phase: CellId, phases: &'p [Vec<Handler>]) {
        let claimed = std::mem::take(&mut self.views.can_claim);
        let mut events: Vec<EventId> = Vec::new();
        for handler in phases.iter().flatten() {
            if let HandlerEvent::Scene(event) = handler.event
                && !events.contains(&event)
            {
                events.push(event);
            }
        }
        if !events.contains(&EventId::PointerCancel) {
            events.push(EventId::PointerCancel);
        }
        self.uses(Of::CLAIM);
        let mut props = vec![Prop::Named(Name::new("_el"), el.into())];
        let mut others = Vec::new();
        for event in events {
            self.listen(event, false);
            let (name, argument) = match kind(event) {
                Kind::Property(name, argument) => (name, argument),
                _ if event == EventId::Wheel => ("onPhaseWheel", Argument::Same),
                _ => {
                    self.missing("this event in a gesture");
                    continue;
                }
            };
            let [e, n] = ["e", "n"].map(|name| self.var(name));
            let is_key = event == EventId::Key;
            let mut rest: Vec<Stmt> = Vec::new();
            for (i, handlers) in phases.iter().enumerate().rev() {
                let mut then = Vec::new();
                for handler in handlers {
                    if handler.event != HandlerEvent::Scene(event) {
                        continue;
                    }
                    let f = self.node_handler(handler.func, &argument);
                    let f = self.save("f", f.into());
                    let run = js::Expr::call(f, vec![e.into(), n.into()], handler.span);
                    then.push(if is_key {
                        let leave = Stmt::new(Js::Return(Some(js::Expr::Bool(true))));
                        Stmt::new(Js::If(run, vec![leave], Vec::new()))
                    } else {
                        Stmt::expr(run)
                    });
                }
                if !then.is_empty() {
                    let here = self.body.cells.read(phase);
                    let test = js::Expr::binary(Binary::Eq, here, js::Expr::int(i as i64));
                    rest = vec![Stmt::new(Js::If(test, then, rest))];
                }
            }
            if event == EventId::PointerCancel && phases.len() > 1 {
                // Without a press of its own, it begins again.
                let holding = self.call("holding", vec![g.into()], Span::default());
                let first = js::Expr::assign(self.body.cells.read(phase), js::Expr::int(0));
                rest.push(Stmt::new(Js::If(
                    holding.negated(),
                    vec![Stmt::expr(first)],
                    Vec::new(),
                )));
            }
            let pointer = matches!(
                event,
                EventId::PointerDown
                    | EventId::PointerMove
                    | EventId::PointerUp
                    | EventId::PointerCancel
            );
            if pointer {
                if !rest.is_empty() {
                    let f = js::Func::arrow(vec![e, n], rest);
                    props.push(Prop::Named(Name::new(name), f.into()));
                }
                continue;
            }
            if event == EventId::Wheel {
                // In the other phases it is for the views around.
                let listens = |handlers: &Vec<Handler>| {
                    (handlers.iter()).any(|handler| handler.event == HandlerEvent::Scene(event))
                };
                let here = (phases.iter().enumerate())
                    .filter(|(_, handlers)| listens(handlers))
                    .map(|(i, _)| {
                        let here = self.body.cells.read(phase);
                        js::Expr::binary(Binary::Eq, here, js::Expr::int(i as i64))
                    });
                let here = here.reduce(|a, b| js::Expr::binary(Binary::Or, a, b));
                let here = js::Func::giving(Vec::new(), here.expect("a phase has it"));
                let f = js::Func::arrow(vec![e, n], rest);
                let args = vec![el.into(), f.into(), here.into()];
                let call = self.call(name, args, Span::default());
                others.push(Stmt::expr(call));
                continue;
            }
            // The rest goes to the element, before its own.
            let place = Self::member(el, name);
            let own = self.var("own");
            others.push(Stmt::constant(own, place.clone()));
            let after = js::Expr::Call(Box::new(js::tree::Call {
                callee: own.into(),
                args: vec![e.into(), n.into()],
                optional: true,
                at: Span::default(),
            }));
            rest.push(if is_key {
                Stmt::new(Js::Return(Some(after)))
            } else {
                Stmt::expr(after)
            });
            let f = js::Func::arrow(vec![e, n], rest);
            others.push(Stmt::expr(js::Expr::assign(place, f.into())));
        }
        self.declare_functions();
        self.out.push(Stmt::constant(g, js::Expr::Object(props)));
        let list = Self::member(el, "_gestures");
        let all = js::Expr::Assign(
            Some(Binary::Or),
            Box::new((list, js::Expr::Array(Vec::new()))),
        );
        let push = js::Expr::method(all, "push", vec![g.into()]);
        self.out.push(Stmt::expr(push));
        self.out.extend(others);
        if self.views.can_claim {
            let may = self.call("mayClaim", vec![el.into()], Span::default());
            self.out.push(Stmt::expr(may));
        }
        self.views.can_claim |= claimed;
    }
}

/// The class that implements a platform view in a browser.
fn class_for_web(impls: &[(Symbol, String)]) -> Option<&str> {
    (impls.iter()).find_map(|(target, class)| (*target == "web").then_some(class.as_str()))
}

/// Which sides of a `layout` have a size of their own: 1 for the width, 2 for the height.
fn fixed_sides(style: &Style) -> i64 {
    let is_length = |prop| constant(style, prop).and_then(case) == Some(FIXED);
    i64::from(is_length(PropId::Width)) | i64::from(is_length(PropId::Height)) << 1
}

/// The case of `Extent` for a size in px.
const FIXED: u32 = 3;
