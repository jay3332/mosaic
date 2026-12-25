//! What some kinds of views have besides what all have: fields, pictures, icons, scrolls and layers; the argument `theme`; and transitions.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::style::{Layer, Source, Style};
use mosaic_ir::{Attr, Conversion, Expr, ExprKind, Node};

use super::attrs::{Found, Host};
use super::component::Bound;
use super::element::{self, boolean, case, constant, has};
use super::events::Listener;
use super::html::{Element, NodeRef, Part};
use super::plan::UseIx;
use crate::code::{Gen, Want};
use crate::css::{Played, ViewCss, may_go_with_parent};
use crate::js::tree::{Binary, Prop, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var, read, scope};
use crate::runtime::Part as Of;

/// `inputmode` and `autocomplete` of the cases of `InputKind`.
pub(crate) const INPUT_KINDS: [(&str, &str); 11] = [
    ("", ""),
    ("email", "email"),
    ("url", "url"),
    ("tel", "tel"),
    ("numeric", ""),
    ("decimal", ""),
    ("search", ""),
    ("", "current-password"),
    ("", "new-password"),
    ("numeric", "one-time-code"),
    ("", "name"),
];

/// An owner, and the bits that say that the theme is another one there.
pub(super) type Around = (Var, u32);

impl<'p> Gen<'p> {
    pub(super) fn node_var(&mut self, node: &NodeRef) -> js::Expr {
        node.var(&mut self.script.vars).into()
    }

    /// What a kind has of its own on its elements, before its children are made.
    pub(super) fn special(
        &mut self,
        node: &'p Node,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        elements: &mut [Element],
    ) {
        match node.kind {
            NodeKind::TextInput => self.field(style, layer, host, elements),
            NodeKind::Image => {
                let element = elements.last_mut().expect("a picture has an element");
                match self.found(style, layer, PropId::Source) {
                    Some(Found::Constant(js::Expr::Str(address))) => {
                        let address = self.address_in_page(address.as_str());
                        element.set("src", &address);
                    }
                    Some(found) => {
                        let (stmts, value, bits) = found.parts();
                        let n = self.node_var(&element.node);
                        self.set_when_new(stmts, value, bits, None, |value| {
                            js::Expr::assign(n.member("src"), value)
                        });
                    }
                    None => {}
                }
            }
            NodeKind::Scroll => {
                self.views.listeners.insert(Listener::Scrolls);
                if constant(style, PropId::StickToEnd).and_then(boolean) == Some(true) {
                    let n = self.node_var(&host.scroller);
                    let stick = self.call("stickToEnd", vec![n], node.span);
                    self.once(vec![Stmt::expr(stick)]);
                } else if constant(style, PropId::StickToEnd).is_none()
                    && let Some(found) = self.found(style, layer, PropId::StickToEnd)
                {
                    let (stmts, value, bits) = found.parts();
                    let args = vec![self.node_var(&host.scroller), js::Expr::Bool(false)];
                    let stick = self.var("stick");
                    let made = self.call("stickToEnd", args, node.span);
                    self.make(Stmt::constant(stick, made));
                    self.set_when_new(stmts, value, bits, None, |value| {
                        js::Expr::call(stick.into(), vec![value], Span::default())
                    });
                }
                if let Some(f) = self.handler_for(&node.handlers, EventId::Scroll) {
                    let n = self.node_var(&host.scroller);
                    let on = self.call("onScroll", vec![n, f], node.span);
                    self.once(vec![Stmt::expr(on)]);
                }
            }
            _ => {}
        }
    }

    /// The address of a file of the program as the HTML has it, which can be deeper than the script.
    pub(super) fn address_in_page(&self, address: &str) -> String {
        address.to_owned()
    }

    #[allow(clippy::too_many_lines, reason = "a table")]
    fn field(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, elements: &mut [Element]) {
        use PropId as P;
        self.uses(Of::FIELD);
        self.views.listeners.insert(Listener::Input);
        if host.element.is_multiline {
            self.views.listeners.insert(Listener::Key);
        }
        let input = elements.last_mut().expect("a field has an element");
        for prop in [
            P::Placeholder,
            P::Secure,
            P::Input,
            P::ReadOnly,
            P::MaxLength,
        ] {
            let Some(found) = self.found(style, layer, prop) else {
                continue;
            };
            if prop == P::Placeholder
                && !has(style, P::Label)
                && self.options.entry != crate::Entry::Tests
            {
                // Somebody who can't see the text has to know what the field is for. For tests it has no name.
                if let Found::Constant(js::Expr::Str(text)) = &found
                    && !text.as_str().is_empty()
                {
                    input.set("aria-label", text.as_str());
                }
            }
            match (prop, found) {
                (P::Placeholder, Found::Constant(js::Expr::Str(text))) => {
                    if !text.as_str().is_empty() {
                        input.set("placeholder", text.as_str());
                    }
                }
                (P::Secure, Found::Constant(js::Expr::Bool(is_secure))) => {
                    if is_secure {
                        input.set("type", "password");
                    }
                }
                (P::Input, Found::Constant(js::Expr::Num(kind))) => {
                    let (mode, fill) = INPUT_KINDS.get(kind as usize).copied().unwrap_or_default();
                    let role = if mode == "search" { "searchbox" } else { "" };
                    for (name, value) in
                        [("inputmode", mode), ("autocomplete", fill), ("role", role)]
                    {
                        if !value.is_empty() {
                            input.set(name, value);
                        }
                    }
                }
                (P::ReadOnly, Found::Constant(js::Expr::Bool(is_read_only))) => {
                    if is_read_only {
                        input.set("readonly", "");
                    }
                }
                (P::MaxLength, Found::Constant(js::Expr::Num(0.0))) => {}
                (prop, found) => {
                    let (stmts, value, bits) = found.parts();
                    let n = self.node_var(&input.node);
                    if prop == P::MaxLength {
                        self.uses(Of::LIMIT);
                    }
                    let set_kind = self.of_runtime("setInputKind");
                    self.set_when_new(stmts, value, bits, None, |value| match prop {
                        P::Placeholder => js::Expr::assign(n.member("placeholder"), value),
                        P::Secure => {
                            let kind = js::Expr::cond(
                                value,
                                js::Expr::str("password"),
                                js::Expr::str("text"),
                            );
                            js::Expr::assign(n.member("type"), kind)
                        }
                        P::Input => js::Expr::call(set_kind, vec![n, value], Span::default()),
                        P::ReadOnly => js::Expr::assign(n.member("readOnly"), value),
                        _ => js::Expr::assign(Self::member(n, "_limit"), value),
                    });
                }
            }
        }
        let (mut stmts, value, bits) = match self.found(style, layer, P::Value) {
            Some(found) => found.parts(),
            None => (Vec::new(), js::Expr::str(""), 0),
        };
        // Always set again: that takes back what the program didn't accept.
        let n = self.node_var(&host.inner);
        let set = self.call("setField", vec![n.clone(), value], Span::default());
        stmts.push(Stmt::expr(set));
        if host.element.is_multiline {
            let grow = self.call("growField", vec![n], Span::default());
            stmts.push(Stmt::expr(grow));
        }
        self.piece(bits, stmts);
    }

    /// `<path d>` of an icon, and `viewBox` around it.
    pub(super) fn icon(&mut self, style: &Style, layer: &Layer<'p>, svg: &mut Element) -> Part {
        let mut path = Element::new("path");
        if let Some(e) = constant(style, PropId::Data)
            && let ExprKind::Struct(parts) = &e.kind
        {
            let size = match self.fixed(&parts[1]) {
                js::Expr::Num(size) => crate::css::number(size),
                _ => "24".to_owned(),
            };
            svg.set("viewBox", &format!("0 0 {size} {size}"));
            path.set("d", element::text(&parts[2]).unwrap_or_default());
        } else if let Some(found) = self.found(style, layer, PropId::Data) {
            let (stmts, value, bits) = found.parts();
            let (svg, path) = (self.node_var(&svg.node), self.node_var(&path.node));
            let set = self.of_runtime("setIcon");
            self.set_when_new(stmts, value, bits, None, |value| {
                js::Expr::call(set, vec![svg, path, value], Span::default())
            });
        }
        Part::Element(path)
    }

    /// What comes after the children of a view were made.
    pub(super) fn after_children(
        &mut self,
        node: &'p Node,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
    ) {
        if let Some(usage) = &node.comp {
            self.attach(usage, &host.content, Some(style));
        }
        if node.kind == NodeKind::Layer {
            self.open_layer(node, style, layer, host);
        }
        // Assistive technology only notices changes in places that it knows already.
        if self.frame().block.0 != 0
            && let Some(live) = constant(style, PropId::Live).and_then(case)
            && live > 0
        {
            let n = self.node_var(&host.outer);
            let args = vec![n, js::Expr::Bool(live == 2)];
            let announce = self.call("announce", args, Span::default());
            self.once(vec![Stmt::expr(announce)]);
        }
    }

    fn open_layer(&mut self, node: &'p Node, style: &Style, layer: &Layer<'p>, host: &Host) {
        self.uses(Of::LAYER);
        self.views.listeners.insert(Listener::Layers);
        self.views.listeners.insert(Listener::Key);
        let n = self.node_var(&host.outer);
        let is_modal = constant(style, PropId::Modal).and_then(boolean);
        // Setting this one is a call.
        let modal = match is_modal {
            None if has(style, PropId::Modal) => self.found(style, layer, PropId::Modal),
            _ => None,
        };
        let mut props = Vec::new();
        let mut later = Vec::new();
        let numbers = [
            (PropId::Anchor, "_anchor"),
            (PropId::Gap, "_gap"),
            (PropId::Z, "_z"),
        ];
        for (prop, name) in numbers {
            let (mut stmts, value, bits) = match self.found(style, layer, prop) {
                Some(found) => found.parts(),
                None if prop == PropId::Z => continue,
                None => (Vec::new(), js::Expr::int(0), 0),
            };
            if bits == 0 {
                self.once(std::mem::take(&mut stmts));
                props.push(Prop::Named(Name::new(name), value));
            } else {
                props.push(Prop::Named(Name::new(name), js::Expr::int(0)));
                later.push((stmts, name, value, bits));
            }
            if prop == PropId::Anchor {
                self.views.listeners.insert(Listener::Outside);
            }
        }
        if let Some(f) = self.handler_for(&node.handlers, EventId::Dismiss) {
            props.push(Prop::Named(Name::new("_dismiss"), f));
        } else {
            props.push(Prop::Named(Name::new("_dismiss"), js::Expr::Undefined));
        }
        let open = match (&modal, is_modal) {
            (Some(_), _) => "openEither",
            (None, Some(true)) => "openModal",
            _ => "openLayer",
        };
        self.frame().is_owner = true;
        let owner = self.frame().owner;
        let at = if later.is_empty() && modal.is_none() {
            js::Expr::Object(props)
        } else {
            let at = self.var("at");
            self.make(Stmt::constant(at, js::Expr::Object(props)));
            for (mut stmts, name, value, bits) in later {
                let set = js::Expr::assign(Self::member(at, name), value);
                stmts.push(Stmt::expr(set));
                if name == "_z" {
                    let order = self.call("orderLayers", Vec::new(), node.span);
                    stmts.push(Stmt::expr(order));
                }
                self.piece(bits, stmts);
            }
            if let Some(found) = modal {
                let (stmts, value, bits) = found.parts();
                let args = vec![n.clone(), at.into()];
                let set = self.call("setModal", args, node.span);
                self.set_when_new(stmts, value, bits, None, |value| match set {
                    js::Expr::Call(mut call) => {
                        call.args.push(value);
                        js::Expr::Call(call)
                    }
                    other => other,
                });
            }
            at.into()
        };
        let open = self.call(open, vec![owner.into(), n, at], node.span);
        // The values that are set later have to be there when the layer opens, which is after the layout.
        self.once_owned(vec![Stmt::expr(open)]);
    }

    /// A layer that is only there while the pointer rests on what is around it, which is `parent`, or not known if it is the outermost view of a block.
    /// `make` gives its views.
    pub(super) fn hint(
        &mut self,
        parent: Option<&NodeRef>,
        make: impl FnOnce(&mut Self) -> Vec<Part>,
    ) -> Option<Part> {
        self.uses(Of::LAYER);
        self.views.listeners.insert(Listener::Hints);
        self.views.listeners.insert(Listener::Layers);
        let block = self.frame().block;
        let maker = self.maker_of(block, Bound::default(), |g, b| {
            let parts = make(g);
            g.finish_parts(b, parts)
        });
        self.frame().is_owner = true;
        let owner = self.frame().owner;
        let (name, at, part) = match parent {
            Some(parent) => ("hint", self.node_var(parent), None),
            None => {
                let at = NodeRef::default();
                ("hintNear", self.node_var(&at), Some(Part::Marker(at)))
            }
        };
        let hint = self.call(name, vec![owner.into(), at, maker.func], Span::default());
        let r = self.made("r", hint);
        if maker.uses != 0 {
            let mut stmts = Vec::new();
            self.up_to(r, &mut stmts);
            let d = self.changed_cells();
            let args = vec![r.into(), Self::member(r, "_v"), d];
            let choose = self.call("choose", args, Span::default());
            stmts.push(Stmt::expr(choose));
            self.loud_piece(maker.uses, stmts);
        }
        part
    }

    /// Whether the root of a component is always such a layer.
    pub(super) fn is_hint_comp(&mut self, comp: mosaic_ir::CompId) -> bool {
        let plan = self.plan();
        let roots = plan.roots(comp);
        !roots.is_empty() && (roots.iter()).all(|(id, _)| Self::is_hint(&plan.nodes[*id].style))
    }

    /// Whether a node is such a layer.
    pub(super) fn is_hint(style: &Style) -> bool {
        constant(style, PropId::HoverOnly).and_then(boolean) == Some(true)
    }

    // Direction and themes

    /// The argument `direction` of a node or a call. What reads it has it from a context: see `direction.rs` in `mosaic_ir`.
    pub(super) fn direction_attribute(
        &mut self,
        attrs: &'p [Attr],
        host: &Host,
        html: Option<&mut Element>,
    ) {
        let attr = attrs.iter().find(|attr| attr.prop == PropId::Direction);
        let Some(attr) = attr.filter(|_| !self.program.is_left_to_right()) else {
            return;
        };
        self.uses(Of::WAYS);
        if let (Some(way), Some(html)) = (constant_direction(&attr.value.expr), html) {
            if let Some(way) = way {
                html.set("dir", way);
            }
            return;
        }
        let bits = self.bits_of(&attr.value);
        let comp = self.body.cells.comp();
        let (mut stmts, way) = self.apart(|g| g.code(comp, &attr.value, Want::Keep));
        let n = self.node_var(&host.outer);
        let set = self.call("setDirection", vec![n, way], Span::default());
        stmts.push(Stmt::expr(set));
        self.piece(bits, stmts);
    }

    /// The argument `theme` of a node. Everything that follows belongs to an owner that has it.
    pub(super) fn theme_of(&mut self, node: &'p Node, host: &Host, html: Option<&mut Element>) {
        let Some(attr) = theme_among(&node.attrs) else {
            return;
        };
        let (bits, mut stmts, theme) = self.theme_value(attr);
        let fixed = constant_theme(&attr.value.expr);
        let is_known = match (fixed, html) {
            (Some(id), Some(html)) => {
                let name = self.program.themes[mosaic_ir::ThemeId(id)].name;
                html.set("data-theme", name.as_str());
                true
            }
            _ => false,
        };
        let theme = self.stable_in(&mut stmts, "theme", theme);
        let n = self.node_var(&host.outer);
        let mut set = Vec::new();
        if !is_known {
            let to = self.call("setTheme", vec![n, theme.clone()], Span::default());
            set.push(Stmt::expr(to));
        }
        self.provide_theme(bits, stmts, theme, set);
    }

    /// The argument `theme` of a call, for the styles of the element that is the root of the component. Its code counts where the call is, and not
    /// in the theme that it gives.
    pub(super) fn theme_of_root(&mut self, attrs: &'p [Attr], host: &Host, around: Around) {
        let Some(attr) = theme_among(attrs) else {
            return;
        };
        let inside = self.go_to(around);
        let (bits, mut stmts, theme) = self.theme_value(attr);
        self.go_to(inside);
        let n = self.node_var(&host.outer);
        let set = self.call("setTheme", vec![n, theme], Span::default());
        stmts.push(Stmt::expr(set));
        self.piece(bits, stmts);
    }

    /// The same for the code of the component, its arguments, and everything that it shows. Gives where the call is.
    pub(super) fn theme_of_use(&mut self, attrs: &'p [Attr]) -> Around {
        let around = (self.frame().owner, self.frame().theme_bits);
        if let Some(attr) = theme_among(attrs) {
            let (bits, mut stmts, theme) = self.theme_value(attr);
            let theme = self.stable_in(&mut stmts, "theme", theme);
            self.provide_theme(bits, stmts, theme, Vec::new());
        }
        around
    }

    /// Lets everything that follows belong to another owner, and count with its theme. Gives the one before.
    pub(super) fn go_to(&mut self, to: Around) -> Around {
        let frame = self.frame();
        let before = (frame.owner, frame.theme_bits);
        (frame.owner, frame.theme_bits) = to;
        before
    }

    /// The cells that a theme depends on, and what computes it.
    fn theme_value(&mut self, attr: &'p Attr) -> (u32, Vec<Stmt>, js::Expr) {
        let bits = self.bits_of(&attr.value);
        let comp = self.body.cells.comp();
        let (stmts, theme) = self.apart(|g| g.code(comp, &attr.value, Want::Keep));
        (bits, stmts, theme)
    }

    /// Makes an owner that has a theme. `set` is what else has to be done whenever it is another one.
    fn provide_theme(&mut self, bits: u32, mut stmts: Vec<Stmt>, theme: js::Expr, set: Vec<Stmt>) {
        self.uses(Of::THEME);
        let _ = self.new_owner();
        let p = self.frame().owner;
        self.frame().theme_bits |= bits;
        let provide = self.call(
            "provideTheme",
            vec![p.into(), theme.clone()],
            Span::default(),
        );
        if bits == 0 {
            stmts.push(Stmt::expr(provide));
            stmts.extend(set);
            self.when_new(stmts);
            return;
        }
        let change = self.changing_var("setTo");
        self.make(Stmt::variable(change, None));
        let first = Stmt::expr(js::Expr::assign(change.into(), provide));
        let again = js::Expr::call(change.into(), vec![theme], Span::default());
        let test = self.is_new();
        stmts.push(Stmt::new(Js::If(
            test,
            vec![first],
            vec![Stmt::expr(again)],
        )));
        stmts.extend(set);
        self.loud_piece(bits, stmts);
    }

    /// The value in something that can stand several times, which the statements declare if they have to.
    fn stable_in(&mut self, stmts: &mut Vec<Stmt>, name: &str, value: js::Expr) -> js::Expr {
        if self.can_repeat(&value) {
            return value;
        }
        let var = self.var(name);
        stmts.push(Stmt::constant(var, value));
        var.into()
    }

    // Motion

    /// `enter`, `exit`, `animate` and `shared`.
    pub(super) fn motions(&mut self, css: &ViewCss, style: &Style, layer: &Layer<'p>, host: &Host) {
        let mut moves = false;
        for (played, name) in [
            (&css.enter, "_enter"),
            (&css.exit, "_exit"),
            (&css.animate, "_motion"),
        ] {
            let Some(played) = played else { continue };
            moves |= name == "_motion";
            self.uses(match name {
                "_enter" => Of::ENTER,
                "_exit" => Of::EXIT,
                _ => Of::PLACES,
            });
            let n = self.node_var(&host.outer);
            let to = Self::member(n.clone(), name);
            match played {
                Played::Script { text, with_parent } => {
                    if text.contains("_spring:[") && name == "_motion" {
                        self.views.listeners.insert(Listener::Springs);
                    }
                    let value = self.played(text, name);
                    self.once(vec![Stmt::expr(js::Expr::assign(to, value))]);
                    if *with_parent && name == "_exit" {
                        self.goes_with_parent(n);
                    }
                }
                Played::Slot(slot) => {
                    if let (Source::Code { expr, .. }, "_exit") =
                        (self.slot(layer, *slot).0.source, name)
                        && may_go_with_parent(expr)
                    {
                        self.goes_with_parent(n.clone());
                    }
                    let usual = (name != "_motion").then(|| self.usual_motion(name));
                    let (stmts, value, bits) = self.slot_with(layer, *slot);
                    let (more, value) = self.apart(|g| g.stable("v", value));
                    let is_none = js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Undefined);
                    let made = match usual {
                        Some(usual) => {
                            self.call("transitionOf", vec![value, usual], Span::default())
                        }
                        None => {
                            self.views.listeners.insert(Listener::Springs);
                            self.call("motionOf", vec![value], Span::default())
                        }
                    };
                    let value = js::Expr::cond(is_none, js::Expr::Undefined, made);
                    let mut stmts = stmts;
                    stmts.extend(more);
                    stmts.push(Stmt::expr(js::Expr::assign(to, value)));
                    if name == "_exit" && bits != 0 {
                        // The runtime does it once more when the view leaves, because no piece runs any more then.
                        let goes = Self::member(n, "_goes");
                        let work = js::Func::arrow(Vec::new(), stmts);
                        self.once(vec![Stmt::expr(js::Expr::assign(
                            goes.clone(),
                            work.into(),
                        ))]);
                        let call = js::Expr::call(goes, Vec::new(), Span::default());
                        stmts = vec![Stmt::expr(call)];
                    }
                    self.piece(bits, stmts);
                }
            }
        }
        if has(style, PropId::Shared) {
            self.share_place(style, layer, host, moves);
        }
    }

    /// The `exit` of a node can run together with what is around it.
    fn goes_with_parent(&mut self, n: js::Expr) {
        self.uses(Of::DEEP);
        let args = vec![js::Expr::str("data-leave"), js::Expr::str("")];
        let set = js::Expr::method(n, "setAttribute", args);
        self.once(vec![Stmt::expr(set)]);
    }

    /// `shared: name`
    fn share_place(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, moves: bool) {
        let Some(found) = self.found(style, layer, PropId::Shared) else {
            return;
        };
        self.uses(Of::SHARED);
        let n = self.node_var(&host.outer);
        let motion = if moves {
            Self::member(n.clone(), "_motion")
        } else {
            self.usual_motion("_enter")
        };
        self.frame().is_owner = true;
        let owner = self.frame().owner;
        let (mut stmts, name, bits) = found.parts();
        let share = self.call("shareView", vec![n, name, motion], Span::default());
        if bits == 0 {
            let gone = self.call("gone", vec![owner.into(), share], Span::default());
            stmts.push(Stmt::expr(gone));
            self.once_owned(stmts);
            return;
        }
        let end = self.changing_var("end");
        self.make(Stmt::variable(end, None));
        let stop = js::Expr::Call(Box::new(js::tree::Call {
            callee: end.into(),
            args: Vec::new(),
            optional: true,
            at: Span::default(),
        }));
        stmts.insert(0, Stmt::expr(stop));
        stmts.push(Stmt::expr(js::Expr::assign(end.into(), share)));
        self.piece(bits, stmts);
        let call = js::Expr::call(end.into(), Vec::new(), Span::default());
        let f = js::Func::arrow(Vec::new(), vec![Stmt::expr(call)]);
        let gone = self.call("gone", vec![owner.into(), f.into()], Span::default());
        self.once_owned(vec![Stmt::expr(gone)]);
    }

    /// The motion of the theme for transitions that don't say their own.
    fn usual_motion(&mut self, name: &str) -> js::Expr {
        let token = if name == "_exit" {
            "motion.exit"
        } else {
            "motion.enter"
        };
        let program = self.program;
        let value = crate::css::named_token(program, token)
            .and_then(|token| program.themes.raw.first()?.values.get(token));
        let text = match value {
            Some(value) => crate::css::motion_script(value),
            None => "{_ease:'linear',_ms:0,_wait:0,_spring:void 0}".to_owned(),
        };
        self.played(&text, "motion")
    }

    /// Something for the runtime, given as text, which equal ones share.
    fn played(&mut self, text: &str, name: &str) -> js::Expr {
        if let Some(var) = self.views.scripts.get(text) {
            return (*var).into();
        }
        let var = self.var(name.trim_start_matches('_'));
        self.views.scripts.insert(text.to_owned(), var);
        let mut e = read::own_expression(text, &mut self.script.vars)
            .unwrap_or_else(|(_, what)| panic!("{text}: {what}"));
        scope::resolve(&mut e, &std::collections::HashMap::new(), &self.script.vars);
        self.constant_item(var, e);
        var.into()
    }

    // Links

    /// Whether the program has places of its own: routes, or anything that asks the router.
    pub(super) fn has_places(&self) -> bool {
        (self.program.app.as_ref()).is_some_and(|app| !app.routes.is_empty())
            || FromOutside::Push.find(self.program).is_some()
    }

    /// A link that stays in the program goes through its router, if it has one.
    pub(super) fn goes_inside(&mut self, host: &Host) {
        let program = self.program;
        let mut services = program.services.iter_enumerated();
        let found = services.find(|(_, service)| service.name.as_str() == "router");
        let Some((id, service)) = found else { return };
        let push = service.methods.iter().position(|method| {
            super::super::short_name(program.funcs[*method].name.as_str()) == "push"
        });
        let Some(push) = push else { return };
        self.uses(Of::ROUTER);
        let name = super::super::short_name(program.funcs[service.methods[push]].name.as_str());
        let place = self.var("place");
        let router = self.service_of(id);
        let call = js::Expr::call(
            router.named(Name::field(name)),
            vec![place.into()],
            Span::default(),
        );
        let f = js::Func::arrow(vec![place], vec![Stmt::expr(call)]);
        let n = self.node_var(&host.inner);
        let set = js::Expr::assign(Self::member(n, "_go"), f.into());
        self.once(vec![Stmt::expr(set)]);
    }

    /// Whether this component looks for views by their `id`.
    pub(super) fn uses_ids(&mut self) -> bool {
        let comp = self.current_comp();
        self.view_facts().asks_focus.has(comp)
    }

    /// Whether a component looks for views by their `id`, and the root of one that it uses can have one.
    pub(super) fn claims_root(&mut self, id: UseIx) -> bool {
        let plan = self.plan();
        if !self.view_facts().asks_focus.has(plan.uses[id].comp) {
            return false;
        }
        let has_id = |use_id: &UseIx| {
            let outer = plan.uses[*use_id].outer.as_ref();
            outer.is_some_and(|(_, style)| has(style, PropId::Id))
        };
        let mut roots = plan.roots(plan.uses[id].usage.comp).into_iter();
        roots.any(|(node, calls)| {
            has(&plan.nodes[node].style, PropId::Id) || calls.iter().any(has_id)
        })
    }

    /// `rootOf(n, o)`: the root of a component that this one uses, if [`Self::claims_root`].
    pub(super) fn claim_root(&mut self, id: UseIx, node: js::Expr) -> Option<Stmt> {
        self.claims_root(id).then(|| {
            let args = vec![node, self.owner()];
            Stmt::expr(self.call("rootOf", args, Span::default()))
        })
    }
}

/// The attribute `dir` for a direction that is written down, or `None` in it for that of what is around the view.
fn constant_direction(e: &Expr) -> Option<Option<&'static str>> {
    match &e.kind {
        ExprKind::None => Some(None),
        ExprKind::Some(inner) | ExprKind::Convert(Conversion::Wrap, inner) => {
            constant_direction(inner)
        }
        ExprKind::Variant(case, _) => Some(Some(if *case == 0 { "ltr" } else { "rtl" })),
        _ => None,
    }
}

fn theme_among(attrs: &[Attr]) -> Option<&Attr> {
    attrs.iter().find(|attr| attr.prop == PropId::Theme)
}

/// The number of a theme that is always the same.
fn constant_theme(e: &Expr) -> Option<u32> {
    match &element::bare(e).kind {
        ExprKind::Const(mosaic_ir::Const::Int(id)) => u32::try_from(*id).ok(),
        _ => None,
    }
}
