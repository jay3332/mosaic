//! Handlers of nodes and components, and what the page listens to for them, by section 9 of the runtime's README.

use mosaic_abi::{EventId, NodeKind};
use mosaic_base::Span;
use mosaic_ir::{ExprKind, FuncBody, FuncId, Handler, HandlerEvent, Program, TypeTable};

use super::html::NodeRef;
use super::silent::sends;
use super::space::is_boxless;
use crate::code::{Gen, Want};
use crate::js::tree::{Binding, FuncKind, Prop, StmtKind as Js};
use crate::js::walk::{Visit, read};
use crate::js::{self, Name, Stmt, Var};

/// Something that the page listens to. In the order in which they are added.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(in crate::code) enum Listener {
    Click,
    DoubleClick,
    ContextMenu,
    Pointer,
    PointerDown,
    Hover,
    Focus,
    /// What a field with the focus chooses in a list elsewhere.
    Chosen,
    Key,
    MouseDown,
    /// Keys and presses of commands. It hears them after [`Self::Key`] and [`Self::MouseDown`].
    Commands,
    /// Presses in a layer at the caret of a field, which keeps the focus.
    AtCaret,
    Input,
    /// What is selected in a field.
    Selection,
    Outside,
    Layers,
    Hints,
    Springs,
    /// Keys that nobody has used. It hears them after [`Self::Key`].
    Scrolls,
    /// Tab, before it goes on: it can get to what only goes sideways.
    Sideways,
    /// Keys that are let go, and a focus that has left the view that has used one. It hears of the focus after [`Self::Focus`].
    Release,
    /// Which item of a focus group had the focus last, and the keys that lead into a row. It hears them after [`Self::Commands`].
    Groups,
    /// Browsers would carry links, pictures and selections themselves.
    Carry,
    Paste,
}

impl Listener {
    /// Types of events with the functions of the runtime that take them.
    pub(super) const fn table(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Click => &[("click", "onClick")],
            Self::DoubleClick => &[("dblclick", "onDoubleClick")],
            Self::ContextMenu => &[("contextmenu", "onContextMenu")],
            Self::Pointer => &[
                ("pointermove", "onPointerMove"),
                ("pointerup", "onPointerUp"),
                ("pointercancel", "onPointerCancel"),
            ],
            Self::PointerDown => &[("pointerdown", "onPointerDown")],
            Self::Hover => &[
                ("pointerover", "onPointerOver"),
                ("pointerout", "onPointerOut"),
            ],
            Self::Focus => &[("focusin", "onFocusIn"), ("focusout", "onFocusOut")],
            Self::Chosen => &[("focusin", "sayChosen")],
            Self::Key => &[("keydown", "onKeyDown")],
            Self::MouseDown => &[("mousedown", "onMouseDown")],
            Self::Commands => &[("keydown", "onCommandKey"), ("mousedown", "onCommandPress")],
            // Added twice, a listener is still called once.
            Self::AtCaret => &[("mousedown", "onCommandPress")],
            Self::Selection => &[("selectionchange", "onSelect")],
            Self::Input => &[("input", "onInput"), ("compositionend", "onComposed")],
            Self::Hints => &[
                ("pointerover", "onHint"),
                ("pointerout", "onHint"),
                ("pointerdown", "onHint"),
                ("focusin", "onHint"),
                ("focusout", "onHint"),
            ],
            Self::Springs => &[("transitionrun", "onTransition")],
            Self::Scrolls => &[("keydown", "onScrollKey"), ("mousedown", "onPressed")],
            Self::Sideways => &[
                ("keydown", "stopSideways"),
                ("readystatechange", "stopSideways"),
            ],
            // The window that loses the keyboard is heard, too.
            Self::Release => &[
                ("keyup", "onKeyUp"),
                ("focusin", "onKeysMoved"),
                ("focusout", "onKeysMoved"),
            ],
            Self::Groups => &[("focusin", "onGroupFocus"), ("keydown", "onGroupKey")],
            Self::Carry => &[("dragstart", "onDragStart")],
            Self::Paste => &[("paste", "onPaste")],
            // These don't go through `on`.
            Self::Outside | Self::Layers => &[],
        }
    }
}

/// What a handler of a node is.
pub(super) enum Kind {
    /// A property of the element, with what its argument is made of.
    Property(&'static str, Argument),
    /// `f(element, handler)`
    Call(&'static str),
    /// It belongs to something else than the element.
    Other,
}

pub(super) enum Argument {
    /// None is given.
    Nothing,
    /// `pointer(event, element)`
    Pointer,
    /// `hitOf(event, element)`, for a thing in space
    Hit,
    /// `dragIn(drag, element)`, for one
    Drag3D,
    /// `keyData(event)`
    Key,
    /// What the runtime gives is the argument already.
    Same,
}

pub(super) const fn kind(event: EventId) -> Kind {
    use Argument::{Key, Nothing, Pointer, Same};
    use EventId as E;
    match event {
        E::Click => Kind::Property("_click", Pointer),
        E::DoubleClick => Kind::Property("_double", Pointer),
        E::LongPress => Kind::Property("_hold", Pointer),
        E::ContextMenu => Kind::Property("_menu", Pointer),
        E::PointerDown => Kind::Property("_down", Pointer),
        E::PointerMove => Kind::Property("_move", Pointer),
        E::PointerUp => Kind::Property("_up", Pointer),
        E::PointerCancel => Kind::Property("_cancel", Pointer),
        E::Hover => Kind::Property("_hover", Same),
        E::Drag => Kind::Property("_drag", Same),
        E::Key => Kind::Property("_key", Key),
        E::KeyUp => Kind::Property("_release", Same),
        E::Focus => Kind::Property("_focus", Nothing),
        E::Blur => Kind::Property("_blur", Nothing),
        E::Change => Kind::Property("_change", Same),
        E::SelectionChange => Kind::Property("_select", Same),
        E::Submit => Kind::Property("_submit", Same),
        E::Increment => Kind::Property("_more", Nothing),
        E::Decrement => Kind::Property("_less", Nothing),
        E::Paste => Kind::Property("_paste", Same),
        E::Wheel => Kind::Call("onWheel"),
        E::Drop => Kind::Call("onDrop"),
        E::Shortcut => Kind::Call("hearKeys"),
        E::HasShortcut => Kind::Call("askKeys"),
        _ => Kind::Other,
    }
}

/// Whether a handler says if it has used the event.
pub(super) fn gives_answer(program: &Program, handler: FuncId) -> bool {
    program.funcs[handler].ret == TypeTable::BOOL
}

impl<'p> Gen<'p> {
    /// Notes that the page has to listen for something.
    pub(super) fn hears(&mut self, listener: Listener) {
        let site = self.site();
        for (_, function) in listener.table() {
            self.asks.note(function, site);
        }
        if listener == Listener::Click {
            self.asks.note("onRepeat", site);
        }
        self.views.listeners.insert(listener);
    }

    /// The page has to know what has the focus.
    pub(in crate::code) fn hears_of_focus(&mut self) {
        self.uses(crate::runtime::Part::FOCUS);
        self.hears(Listener::Focus);
    }

    /// Notes that the page has to listen for an event. `is_button` if the browser clicks the element for keys.
    pub(super) fn listen(&mut self, event: EventId, is_button: bool) {
        use EventId as E;
        use Listener as L;
        let found: &[L] = match event {
            E::Click if is_button => &[L::Click],
            E::Click => &[L::Click, L::Key],
            E::DoubleClick => &[L::DoubleClick],
            E::ContextMenu | E::LongPress => &[L::ContextMenu, L::PointerDown, L::Pointer],
            E::PointerDown | E::PointerMove | E::PointerUp | E::PointerCancel | E::Drag => {
                &[L::PointerDown, L::Pointer]
            }
            E::Hover => &[L::Hover],
            E::Focus | E::Blur => &[L::Focus],
            E::Key | E::Submit | E::Increment | E::Decrement | E::Dismiss => &[L::Key],
            // The runtime remembers it when a handler of `key` has used it.
            E::KeyUp => &[L::Key, L::Release],
            E::Shortcut | E::HasShortcut => &[L::Commands],
            E::Paste => &[L::Paste],
            _ => &[],
        };
        for listener in found {
            self.hears(*listener);
        }
        use crate::runtime::Part;
        match event {
            E::Drag => self.uses(Part::DRAG),
            E::LongPress | E::ContextMenu => self.uses(Part::HOLD),
            E::Increment | E::Decrement => self.uses(Part::STEPS),
            E::KeyUp => self.uses(Part::RELEASE),
            // Not every browser says that a view has lost the focus because it was disabled.
            E::Focus | E::Blur => self.uses(Part::FOCUS),
            _ => {}
        }
    }

    /// The function of a handler, with the parameters of the program.
    pub(super) fn plain_handler(&mut self, id: FuncId) -> js::Func {
        if !matches!(self.program.funcs[id].body, FuncBody::Expr(_)) {
            return self.wrapper(id);
        }
        let owner = Some(self.owner());
        let mut f = self.function(id, &[], owner);
        if f.kind == FuncKind::Generator {
            // It belongs to the instance from its start, and nobody waits for it.
            let params: Vec<Var> = (f.params.iter())
                .filter_map(|(param, _)| match param {
                    Binding::Var(var) => Some(*var),
                    _ => None,
                })
                .collect();
            let given = params
                .iter()
                .map(|var| self.var(self.script.vars.name(*var).as_str()));
            let given: Vec<Var> = given.collect();
            let args = given.iter().map(|var| (*var).into()).collect();
            let steps = js::Expr::call(f.into(), args, Span::default());
            let o = self.owner();
            let start = self.call("start", vec![o, steps], Span::default());
            f = js::Func::arrow(given, vec![Stmt::expr(start)]);
        }
        f
    }

    /// The function that a component is given for one of its events.
    pub(super) fn event_function(&mut self, handler: &'p Handler) -> js::Expr {
        let id = handler.func;
        // `on change: change` hands on the function.
        if let Some(event) = self.forwards(id) {
            return self.body.cells.event(event);
        }
        self.plain_handler(id).into()
    }

    /// The event of the component that a handler does nothing but send on, with the same arguments.
    fn forwards(&self, id: FuncId) -> Option<u32> {
        let (event, args) = sends(self.program, id)?;
        let is_same = args.len() == self.program.funcs[id].params as usize
            && args.iter().enumerate().all(
                |(i, arg)| matches!(arg.kind, ExprKind::Local(local) if local.0 as usize == i),
            );
        // An event with a name of its own in the way of effects would lose its check for removed instances, which only async code needs.
        is_same.then_some(event)
    }

    /// A handler for a node: `(event, element) => …`.
    pub(super) fn node_handler(&mut self, id: FuncId, argument: &Argument) -> js::Func {
        let mut f = self.plain_handler(id);
        if f.params.is_empty() {
            return f;
        }
        let (e, n) = (self.var("e"), self.var("n"));
        let value = match argument {
            Argument::Same => return f,
            Argument::Nothing => js::Expr::Undefined,
            Argument::Pointer => self.call("pointer", vec![e.into(), n.into()], Span::default()),
            Argument::Hit => self.call("hitOf", vec![e.into(), n.into()], Span::default()),
            Argument::Drag3D => self.call("dragIn", vec![e.into(), n.into()], Span::default()),
            Argument::Key => self.call("keyData", vec![e.into()], Span::default()),
        };
        let (binding, _) = f.params.remove(0);
        if let Binding::Var(var) = binding
            && !uses(&f.body, var)
        {
            return f;
        }
        let first = Stmt::new(Js::Let(js::tree::Let::Const, vec![(binding, Some(value))]));
        f.body.insert(0, first);
        f.params.push((Binding::Var(e), None));
        if matches!(
            argument,
            Argument::Pointer | Argument::Hit | Argument::Drag3D
        ) {
            f.params.push((Binding::Var(n), None));
        }
        f
    }

    /// Sets the handlers of a node. `has` tells for which events there are some already, which run before.
    pub(super) fn handlers(
        &mut self,
        handlers: &'p [Handler],
        (node, of): (&NodeRef, NodeKind),
        is_button: bool,
        has: &dyn Fn(EventId) -> bool,
    ) {
        for handler in handlers {
            let HandlerEvent::Scene(event) = handler.event else {
                continue;
            };
            if event == EventId::Click && self.silent().contains(&handler.func) {
                continue;
            }
            let n = js::Expr::from(node.var(&mut self.script.vars));
            if self.program.is_for_carried(handler) {
                self.take_carried(handler, n);
                continue;
            }
            self.listen(event, is_button);
            match kind(event) {
                Kind::Property(name, argument) => {
                    let argument = match (event, argument) {
                        (EventId::Drag, _) if is_boxless(of) => Argument::Drag3D,
                        (_, Argument::Pointer) if is_boxless(of) => Argument::Hit,
                        (_, argument) => argument,
                    };
                    let f = self.node_handler(handler.func, &argument);
                    let place = Self::member(n, name);
                    let value = if has(event) {
                        self.after_others(place.clone(), f, event == EventId::Key)
                    } else {
                        f.into()
                    };
                    self.once(vec![Stmt {
                        kind: Js::Expr(js::Expr::assign(place, value)),
                        at: handler.span,
                    }]);
                }
                Kind::Call(name) => {
                    let f = self.plain_handler(handler.func).into();
                    let mut args = vec![n, f];
                    let asks = match event {
                        EventId::Drop => self.program.takes(handler.func).is_asked,
                        EventId::Wheel => gives_answer(self.program, handler.func),
                        _ => false,
                    };
                    if asks {
                        args.push(js::Expr::Bool(true));
                    }
                    let call = self.call(name, args, handler.span);
                    self.once(vec![Stmt::expr(call)]);
                }
                Kind::Other => self.other_handler(handler, event, n),
            }
        }
    }

    /// A handler that comes after the one that an element has already. For keys, the first one that uses the key is the last one that gets it.
    fn after_others(&mut self, place: js::Expr, f: js::Func, is_key: bool) -> js::Expr {
        let first = self.var("before");
        self.once(vec![Stmt::constant(first, place)]);
        let own = self.var("f");
        self.once(vec![Stmt::constant(own, f.into())]);
        let (e, n) = (self.var("e"), self.var("n"));
        let args = || vec![e.into(), n.into()];
        let run = |f: Var| js::Expr::call(f.into(), args(), Span::default());
        if is_key {
            let any = js::Expr::binary(js::tree::Binary::Or, run(first), run(own));
            return js::Func::giving(vec![e, n], any).into();
        }
        js::Func::arrow(
            vec![e, n],
            vec![Stmt::expr(run(first)), Stmt::expr(run(own))],
        )
        .into()
    }

    /// Events that aren't about the element as such.
    fn other_handler(&mut self, handler: &'p Handler, event: EventId, n: js::Expr) {
        let owner = js::Expr::from(self.frame().owner);
        self.frame().is_owner = true;
        match event {
            EventId::Appear | EventId::Disappear => {
                let is_first = event == EventId::Appear;
                let f = self.plain_handler(handler.func);
                let run = if is_first {
                    f
                } else {
                    let gone = self.call("gone", vec![owner.clone(), f.into()], Span::default());
                    js::Func::arrow(Vec::new(), vec![Stmt::expr(gone)])
                };
                let mount = self.call("mount", vec![owner, run.into(), n], handler.span);
                self.once_owned(vec![Stmt::expr(mount)]);
            }
            EventId::Resize => {
                let f = self.plain_handler(handler.func);
                let f = self.with_size(f);
                let args = vec![owner, n, f];
                let watch = self.call("watchSize", args, handler.span);
                self.uses(crate::runtime::Part::SIZE);
                self.once_owned(vec![Stmt::expr(watch)]);
            }
            // Those of a `Scroll`, `Layer` or `draw` are set with what the kind has of its own.
            _ => {}
        }
    }

    /// Gives a handler that takes a size the two numbers of which the runtime makes one.
    fn with_size(&mut self, mut f: js::Func) -> js::Expr {
        if f.params.is_empty() {
            return f.into();
        }
        let (w, h) = (self.var("w"), self.var("h"));
        let size = js::Expr::Object(vec![
            Prop::Named(Name::field("width"), w.into()),
            Prop::Named(Name::field("height"), h.into()),
        ]);
        let (binding, _) = f.params.remove(0);
        let first = Stmt::new(Js::Let(js::tree::Let::Const, vec![(binding, Some(size))]));
        f.body.insert(0, first);
        f.params = vec![(Binding::Var(w), None), (Binding::Var(h), None)];
        f.into()
    }

    /// The handler for one event, if there is one, with the parameters of the program.
    pub(super) fn handler_for(
        &mut self,
        handlers: &'p [Handler],
        event: EventId,
    ) -> Option<js::Expr> {
        let wanted = HandlerEvent::Scene(event);
        let handler = handlers.iter().find(|handler| handler.event == wanted)?;
        self.listen(event, false);
        Some(self.plain_handler(handler.func).into())
    }

    /// The function that somebody listens to an event with.
    pub(in crate::code) fn event_handler(&mut self, event: u32) -> js::Expr {
        self.body.cells.event(event)
    }

    /// The value of an expression that views read.
    pub(super) fn seen(&mut self, code: &'p mosaic_ir::Code) -> js::Expr {
        let comp = self.body.cells.comp();
        self.code(comp, code, Want::Read)
    }
}

/// Whether a variable is used in some code.
pub(super) fn uses(stmts: &Vec<Stmt>, var: Var) -> bool {
    struct Search(Var, bool);
    impl Visit for Search {
        fn expr(&mut self, e: &js::Expr) {
            self.1 |= matches!(e, js::Expr::Var(var) if *var == self.0);
            read::expr(self, e);
        }
    }
    let mut search = Search(var, false);
    read::stmts(&mut search, stmts);
    search.1
}
