//! Attributes: what a view is and says to assistive technology, whether it can have the focus, and where it leads.

use mosaic_abi::{Address, NodeKind, PropId, Sticky};
use mosaic_base::Span;
use mosaic_ir::Ty;
use mosaic_ir::style::{Layer, Source, Style, StyleValue};

use super::attrs::{Found, Host};
use super::element::{self, bare};
use super::html::Element;
use crate::code::Gen;
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt};
use crate::runtime;

/// What an entry of a menu is that is checked or can be.
const CHECKED_ENTRY: &str = "menuitemcheckbox";

/// An attribute with the property of the DOM that sets it, if it has one.
struct Attribute {
    html: &'static str,
    dom: Option<&'static str>,
}

const fn dom(html: &'static str, dom: &'static str) -> Attribute {
    Attribute {
        html,
        dom: Some(dom),
    }
}

const fn plain(html: &'static str) -> Attribute {
    Attribute { html, dom: None }
}

/// The value of something for which ARIA has none. The runtime for tests reads it.
const VALUE: &str = "data-value";

impl<'p> Gen<'p> {
    /// Attributes, and what the program does with them.
    #[allow(clippy::too_many_lines, reason = "a table")]
    pub(super) fn meaning(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        mut html: Option<&mut Element>,
    ) {
        use PropId as P;
        let words = |words: &[&str]| -> js::Expr {
            js::Expr::Array(
                (words.iter())
                    .map(|word| match *word {
                        "" => js::Expr::Null,
                        word => js::Expr::str(word),
                    })
                    .collect(),
            )
        };
        const STATES: &[&str] = &["", "false", "true", "mixed"];
        let named =
            (host.element.role_with_name(host.kind)).filter(|_| element::has(style, P::Label));
        // ARIA knows texts for values only for what has a number. For others the value is their description, and tests see by the empty attribute that it is
        // one. What a `combobox` says is written in it, so its value is only for tests.
        let describes = matches!(
            host.element.role.or(named),
            Some("img" | "group" | "columnheader")
        ) && element::has(style, P::ValueText)
            && !element::has(style, P::Hint);
        // An entry that opens something opens a menu, also in a bar of menus.
        let opens = host.element.role == Some("menuitem") && element::has(style, P::Expanded);
        let fixed = [(VALUE, "", describes), ("aria-haspopup", "menu", opens)];
        for (name, value, _) in fixed.into_iter().filter(|(.., is_set)| *is_set) {
            match &mut html {
                Some(html) => html.set(name, value),
                None => {
                    let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                    let args = vec![js::Expr::str(name), js::Expr::str(value)];
                    let set = js::Expr::method(n, "setAttribute", args);
                    self.once(vec![Stmt::expr(set)]);
                }
            }
        }
        if host.element.sets_click && layer.events.contains(mosaic_abi::EventId::Click) {
            let n = js::Expr::from(host.outer.var(&mut self.script.vars));
            let mut stmts = Vec::new();
            if !element::has(style, P::Role) && host.role.is_none() {
                let button = js::Expr::str("button");
                stmts.push(Stmt::expr(if host.element.asks_role {
                    self.call("setRole", vec![n.clone(), button], Span::default())
                } else {
                    let args = vec![js::Expr::str("role"), button];
                    js::Expr::method(n.clone(), "setAttribute", args)
                }));
            }
            if !element::has(style, P::Focusable) {
                stmts.push(Stmt::expr(js::Expr::assign(
                    n.member("tabIndex"),
                    js::Expr::int(0),
                )));
            }
            self.once(stmts);
        }
        // Whether it can have the focus, if that changes and it has a `tab_index`, which comes last.
        let mut focusable = None;
        let mut is_left_out = false;
        for prop in [
            P::Id,
            P::Role,
            P::Label,
            P::Hint,
            P::ValueText,
            P::Checked,
            P::Selected,
            P::Expanded,
            P::Disabled,
            P::Live,
            P::Hidden,
            P::Inert,
            P::Level,
            P::Focusable,
            P::TabIndex,
        ] {
            if prop == P::Role && !host.element.sets_role && !(host.is_made && host.role.is_none())
            {
                continue;
            }
            if prop == P::TabIndex && !host.element.can_have_focus() {
                continue;
            }
            let Some(mut found) = self.found(style, layer, prop) else {
                continue;
            };
            // Both are one attribute, so what changes whether it can have the focus also says where it comes.
            if prop == P::Focusable && element::has(style, P::TabIndex) {
                match found {
                    Found::Computed { .. } => {
                        focusable = Some(found);
                        continue;
                    }
                    Found::Constant(js::Expr::Bool(false)) => is_left_out = true,
                    Found::Constant(_) => continue,
                }
            }
            if prop == P::TabIndex && is_left_out {
                continue;
            }
            // What isn't a control can't have the focus then, not even by `focus.to`, so it goes to what is inside.
            let may_go = !host.element.has_own_focus()
                && (focusable.is_some()
                    || prop == P::Focusable && matches!(found, Found::Computed { .. }));
            if may_go {
                self.uses(runtime::Part::SOMETIMES);
            }
            let without = || {
                if may_go {
                    js::Expr::Null
                } else {
                    js::Expr::int(-1)
                }
            };
            if let Some(Found::Computed {
                mut stmts,
                value: can,
                mut bits,
            }) = focusable.take()
            {
                let at = match found {
                    Found::Constant(at) => at,
                    Found::Computed {
                        stmts: more,
                        value,
                        bits: others,
                    } => {
                        stmts.extend(more);
                        bits |= others;
                        js::Expr::binary(Binary::Else, value, js::Expr::int(0))
                    }
                };
                let value = js::Expr::cond(can, at, without());
                found = Found::Computed { stmts, value, bits };
            }
            let ty = self.type_of(style, layer, prop);
            let is_bool = ty.is_some_and(|ty| matches!(self.types.get(ty), Ty::Bool));
            let element = &host.element;
            let attribute = match prop {
                P::Id => dom("id", "id"),
                P::Role => plain("role"),
                P::Label if host.is_img() => dom("alt", "alt"),
                P::Label => dom("aria-label", "ariaLabel"),
                P::Hint => plain("aria-description"),
                P::ValueText if describes => plain("aria-description"),
                P::ValueText if element.role == Some("combobox") => plain(VALUE),
                P::ValueText => dom("aria-valuetext", "ariaValueText"),
                P::Checked if element.is_button() => dom("aria-pressed", "ariaPressed"),
                P::Checked => dom("aria-checked", "ariaChecked"),
                P::Selected => {
                    let selector = element.selected();
                    self.views.has_choices |=
                        matches!(element.role, Some("option" | "treeitem" | "row"));
                    if selector == "[aria-selected=true]" {
                        dom("aria-selected", "ariaSelected")
                    } else {
                        dom("aria-current", "ariaCurrent")
                    }
                }
                P::Expanded => dom("aria-expanded", "ariaExpanded"),
                P::Disabled if element.has_disabled || host.kind == NodeKind::TextInput => {
                    dom("disabled", "disabled")
                }
                P::Disabled => dom("aria-disabled", "ariaDisabled"),
                P::Live => dom("aria-live", "ariaLive"),
                P::Hidden => dom("aria-hidden", "ariaHidden"),
                P::Inert => dom("inert", "inert"),
                P::Level => dom("aria-level", "ariaLevel"),
                _ => dom("tabindex", "tabIndex"),
            };
            // ARIA has a role of its own for entries of a menu that can be checked. In others it doesn't allow the attribute.
            let is_entry = prop == P::Checked && element.role == Some("menuitem");
            let named = named.filter(|_| prop == P::Label);
            let setter = match prop {
                P::Role if element.asks_role => Some("setRole"),
                P::Checked if element.asks_role => Some("setPressed"),
                // Lists say that several of their entries can be chosen, which only these know.
                P::Checked if matches!(element.role, Some("option" | "treeitem")) => {
                    Some("setChosen")
                }
                _ => None,
            };
            let setter = setter.map(|name| self.of_runtime(name));
            // Whoever calls the component can say one of them, and it the other.
            if element.asks_role
                && setter.is_some()
                && let Found::Constant(value) = found
            {
                found = Found::Computed {
                    stmts: Vec::new(),
                    value,
                    bits: 0,
                };
            }
            // What the property of the DOM gets for a value of the program.
            let is_native = matches!(attribute.html, "disabled" | "inert");
            let convert = |g: &mut Self, value: js::Expr| -> js::Expr {
                let or_null = |value: js::Expr, text: &str| {
                    js::Expr::cond(value, js::Expr::str(text), js::Expr::Null)
                };
                match prop {
                    P::Role => {
                        let names = element.role_words();
                        js::Expr::binary(Binary::Else, words(&names).index(value), js::Expr::Null)
                    }
                    P::Label => g.label(value, ty, host.is_img()),
                    P::Hint | P::ValueText => js::Expr::binary(Binary::Or, value, js::Expr::Null),
                    P::Checked | P::Expanded if !is_bool => {
                        let value = js::Expr::binary(Binary::Else, value, js::Expr::int(0));
                        words(STATES).index(value)
                    }
                    P::Checked | P::Expanded => value,
                    P::Selected if attribute.html == "aria-current" => {
                        let word = if element.tag == "a" { "page" } else { "true" };
                        or_null(value, word)
                    }
                    P::Selected => js::Expr::binary(Binary::Else, value, js::Expr::Bool(false)),
                    _ if is_native => value.negated().negated(),
                    P::Disabled | P::Hidden => or_null(value, "true"),
                    P::Live => {
                        let value = js::Expr::binary(Binary::Else, value, js::Expr::int(0));
                        words(&["", "polite", "assertive"]).index(value)
                    }
                    P::Focusable => js::Expr::cond(value, js::Expr::int(0), without()),
                    _ => value,
                }
            };
            let is_never = matches!(found, Found::Constant(js::Expr::Bool(false)));
            self.views.has_disabled |= prop == P::Disabled && !is_never;
            self.views.has_inert |= prop == P::Inert && !is_never;
            match found {
                Found::Constant(value) => {
                    let Some(text) = self.constant_attribute(prop, &value, is_bool, element) else {
                        continue;
                    };
                    if is_entry && let Some(html) = &mut html {
                        html.set("role", CHECKED_ENTRY);
                    }
                    let named = named.filter(|_| !matches!(&*text, "" | "\0"));
                    if let (Some(role), Some(html)) = (named, &mut html) {
                        html.set("role", role);
                    }
                    match &mut html {
                        // Its element has it by itself.
                        Some(_) if prop == P::Focusable && text == "0" || prop == P::Level => {}
                        Some(html) if prop == P::Hidden || prop == P::Label && text == "\0" => {
                            html.set("aria-hidden", "true");
                        }
                        Some(html) if text == "\0" => html.set(attribute.html, ""),
                        Some(html) => html.set(attribute.html, &text),
                        None => {
                            let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                            let (name, text) = if text == "\0" && prop == P::Label {
                                ("aria-hidden", "true")
                            } else {
                                (attribute.html, text.trim_matches('\0'))
                            };
                            let set = |name: &str, text: &str| {
                                let args = vec![js::Expr::str(name), js::Expr::str(text)];
                                Stmt::expr(js::Expr::method(n.clone(), "setAttribute", args))
                            };
                            let mut stmts = vec![set(name, text)];
                            if is_entry {
                                stmts.push(set("role", CHECKED_ENTRY));
                            }
                            stmts.extend(named.map(|role| set("role", role)));
                            self.once(stmts);
                        }
                    }
                }
                Found::Computed {
                    mut stmts,
                    value,
                    bits,
                } => {
                    let (more, value) = self.apart(|g| convert(g, value));
                    stmts.extend(more);
                    let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                    if let Some(set) = setter {
                        self.set_when_new(stmts, value, bits, None, |value| {
                            js::Expr::call(set, vec![n, value], Span::default())
                        });
                        continue;
                    }
                    // What the element says before the first change.
                    let first = (is_native && html.is_some()).then_some(js::Expr::Bool(false));
                    self.set_when_new(stmts, value, bits, first, |value| match attribute.dom {
                        Some(name) if may_go => {
                            let is_gone =
                                js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Null);
                            let remove = js::Expr::method(
                                n.clone(),
                                "removeAttribute",
                                vec![js::Expr::str(attribute.html)],
                            );
                            js::Expr::cond(is_gone, remove, js::Expr::assign(n.member(name), value))
                        }
                        Some(name) if is_entry => {
                            let is_checked = js::Expr::assign(n.clone().member(name), value);
                            let role = js::Expr::cond(
                                is_checked,
                                js::Expr::str(CHECKED_ENTRY),
                                js::Expr::str("menuitem"),
                            );
                            js::Expr::method(n, "setAttribute", vec![js::Expr::str("role"), role])
                        }
                        Some(name) => {
                            let set = js::Expr::assign(n.clone().member(name), value);
                            match named {
                                // Without a name there is no role either.
                                Some(role) => js::Expr::assign(
                                    n.member("role"),
                                    js::Expr::binary(Binary::And, set, js::Expr::str(role)),
                                ),
                                None => set,
                            }
                        }
                        None => {
                            // `null` would be a word.
                            let set = js::Expr::method(
                                n.clone(),
                                "setAttribute",
                                vec![js::Expr::str(attribute.html), value.clone()],
                            );
                            let remove = js::Expr::method(
                                n,
                                "removeAttribute",
                                vec![js::Expr::str(attribute.html)],
                            );
                            js::Expr::cond(value, set, remove)
                        }
                    });
                }
            }
            if prop == P::Id && self.uses_ids() {
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                let o = self.owner();
                self.once(vec![Stmt::expr(js::Expr::assign(n.member("_by"), o))]);
            }
        }
        if host.kind == NodeKind::Icon
            && let Some(html) = &mut html
            && !element::has(style, P::Label)
        {
            html.set("aria-hidden", "true");
        } else if host.kind == NodeKind::Icon
            && let Some(html) = &mut html
        {
            html.set("role", "img");
        } else if host.is_img() {
            if let Some(html) = &mut html
                && !element::has(style, P::Label)
            {
                html.set("alt", "");
            }
        } else if host.kind == NodeKind::Image
            && element::has(style, P::Label)
            && host.element.role.is_none()
        {
            match &mut html {
                Some(html) => html.set("role", "img"),
                None => {
                    let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                    let role = js::Expr::assign(n.member("role"), js::Expr::str("img"));
                    self.once(vec![Stmt::expr(role)]);
                }
            }
        }
        self.numbers(style, layer, host, html.as_deref_mut());
        self.keys_of_command(style, layer, host);
        self.keys_of_field(style, host);
        self.focus(style, layer, host);
        self.link(style, layer, host, html);
    }

    /// The type of a computed property.
    fn type_of(&self, style: &Style, layer: &Layer<'p>, prop: PropId) -> Option<mosaic_ir::TyId> {
        let rules = style.rules.iter().flat_map(|rule| &rule.values);
        let mut given = rules.chain(&style.base).filter(|(p, _)| *p == prop);
        given.find_map(|(_, value)| match value {
            StyleValue::Slot(index) => match self.slot(layer, *index).0.source {
                Source::Code { expr, .. } => {
                    let mut ty = expr.ty;
                    if let Ty::Optional(inner) = self.types.get(ty) {
                        ty = *inner;
                    }
                    Some(ty)
                }
                Source::SelfWidth(_) => None,
            },
            StyleValue::Const(value) => Some(bare(value.expr()).ty),
            StyleValue::Token(_) => None,
        })
    }

    /// The text of a `Label`. One that is decorative has none.
    fn label(&mut self, value: js::Expr, ty: Option<mosaic_ir::TyId>, is_image: bool) -> js::Expr {
        let none = || {
            if is_image {
                js::Expr::str("")
            } else {
                js::Expr::Null
            }
        };
        if ty.is_some_and(|ty| matches!(self.types.get(ty), Ty::Enum(..))) {
            let value = self.stable("label", value);
            // `{ _tag: 0, _0: text }`
            let text = js::Expr::Member(Box::new(value), js::Name::new("_0"), true);
            return js::Expr::binary(Binary::Or, text, none());
        }
        js::Expr::binary(Binary::Or, value, none())
    }

    /// The text of an attribute that never changes. `"\0"` is an attribute without a value, and nothing no attribute.
    fn constant_attribute(
        &self,
        prop: PropId,
        value: &js::Expr,
        is_bool: bool,
        element: &element::Element,
    ) -> Option<String> {
        use PropId as P;
        let tag = element.tag;
        let number = |value: &js::Expr| match value {
            js::Expr::Num(x) => Some(*x as usize),
            js::Expr::Bool(x) => Some(usize::from(*x)),
            _ => None,
        };
        let yes = matches!(value, js::Expr::Bool(true));
        match prop {
            P::Role => {
                let words = element.role_words();
                let word = words.get(number(value)?)?;
                (!word.is_empty()).then(|| (*word).to_owned())
            }
            P::Label => match value {
                js::Expr::Str(text) => Some(text.as_str().to_owned()),
                js::Expr::Object(props) => match props.get(1) {
                    Some(js::tree::Prop::Named(_, js::Expr::Str(text))) => {
                        Some(text.as_str().to_owned())
                    }
                    _ => Some("\0".to_owned()),
                },
                _ => None,
            },
            P::Checked | P::Expanded if is_bool => Some(yes.to_string()),
            P::Checked | P::Expanded => match number(value)? {
                1 => Some("false".to_owned()),
                2 => Some("true".to_owned()),
                3 => Some("mixed".to_owned()),
                _ => None,
            },
            P::Selected => yes.then(|| if tag == "a" { "page" } else { "true" }.to_owned()),
            P::Disabled | P::Hidden if tag == "button" && prop == P::Disabled => {
                yes.then(|| "\0".to_owned())
            }
            P::Disabled | P::Hidden => yes.then(|| "true".to_owned()),
            P::Inert => yes.then(|| "\0".to_owned()),
            P::Live => match number(value)? {
                1 => Some("polite".to_owned()),
                2 => Some("assertive".to_owned()),
                _ => None,
            },
            P::Focusable if yes => Some("0".to_owned()),
            // A control isn't a stop then.
            P::Focusable => element.can_have_focus().then(|| "-1".to_owned()),
            _ => match value {
                js::Expr::Str(text) if text.as_str().is_empty() => None,
                js::Expr::Str(text) => Some(text.as_str().to_owned()),
                js::Expr::Num(x) => Some(x.to_string()),
                _ => None,
            },
        }
    }

    /// `value_now`, `value_min` and `value_max`
    fn numbers(
        &mut self,
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
        html: Option<&mut Element>,
    ) {
        let props = [PropId::ValueNow, PropId::ValueMin, PropId::ValueMax];
        if !props.iter().any(|prop| element::has(style, *prop)) {
            return;
        }
        let mut values = Vec::with_capacity(3);
        let mut bits = 0;
        let mut stmts = Vec::new();
        for prop in props {
            values.push(match self.found(style, layer, prop) {
                None => js::Expr::int(0),
                Some(Found::Constant(value)) => value,
                Some(Found::Computed {
                    stmts: more,
                    value,
                    bits: also,
                }) => {
                    stmts.extend(more);
                    bits |= also;
                    js::Expr::binary(Binary::Else, value, js::Expr::int(0))
                }
            });
        }
        if let (Some(html), [js::Expr::Num(now), js::Expr::Num(min), js::Expr::Num(max)]) =
            (html, &*values)
        {
            if *now != 0.0 || min != max {
                for (name, x) in ["now", "min", "max"].iter().zip([now, min, max]) {
                    html.set(&format!("aria-value{name}"), &x.to_string());
                }
            }
            return;
        }
        let n = js::Expr::from(host.inner.var(&mut self.script.vars));
        let mut args = vec![n];
        args.extend(values);
        let set = self.call("setRange", args, Span::default());
        stmts.push(Stmt::expr(set));
        self.piece(bits, stmts);
    }

    /// Whether the view has a `command`, with its keys, and whether that can be done. The page says them as the system of the visitor calls them.
    fn keys_of_command(&mut self, style: &Style, layer: &Layer<'p>, host: &Host) {
        for (prop, set) in [
            (PropId::CommandKeys, "setKeys"),
            (PropId::CommandOff, "setCommandOff"),
        ] {
            let Some(found) = self.found(style, layer, prop) else {
                continue;
            };
            self.hears(super::events::Listener::Commands);
            let n = js::Expr::from(host.inner.var(&mut self.script.vars));
            let set = self.of_runtime(set);
            let (stmts, value, bits) = found.parts();
            self.set_when_new(stmts, value, bits, None, |value| {
                js::Expr::call(set, vec![n, value], Span::default())
            });
        }
    }

    /// Whether the handler for `key` is on a component that is a text field.
    fn keys_of_field(&mut self, style: &Style, host: &Host) {
        if element::has(style, PropId::FieldKeys) {
            let n = js::Expr::from(host.inner.var(&mut self.script.vars));
            let set = js::Expr::assign(n.member("_types"), js::Expr::Bool(true));
            self.once(vec![Stmt::expr(set)]);
        }
    }

    /// `autofocus` and `focus_group`, and what can cover the view with the focus
    fn focus(&mut self, style: &Style, layer: &Layer<'p>, host: &Host) {
        self.views.has_heads |= match element::constant(style, PropId::Sticky) {
            Some(sticky) => {
                matches!(self.fixed(sticky), js::Expr::Num(n) if n == f64::from(Sticky::Top as u8))
            }
            None => element::has(style, PropId::Sticky),
        };
        match self.found(style, layer, PropId::Autofocus) {
            None | Some(Found::Constant(js::Expr::Bool(false))) => {}
            Some(found) => {
                self.uses(runtime::Part::FOCUS);
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                let focus = Stmt::expr(self.call("autofocus", vec![n], Span::default()));
                let (mut stmts, test) = match found {
                    Found::Constant(value) => (Vec::new(), value),
                    Found::Computed { stmts, value, .. } => (stmts, value),
                };
                if matches!(test, js::Expr::Bool(true)) {
                    stmts.push(focus);
                } else {
                    stmts.push(Stmt::new(Js::If(test, vec![focus], Vec::new())));
                }
                self.once(stmts);
            }
        }
        if let Some(found) = self.found(style, layer, PropId::FocusGroup) {
            self.uses(runtime::Part::GROUP);
            self.hears(super::events::Listener::Key);
            self.hears(super::events::Listener::Groups);
            let n = js::Expr::from(host.outer.var(&mut self.script.vars));
            let (stmts, value, bits) = found.parts();
            // The cases of `Axis` are what the runtime counts with, and `none` is no group.
            self.set_when_new(stmts, value, bits, None, |value| {
                let group = match value {
                    js::Expr::Num(_) => value,
                    js::Expr::Null => js::Expr::Undefined,
                    value => js::Expr::binary(Binary::Else, value, js::Expr::Undefined),
                };
                js::Expr::assign(n.member("_group"), group)
            });
        }
    }

    /// `href`
    fn link(&mut self, style: &Style, layer: &Layer<'p>, host: &Host, html: Option<&mut Element>) {
        let Some(found) = self.found(style, layer, PropId::Href) else {
            return;
        };
        let is_anchor = host.element.tag == "a";
        if matches!(&found, Found::Constant(js::Expr::Str(href)) if Address::read(href.as_str()).is_none())
        {
            return;
        }
        // Browsers follow an `<a>` by themselves. Whether the script has to know of it is decided when everything is there: see `hear_links`.
        self.views.has_links = true;
        let site = self.site();
        self.asks.note(runtime::Part::LINK.name(), site);
        if !is_anchor {
            self.uses(runtime::Part::OPENS);
        }
        match found {
            Found::Constant(js::Expr::Str(href)) => {
                let Some(place) = Address::read(href.as_str()) else {
                    return;
                };
                let is_inside = matches!(place, Address::Inside(_));
                match html {
                    Some(html) if is_anchor => {
                        let base = self.options.base_path.trim_end_matches('/');
                        let there = href.as_str().trim();
                        // A part of this page is the same wherever the program lives.
                        let there = if is_inside && !there.starts_with('#') {
                            format!("{base}{there}")
                        } else {
                            there.to_owned()
                        };
                        html.set("href", &there);
                    }
                    _ => {
                        self.views.sets_links = true;
                        let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                        let args = vec![n, js::Expr::Str(href)];
                        let set = self.call("setLink", args, Span::default());
                        self.once(vec![Stmt::expr(set)]);
                    }
                }
                if is_inside {
                    self.goes_inside(host);
                }
            }
            found => {
                let (stmts, value, bits) = found.parts();
                let value = js::Expr::binary(Binary::Else, value, js::Expr::str(""));
                let n = js::Expr::from(host.inner.var(&mut self.script.vars));
                self.views.sets_links = true;
                // Without an address, nothing else lets it have the focus or says that it is a link.
                let is_all = host.element.is_link_stop && host.element.picks == 0;
                let set = self.of_runtime("setLink");
                let has_role = element::has(style, PropId::Role) || host.role.is_some();
                let stops = is_all.then(|| js::Expr::int(if has_role { 1 } else { 2 }));
                self.set_when_new(stmts, value, bits, None, |value| {
                    let args = [n, value].into_iter().chain(stops).collect();
                    js::Expr::call(set, args, Span::default())
                });
                self.goes_inside(host);
            }
        }
    }
}

/// `background-color` as `backgroundColor`
pub(super) fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut is_start = false;
    for c in name.chars() {
        match c {
            '-' => is_start = true,
            c if std::mem::take(&mut is_start) && !out.is_empty() => {
                out.extend(c.to_uppercase());
            }
            c => out.push(c),
        }
    }
    // `-webkit-…` begins with a capital letter there, which the DOM takes in both forms.
    out
}
