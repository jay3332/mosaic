//! What some kinds of views have besides what all have: fields, pictures, icons, scrolls and layers; and the argument `theme`.

use mosaic_abi::{Anchor, Axis, EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::style::{Layer, Style};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{Attr, Conversion, Expr, ExprKind, Node, Program, Ty};

use super::attrs::{Found, Host};
use super::component::Bound;
use super::element::{self, boolean, case, constant, has};
use super::events::Listener;
use super::html::{Element, NodeRef, Part};
use super::plan::UseIx;
use crate::Entry;
use crate::code::{Gen, Want, in_step};
use crate::css::Pair;
use crate::js::tree::{Binary, Prop, StmtKind as Js};
use crate::js::{self, Name, Stmt, Var};
use crate::runtime::Part as Of;

/// `inputmode` and `autocomplete` of the cases of `InputKind`.
pub(crate) const INPUT_KINDS: [(&str, &str); 24] = [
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
    ("", "username"),
    ("", "given-name"),
    ("", "family-name"),
    ("", "organization"),
    ("", "address-line1"),
    ("", "address-level2"),
    ("", "address-level1"),
    ("", "postal-code"),
    ("", "country-name"),
    ("", "cc-name"),
    ("numeric", "cc-number"),
    // Digits alone have no `/` on some phones.
    ("", "cc-exp"),
    ("numeric", "cc-csc"),
];

/// An owner, and the bits that say that the theme is another one there.
pub(super) type Around = (Var, u32);

/// Whether a `Scroll` may only go sideways.
pub(super) fn can_be_sideways(style: &Style) -> bool {
    let axis = constant(style, PropId::Axis).and_then(case);
    has(style, PropId::Axis) && axis.is_none_or(|axis| axis == Axis::Horizontal as u32)
}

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
            NodeKind::Image if host.element.is_live => self.live_picture(style, layer, host),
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
                self.hears(Listener::Scrolls);
                if can_be_sideways(style) && self.options.entry != crate::Entry::Tests {
                    self.uses(Of::SIDEWAYS);
                    self.hears(Listener::Sideways);
                }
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
                if let Some(state) = self.in_step(node) {
                    let n = self.node_var(&host.scroller);
                    self.once(vec![Stmt::expr(js::Expr::call(state, vec![n], node.span))]);
                } else {
                    self.position(node, style, layer, host);
                    if let Some(f) = self.handler_for(&node.handlers, EventId::Scroll) {
                        let n = self.node_var(&host.scroller);
                        let on = self.call("onScroll", vec![n, f], node.span);
                        self.once(vec![Stmt::expr(on)]);
                    }
                }
                if let Some(f) = self.handler_for(&node.handlers, EventId::Pull) {
                    let n = self.node_var(&host.scroller);
                    let on = self.call("onPull", vec![n, f], node.span);
                    self.once(vec![Stmt::expr(on)]);
                }
            }
            _ => {}
        }
    }

    /// A picture that can move, in an element that stays.
    fn live_picture(&mut self, style: &Style, layer: &Layer<'p>, host: &Host) {
        let Some(found) = self.found(style, layer, PropId::Source) else {
            return;
        };
        let (stmts, value, bits) = found.parts();
        let n = self.node_var(&host.outer);
        let show = self.of_runtime(if host.is_over {
            "showLive"
        } else {
            "paintLive"
        });
        self.set_when_new(stmts, value, bits, None, |value| {
            js::Expr::call(show, vec![n.clone(), value], Span::default())
        });
        if host.is_over {
            // The element with the frames is that of the player, whose sound may go on without the view.
            let owner = self.frame().owner;
            self.frame().is_owner = true;
            let leave = self.call("leaveView", vec![n], Span::default());
            let leave = js::Func::arrow(Vec::new(), vec![Stmt::expr(leave)]);
            let undo = self.call("undo", vec![owner.into(), leave.into()], Span::default());
            self.once_owned(vec![Stmt::expr(undo)]);
        }
    }

    /// What keeps a `Scroll` in step with others, if that is all that its `position` is for.
    fn in_step(&self, node: &Node) -> Option<js::Expr> {
        let (cell, _) = in_step::bound(self.program, node)?;
        let is_it = self.facts.in_step.contains(&(self.current_comp(), cell));
        is_it.then(|| self.cells().read(cell))
    }

    /// `position` of a `Scroll`: its parts are one value.
    fn position(&mut self, node: &'p Node, style: &Style, layer: &Layer<'p>, host: &Host) {
        if !has(style, PropId::ScrollGoal) {
            return;
        }
        let (mut stmts, mut values, mut bits) = (Vec::new(), Vec::new(), 0);
        for prop in [
            PropId::ScrollGoal,
            PropId::ScrollX,
            PropId::ScrollY,
            PropId::ScrollName,
            PropId::ScrollAlign,
        ] {
            let Some(found) = self.found(style, layer, prop) else {
                return;
            };
            let (before, value, more) = found.parts();
            stmts.extend(before);
            values.push(value);
            bits |= more;
        }
        let args = vec![self.node_var(&host.scroller)];
        let made = self.call("placeScroll", args, node.span);
        let set = |f| js::Expr::call(f, vec![js::Expr::Array(values)], Span::default());
        if bits == 0 {
            stmts.push(Stmt::expr(set(made)));
            self.once(stmts);
        } else {
            let place = self.var("place");
            self.make(Stmt::constant(place, made));
            stmts.push(Stmt::expr(set(place.into())));
            self.piece(bits, stmts);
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
        self.hears(Listener::Input);
        if host.element.is_multiline {
            self.hears(Listener::Key);
        }
        let input = elements.last_mut().expect("a field has an element");
        for prop in [
            P::Placeholder,
            P::Secure,
            P::Input,
            P::ReadOnly,
            P::MaxLength,
            P::EnterSubmits,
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
                // With one line, Enter submits anyway.
                (P::EnterSubmits, _) if !host.element.is_multiline => {}
                (P::EnterSubmits, Found::Constant(js::Expr::Bool(submits))) => {
                    if submits {
                        self.uses(Of::SENDS);
                        input.set("enterkeyhint", "send");
                    }
                }
                (prop, found) => {
                    let (stmts, value, bits) = found.parts();
                    let n = self.node_var(&input.node);
                    match prop {
                        P::MaxLength => self.uses(Of::LIMIT),
                        P::EnterSubmits => self.uses(Of::SENDS),
                        _ => {}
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
                        P::EnterSubmits => {
                            let hint =
                                js::Expr::cond(value, js::Expr::str("send"), js::Expr::str(""));
                            js::Expr::assign(n.member("enterKeyHint"), hint)
                        }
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
        self.selection(style, layer, host);
    }

    /// `selection` of a field: its parts are one value.
    fn selection(&mut self, style: &Style, layer: &Layer<'p>, host: &Host) {
        if !has(style, PropId::SelectionStart) {
            return;
        }
        self.uses(Of::SELECTION);
        self.hears(Listener::Selection);
        let (mut stmts, mut bits) = (Vec::new(), 0);
        let mut args = vec![self.node_var(&host.inner)];
        for prop in [
            PropId::SelectionStart,
            PropId::SelectionEnd,
            PropId::CaretFirst,
        ] {
            let found = self.found(style, layer, prop);
            let (before, value, more) =
                found.map_or((Vec::new(), js::Expr::Undefined, 0), Found::parts);
            stmts.extend(before);
            args.push(value);
            bits |= more;
        }
        let set = self.call("setSelection", args, Span::default());
        stmts.push(Stmt::expr(set));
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
            let say = match self.options.entry {
                Entry::Parts(_) => "sayNew",
                _ => "announce",
            };
            let announce = self.call(say, args, Span::default());
            self.once(vec![Stmt::expr(announce)]);
        }
    }

    fn open_layer(&mut self, node: &'p Node, style: &Style, layer: &Layer<'p>, host: &Host) {
        self.uses(Of::LAYER);
        self.hears(Listener::Layers);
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
            let value = if prop == PropId::Anchor {
                self.caret_apart(value, &mut props)
            } else {
                value
            };
            let may_be_pointer = match value {
                js::Expr::Num(n) => n == f64::from(Anchor::Pointer as u8),
                _ => true,
            };
            let may_be_caret = prop == PropId::Anchor
                && !matches!(value, js::Expr::Num(_))
                && mentions_caret(self.program);
            if may_be_caret {
                self.uses(Of::CARET);
                self.hears(Listener::AtCaret);
            }
            if bits == 0 && !may_be_caret {
                self.once(std::mem::take(&mut stmts));
                props.push(Prop::Named(Name::new(name), value));
            } else {
                props.push(Prop::Named(Name::new(name), js::Expr::int(0)));
                later.push((stmts, name, value, bits));
            }
            if prop == PropId::Anchor && may_be_pointer {
                self.uses(Of::POINTER);
                self.hears(Listener::Outside);
            }
        }
        // Nobody gets into a tooltip, and nothing is in front of it.
        let is_tooltip =
            Self::is_hint(style) && constant(style, PropId::Hidden).and_then(boolean) == Some(true);
        if !is_tooltip || has(style, PropId::Z) {
            self.uses(Of::STACK);
        }
        // A tooltip takes no keys, and no press beside it does anything to it.
        if is_modal != Some(false) && has(style, PropId::Modal) {
            self.uses(Of::MODAL);
            self.hears(Listener::Key);
            // The page around must not hear of a press that began in here, which only `onPointed` knows.
            if matches!(self.options.entry, crate::Entry::Parts(_)) {
                self.hears(Listener::Outside);
            }
        }
        if let Some(f) = self.handler_for(&node.handlers, EventId::Dismiss) {
            self.uses(Of::DISMISS);
            self.hears(Listener::Key);
            self.hears(Listener::Outside);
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
                if name == "_anchor" && self.runtime.parts.has(Of::CARET) {
                    let anchor = || Self::member(at, "_anchor");
                    let caret = js::Expr::int(Anchor::Caret as i64);
                    let is = js::Expr::binary(Binary::Eq, anchor(), caret);
                    let note = js::Expr::assign(Self::member(at, "_caret"), is);
                    let below = js::Expr::int(Anchor::Below as i64);
                    let place = Stmt::expr(js::Expr::assign(anchor(), below));
                    stmts.push(Stmt::new(Js::If(note, vec![place], Vec::new())));
                }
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

    /// To the runtime, a layer at the caret is one below its parent that knows of the caret.
    fn caret_apart(&mut self, anchor: js::Expr, props: &mut Vec<Prop>) -> js::Expr {
        let caret = f64::from(Anchor::Caret as u8);
        let below = js::Expr::int(Anchor::Below as i64);
        let name = Prop::Named(Name::new("_caret"), js::Expr::Bool(true));
        match anchor {
            js::Expr::Num(n) if n == caret => {
                self.uses(Of::CARET);
                self.hears(Listener::AtCaret);
                props.push(name);
                below
            }
            other => other,
        }
    }

    /// A layer that is only there while the pointer rests on what is around it, which is `parent`, or not known if it is the outermost view of a block.
    /// `make` gives its views.
    pub(super) fn hint(
        &mut self,
        parent: Option<&NodeRef>,
        make: impl FnOnce(&mut Self) -> Vec<Part>,
    ) -> Option<Part> {
        self.uses(Of::LAYER);
        self.hears(Listener::Hints);
        self.hears(Listener::Layers);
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
        let roots = &plan.roots(comp).all;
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
        let fixed = self.fixed_theme(attr);
        let is_known = match (fixed, html) {
            (Some(part), Some(html)) => {
                html.set("data-theme", &part.name(self.program));
                true
            }
            _ => false,
        };
        if self.view_facts().laid.is_needed {
            let n = (!is_known).then(|| self.node_var(&host.outer));
            return self.lay_theme(bits, stmts, theme, n);
        }
        let theme = self.stable_in(&mut stmts, "theme", theme);
        let n = self.node_var(&host.outer);
        let mut set = Vec::new();
        if !is_known {
            let to = self.call("setTheme", vec![n, theme.clone()], Span::default());
            set.push(Stmt::expr(to));
        }
        self.provide_theme(bits, stmts, theme, set);
    }

    /// The argument `theme` of a call, for the styles of the element that is the root of the component, which can have its `own`. Its code counts where the call is, and not
    /// in the theme that it gives.
    pub(super) fn theme_of_root(
        &mut self,
        attrs: &'p [Attr],
        own: &'p [Attr],
        host: &Host,
        around: Around,
    ) {
        let Some(attr) = theme_among(attrs) else {
            return;
        };
        if theme_among(own).is_some_and(|own| self.fixed_theme(own).is_some()) {
            // That lies on this one, and doesn't change.
            return;
        }
        if self.view_facts().laid.is_needed {
            let at = self.frame().owner;
            let n = self.node_var(&host.outer);
            let show = self.call("showTheme", vec![at.into(), n], Span::default());
            return self.once(vec![Stmt::expr(show)]);
        }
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
            if self.view_facts().laid.is_needed {
                self.lay_theme(bits, stmts, theme, None);
                return around;
            }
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

    /// What the part of an argument `theme` has, if it is always the same.
    fn fixed_theme(&mut self, attr: &Attr) -> Option<Pair> {
        let id = constant_theme(&attr.value.expr)?;
        self.view_facts().laid.fixed(mosaic_ir::ThemeId(id))
    }

    /// The same as [`Self::provide_theme`] in a program with themes that look at what is around them. `node` shows it, if that isn't in its HTML.
    fn lay_theme(
        &mut self,
        bits: u32,
        mut stmts: Vec<Stmt>,
        theme: js::Expr,
        node: Option<js::Expr>,
    ) {
        self.uses(Of::THEME);
        let _ = self.new_owner();
        let p = self.frame().owner;
        self.frame().theme_bits |= bits;
        let lay = self.call("layTheme", vec![p.into(), theme.clone()], Span::default());
        let show = node.map(|n| self.call("showTheme", vec![p.into(), n], Span::default()));
        let show = show.map(Stmt::expr);
        if bits == 0 {
            stmts.push(Stmt::expr(lay));
            stmts.extend(show);
            return self.when_new(stmts);
        }
        let change = self.changing_var("setTo");
        self.make(Stmt::variable(change, None));
        let mut first = vec![Stmt::expr(js::Expr::assign(change.into(), lay))];
        first.extend(show);
        let again = js::Expr::call(change.into(), vec![theme], Span::default());
        let test = self.is_new();
        stmts.push(Stmt::new(Js::If(test, first, vec![Stmt::expr(again)])));
        self.loud_piece(bits, stmts);
    }

    /// The cells that a theme depends on, and what computes it.
    fn theme_value(&mut self, attr: &'p Attr) -> (u32, Vec<Stmt>, js::Expr) {
        if self.view_facts().laid.is_needed
            && let Some(part) = self.fixed_theme(attr)
        {
            return (0, Vec::new(), self.theme_pair(part));
        }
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

    // Links

    /// Whether the program has places of its own: routes, or anything that asks the router.
    pub(super) fn has_places(&self) -> bool {
        (self.program.app.as_ref()).is_some_and(|app| !app.routes.is_empty())
            || self.members.push.is_some()
    }

    /// A link that stays in the program goes through its router, if it has one.
    pub(super) fn goes_inside(&mut self, host: &Host) {
        let program = self.program;
        let Some((id, service)) = program.library_service("router") else {
            return;
        };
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
        let roots = plan.roots(plan.uses[id].usage.comp);
        roots.all.iter().any(|(node, calls)| {
            has(&plan.nodes[*node].style, PropId::Id) || calls.iter().any(has_id)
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

/// Whether a layer of the program can be at the caret, if its anchor isn't always the same.
fn mentions_caret(program: &Program) -> bool {
    struct Search<'p>(&'p Program, bool);
    impl Visitor for Search<'_> {
        fn expr(&mut self, e: &Expr) {
            let is_anchor = |ty| match self.0.types.get(ty) {
                Ty::Enum(id, _) => self.0.enums[*id].name.as_str() == "Anchor",
                _ => false,
            };
            self.1 |= case(e) == Some(Anchor::Caret as u32) && is_anchor(e.ty);
            walk::walk_expr(self, e);
        }
    }
    let mut search = Search(program, false);
    for comp in &program.comps {
        search.component(comp);
    }
    for func in &program.funcs {
        walk::walk_func(&mut search, func);
    }
    search.1
}
