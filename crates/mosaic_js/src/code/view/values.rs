//! What code needs of views, themes and tests of views: views that are values, tokens, and functions of the library about canvases, layouts and themes.
//!
//! Each function here is called by the generator of code when it meets something of theirs.

use mosaic_base::{BitSet, Span};
use mosaic_ir::outside::FromOutside;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, Code, CompKind, CompUse, Expr, ExprKind, FuncId, ThemeId, TokenId, Ty, TyId,
};

use super::attrs::is_there;
use super::component::{Bound, Maker, Shape};
use super::facts::reads_locals;
use super::html::{self, Element, NodeRef, Part};
use super::plan::{What, address};
use crate::code::members::opened_by;
use crate::code::{Gen, Missing, Order, Want, short_name};
use crate::css::{Pair, Reading, Test};
use crate::js::tree::{Binary, Prop, StmtKind as Js};
use crate::js::{self, Item, Name, Stmt, Var};

/// What stands for an end of an expression in a slot of a style.
#[derive(Clone)]
pub(in crate::code) enum End {
    /// This, whatever the expression is.
    Fixed(js::Expr),
    /// Whether the value passes a test.
    Test(Test),
    /// The value as text, with what stands for `none` if it can be that.
    Text {
        reading: Reading,
        unset: Option<&'static str>,
    },
}

/// Whether what a component is given depends on locals of the code around it.
fn is_given_locals(usage: &CompUse) -> bool {
    usage.props.iter().any(|(_, code)| reads_locals(code))
}

impl<'p> Gen<'p> {
    /// Notes that something can't be generated.
    pub(in crate::code) fn missing(&mut self, what: &str) -> js::Expr {
        self.missing.push(Missing {
            what: what.to_owned(),
            at: self.at,
        });
        js::Expr::Undefined
    }

    /// Whether something that is known already stands for an expression, so it doesn't run.
    pub(in crate::code) fn is_settled(&self, e: &Expr) -> bool {
        matches!(self.views.ends.get(&address(e)), Some(End::Fixed(_)))
    }

    /// What stands for an expression that ends the one in a slot of a style.
    pub(in crate::code) fn end_of(&mut self, e: &'p Expr) -> Option<js::Expr> {
        let end = self.views.ends.remove(&address(e))?;
        Some(match end {
            End::Fixed(value) => value,
            End::Test(test) => {
                let value = self.value(e, Want::Read);
                if test == Test::Some {
                    return Some(is_there(value));
                }
                self.scripted(value, |v, _| test.script(v))
            }
            End::Text { reading, unset } => {
                // `Paint.solid(color)`
                if let Some(reading) = reading.of_solid()
                    && let ExprKind::Variant(0, parts) = &e.kind
                {
                    let color = self.value(&parts[0], Want::Read);
                    return Some(self.scripted(color, |v, uses| reading.script(v, uses)));
                }
                let value = self.value(e, Want::Read);
                let Some(unset) = unset else {
                    return Some(self.scripted(value, |v, uses| reading.script(v, uses)));
                };
                let value = self.stable("v", value);
                let is_none = js::Expr::binary(Binary::Eq, value.clone(), js::Expr::Undefined);
                let text = self.scripted(value, |v, uses| reading.script(v, uses));
                js::Expr::cond(is_none, js::Expr::str(unset), text)
            }
        })
    }

    // Themes

    /// Whether views can have a theme of their own, so that code has to ask where it is.
    pub(super) fn has_theme_parts(&mut self) -> bool {
        self.view_facts().has_parts
    }

    /// The value of a token in the theme in force.
    pub(in crate::code) fn token(&mut self, id: TokenId) -> js::Expr {
        if let Some(value) = self.fixed_token(id) {
            return self.fixed(&value);
        }
        let theme = self.theme_here();
        let name = self.token_name(id);
        theme.member(name)
    }

    /// The value of a token that is the same in every theme that the program can have.
    fn fixed_token(&mut self, id: TokenId) -> Option<Expr> {
        use mosaic_base::Idx;
        let facts = self.view_facts();
        let first = *facts.themes.first()?;
        (!facts.varying.contains(id.index())).then(|| self.program.themes[first].values[id].clone())
    }

    /// The theme for the code that is being generated.
    fn theme_here(&mut self) -> js::Expr {
        self.uses(crate::runtime::Part::THEME);
        self.body.cells.ask_theme();
        if !self.has_theme_parts() {
            return self.of_runtime("ownTheme").member("_v");
        }
        // Views that are in a part with a theme belong to an owner that has it.
        let owner = match self.views.frames.last() {
            Some(frame) if !self.body.is_later => frame.owner.into(),
            _ => self.owner(),
        };
        self.call("themeOf", vec![owner], Span::default())
            .member("_v")
    }

    /// What a token is called in the object of a theme.
    fn token_name(&mut self, id: TokenId) -> &'static str {
        self.views.tokens.insert(id);
        let name = self.program.tokens[id].name.as_str();
        let clean: String = (name.chars())
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        mosaic_base::Symbol::new(&format!("_{clean}")).as_str()
    }

    /// A value of a token that a style has, and the cells that it depends on.
    pub(super) fn token_here(&mut self, id: TokenId) -> (js::Expr, u32) {
        let value = self.token(id);
        let is_fixed = self.fixed_token(id).is_some();
        let bits = if is_fixed { 0 } else { self.theme_bits() };
        if bits != 0 {
            self.body.cells.ask_theme();
        }
        (value, bits)
    }

    /// The bit for the theme, if a code reads tokens that aren't always the same, besides those in the parts that `skips` finds.
    pub(in crate::code) fn bits_of_tokens(
        &self,
        code: &Code,
        skips: &dyn Fn(&Expr) -> bool,
    ) -> u32 {
        let bits = self.theme_bits();
        let facts = self.views.facts.as_ref();
        if bits != 0
            && facts
                .is_some_and(|facts| reads_tokens(self.program, &facts.varying, &code.expr, skips))
        {
            self.body.cells.ask_theme();
            bits
        } else {
            0
        }
    }

    /// Whether a value depends on which theme is in force.
    pub(super) fn reads_tokens(&self, e: &Expr) -> bool {
        let facts = self.views.facts.as_ref();
        facts.is_some_and(|facts| reads_tokens(self.program, &facts.varying, e, &|_| false))
    }

    /// The bits that say that the theme is another one, for the code of views here.
    fn theme_bits(&self) -> u32 {
        let part = self.views.frames.last().map_or(0, |frame| frame.theme_bits);
        self.body.cells.theme_bits() | part
    }

    /// What a part of the page has, as a value.
    pub(super) fn theme_pair(&mut self, pair: Pair) -> js::Expr {
        if !pair.follows() {
            return self.theme(pair.light.0);
        }
        let pairs = &mut self.views.theme_pairs;
        let known = pairs.iter().position(|other| *other == pair);
        let at = known.unwrap_or_else(|| {
            pairs.push(pair);
            pairs.len() - 1
        });
        // Their numbers come behind those of the themes.
        let id = (self.program.themes.len() + at) as u32;
        if let Some(var) = self.views.themes.get(&id) {
            return (*var).into();
        }
        let var = self.var(&pair.name(self.program));
        self.views.themes.insert(id, var);
        var.into()
    }

    /// `a => a === Loud ? LoudRoomy : Roomy`: what a theme gives on the one around it, if that isn't always the theme itself.
    fn theme_on(&mut self, id: ThemeId) -> Option<js::Expr> {
        let facts = self.view_facts();
        let others: Vec<(Pair, Pair)> = facts.laid.others(id).collect();
        if others.is_empty() {
            return None;
        }
        let around = self.var("a");
        let mut value = match facts.laid.fixed(id) {
            Some(fixed) => self.theme_pair(fixed),
            None => self.theme(id.0),
        };
        if facts.laid.fixed(id).is_none() {
            for (outer, gives) in others.into_iter().rev() {
                let [outer, gives] = [outer, gives].map(|pair| self.theme_pair(pair));
                let test = js::Expr::binary(Binary::Eq, around.into(), outer);
                value = js::Expr::cond(test, gives, value);
            }
        }
        Some(js::Func::giving(vec![around], value).into())
    }

    /// A theme as a value.
    pub(in crate::code) fn theme(&mut self, id: u32) -> js::Expr {
        if let Some(var) = self.views.themes.get(&id) {
            return (*var).into();
        }
        let name = self.program.themes[ThemeId(id)].name;
        let var = self.var(name.as_str());
        self.views.themes.insert(id, var);
        var.into()
    }

    /// Makes the objects of all themes that something uses, with the values of the tokens that code reads. `true` if there was something to do.
    pub(in crate::code) fn finish_themes(&mut self) -> bool {
        let tokens: Vec<TokenId> = self.views.tokens.iter().copied().collect();
        let mut waiting: Vec<(u32, Var)> = (self.views.themes.iter())
            .map(|(id, var)| (*id, *var))
            .collect();
        waiting.sort_unstable();
        let state = (waiting.len(), tokens.len());
        if self.views.finished_themes == state {
            return false;
        }
        self.views.finished_themes = state;
        let dark = crate::css::named_token(self.program, "look.dark");
        let mut items = Vec::with_capacity(waiting.len());
        for (id, var) in waiting {
            if let Some(at) = (id as usize).checked_sub(self.program.themes.len()) {
                let pair = self.views.theme_pairs[at];
                let name = mosaic_base::Symbol::new(&pair.name(self.program));
                let [light, dark] = [pair.light, pair.dark].map(|id| self.theme(id.0));
                let props = vec![
                    Prop::Named(Name::new("_name"), js::Expr::Str(name)),
                    Prop::Named(Name::new("_l"), light),
                    Prop::Named(Name::new("_d"), dark),
                ];
                items.push(Item {
                    var,
                    value: js::Expr::Object(props),
                    at: self.program.themes[pair.light].span,
                    pure: true,
                });
                continue;
            }
            let theme = &self.program.themes[ThemeId(id)];
            let mut props = vec![Prop::Named(Name::new("_name"), js::Expr::Str(theme.name))];
            let is_dark = dark.and_then(|token| theme.values.get(token));
            let is_dark = is_dark.and_then(super::element::boolean) == Some(true);
            props.push(Prop::Named(Name::new("_dark"), js::Expr::Bool(is_dark)));
            if self.view_facts().laid.is_needed
                && let Some(on) = self.theme_on(ThemeId(id))
            {
                props.push(Prop::Named(Name::new("_on"), on));
            }
            for token in &tokens {
                let name = self.token_name(*token);
                let program = self.program;
                let value = &program.themes[ThemeId(id)].values[*token];
                let (_, mut usual) = self.apart(|g| g.outside(|g| g.fixed(value)));
                let more = program.with_contrast(ThemeId(id));
                let more = more.map(|theme| &program.themes[theme].values[*token]);
                if let Some(more) = more.filter(|more| {
                    mosaic_ir::style::Constant::new(more) != mosaic_ir::style::Constant::new(value)
                }) {
                    // shortcut: code sees the choice of the person as it was when the page began, until somebody changes it while a page with a drawing is open.
                    let (_, more) = self.apart(|g| g.outside(|g| g.fixed(more)));
                    let query = vec![js::Expr::str("(prefers-contrast:more)")];
                    let asks =
                        js::Expr::call(js::Expr::global("matchMedia"), query, Span::default());
                    usual = js::Expr::cond(asks.member("matches"), more, usual);
                }
                let value = usual;
                props.push(Prop::Named(Name::new(name), value));
            }
            items.push(Item {
                var,
                value: js::Expr::Object(props),
                at: theme.span,
                pure: true,
            });
        }
        self.views.theme_items = items;
        true
    }

    // Views as values

    /// A text as a view.
    pub(in crate::code) fn text_view(&mut self, text: js::Expr) -> js::Expr {
        let view = match self.views.text {
            Some(var) => var,
            None => {
                let var = self.var("Text");
                self.views.text = Some(var);
                let value = self.text_maker();
                self.constant_item(var, value);
                var
            }
        };
        let args = vec![view.into(), js::Expr::Array(vec![text])];
        self.call("viewWith", args, Span::default())
    }

    fn text_maker(&mut self) -> js::Expr {
        let plan = self.plan();
        let css = plan.text.map(|view| &plan.views[view]);
        let mut element = Element::new("p");
        element.set("class", css.map_or("", |css| css.classes[0].as_str()));
        element.set("class", "e");
        if self.options.entry == crate::Entry::Tests {
            element.set("data-text", "");
        }
        let [b, v, new] = ["b", "v", "v"].map(|name| self.var(name));
        let node = NodeRef::default();
        let t = node.var(&mut self.script.vars);
        element.children.push(Part::Live(node));
        let parts = [Part::Element(element)];
        let mut text = String::new();
        html::write(&parts, &mut text);
        let template = self.template(text, false);
        let made = js::Expr::call(template.into(), Vec::new(), Span::default());
        let set = js::Expr::assign(Self::member(b, "_n"), made);
        let d = self.var("d");
        let data = |v: Var| {
            js::Expr::assign(
                js::Expr::from(t).member("data"),
                js::Expr::from(v).index(js::Expr::int(0)),
            )
        };
        let update = js::Func::arrow(vec![d, new], vec![Stmt::expr(data(new))]);
        let body = vec![
            Stmt::constant(t, set.member("firstChild")),
            Stmt::expr(data(v)),
            Stmt::expr(js::Expr::assign(Self::member(b, "_u"), update.into())),
        ];
        let maker = js::Func::arrow(vec![b, v], body);
        self.call("view", vec![maker.into()], Span::default())
    }

    /// Adds something to the top of the script.
    pub(in crate::code) fn constant_item(&mut self, var: Var, value: js::Expr) {
        self.count += 1;
        let item = Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        };
        self.items.push((Order::Constant(self.count), item));
    }

    /// A block of views, or an instance of a component, as a value.
    pub(in crate::code) fn view_value(&mut self, e: &'p Expr) -> js::Expr {
        let mut frames = self.views.frames.iter().rev();
        if let Some(made) = frames.find_map(|frame| frame.made.get(&address(e))) {
            return made.clone();
        }
        let value = match &e.kind {
            ExprKind::ViewBlock(id) => self.block_value_of(*id, e.ty),
            ExprKind::MakeView(usage) if !self.is_in_views() || is_given_locals(usage) => {
                return self.given_view(usage);
            }
            ExprKind::MakeView(usage) => self.made_view(usage),
            _ => unreachable!("one of the two"),
        };
        if self.is_in_views() {
            self.frame().made.insert(address(e), value.clone());
        }
        value
    }

    /// Whether views of the component are being generated, and not a function in between.
    fn is_in_views(&self) -> bool {
        !self.body.is_later && !self.views.frames.is_empty()
    }

    /// `{ … }` as a view, or `(row) => { … }`.
    fn block_value_of(&mut self, id: BlockId, ty: TyId) -> js::Expr {
        let var = self.var("view");
        let comp = self.current_comp();
        if self.is_in_views() {
            self.declare_view(var, id);
        } else {
            self.body.cells.wait_for(var, id);
        }
        let params = self.program.comps[comp].blocks[id].params.len();
        let is_function = matches!(self.types.get(ty), Ty::Func { .. });
        if !is_function {
            return var.into();
        }
        let params: Vec<Var> = (0..params).map(|_| self.var("x")).collect();
        let args = js::Expr::Array(params.iter().map(|var| (*var).into()).collect());
        let with = self.call("viewWith", vec![var.into(), args], Span::default());
        js::Func::giving(params, with).into()
    }

    /// `const v = view((b, …) => { … })` in the frame of the views, and what tells it when cells have changed.
    pub(super) fn declare_view(&mut self, var: Var, id: BlockId) {
        let comp = self.current_comp();
        let names = self.program.comps[comp].blocks[id].params.clone();
        let mut bound = Bound::default();
        for id in &names {
            let var = self.changing_var(self.program.comps[comp].cells[*id].name.as_str());
            bound.vars.push(var);
            bound.cells.push(vec![(*id, var.into())]);
        }
        if !names.is_empty() {
            bound.shape = Shape::List((0..names.len()).map(Some).collect());
        }
        let program = self.program;
        let is_root = self
            .plan()
            .has_root(comp, &program.comps[comp].blocks[id].views);
        let maker = self.as_value(is_root, |g| g.block_maker(id, bound));
        self.show_view(var, maker);
    }

    /// Generates views that are a value. They are outermost views of the component if a place for those shows that value, wherever it is written.
    fn as_value<T>(&mut self, is_root: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let around = std::mem::replace(&mut self.frame().at_root, is_root);
        let before = self.body.cells.take_seen();
        let made = f(self);
        let seen = self.body.cells.take_seen();
        let frame = self.frame();
        frame.at_root = around;
        // A component makes them as soon as it is made itself, so it has to wait for the first value of a `let`, which functions in them may read.
        frame.loud |= frame.lets.iter().any(|cell| seen.contains(cell));
        self.body.cells.add_seen(before);
        self.body.cells.add_seen(seen);
        made
    }

    fn show_view(&mut self, var: Var, maker: Maker) {
        self.uses(crate::runtime::Part::SLOT);
        let view = self.call("view", vec![maker.func], Span::default());
        self.frame().first.push(Stmt::constant(var, view));
        self.frame().is_owner = true;
        if maker.uses != 0 {
            let d = self.changed_cells();
            let refresh = self.call("refresh", vec![var.into(), d], Span::default());
            self.piece(maker.uses, vec![Stmt::expr(refresh)]);
        }
    }

    /// `Row(todo)` as a value in the frame of the views.
    fn made_view(&mut self, usage: &'p CompUse) -> js::Expr {
        let var = self.var("view");
        let id = self.frame().block;
        let (comp, plan) = (self.current_comp(), self.plan());
        let is_root = plan.is_root(comp, What::Use(plan.use_at(usage)));
        let maker = self.as_value(is_root, |g| {
            g.maker_of(id, Bound::default(), |g, b| {
                let parts = vec![g.comp_use(usage, None)];
                g.finish_parts(b, parts)
            })
        });
        self.show_view(var, maker);
        var.into()
    }

    /// `Row(todo)` with the values that everything has now: in a function, or after `let`s of the code around it.
    fn given_view(&mut self, usage: &'p CompUse) -> js::Expr {
        let mut values = self.use_arguments(usage);
        let count = values.len();
        if self.view_facts().asks_focus.has(usage.comp) {
            values.push(self.owner());
        }
        let view = match self.views.calls.get(&address(usage)) {
            Some(var) => *var,
            None => {
                let var = self.var(self.program.comps[usage.comp].name.as_str());
                self.views.calls.insert(address(usage), var);
                let maker = self.call_maker(usage, count);
                self.constant_item(var, maker);
                var
            }
        };
        let args = vec![view.into(), js::Expr::Array(values)];
        self.call("viewWith", args, usage.span)
    }

    /// `view((b, v) => { const c = Row(b, ...v); … })`
    fn call_maker(&mut self, usage: &'p CompUse, count: usize) -> js::Expr {
        let plan = self.plan();
        let id = plan.use_at(usage);
        if plan.uses[id].outer.is_some() {
            return self.missing("arguments for the root of a component that is a value");
        }
        let facts = self.view_facts();
        let maker = self.component_maker(usage.comp);
        let [b, v, d, c] = ["b", "v", "d", "c"].map(|name| self.var(name));
        let new = self.var("v");
        let part = |of: Var, i: usize| js::Expr::from(of).index(js::Expr::int(i as i64));
        let mut args = vec![b.into()];
        args.extend((0..count).map(|i| part(v, i)));
        let made = js::Expr::call(maker.into(), args, usage.span);
        let set = |name: &str, value: js::Expr| {
            Stmt::expr(js::Expr::assign(Self::member(b, name), value))
        };
        let mut body = vec![Stmt::constant(c, made), set("_n", Self::member(c, "_n"))];
        if !plan.is_fixed(usage.comp) {
            body.push(set("_e", Self::member(c, "_e")));
        }
        if facts.asks_focus.has(usage.comp) {
            // `focus.to` goes on in the component that has given the values.
            let set = js::Expr::assign(Self::member(c, "_for"), part(v, count));
            body.push(Stmt::expr(set));
        }
        let moving: Vec<js::Expr> = (self.program.comps[usage.comp].props.iter().enumerate())
            .filter(|(_, prop)| facts.moving.contains(&(usage.comp, prop.cell)))
            .map(|(i, _)| part(new, i))
            .collect();
        if !moving.is_empty() {
            let call = js::Expr::call(Self::member(c, "_p"), moving, usage.span);
            let update = js::Func::arrow(vec![d, new], vec![Stmt::expr(call)]);
            body.push(set("_u", update.into()));
        }
        let maker = js::Func::arrow(vec![b, v], body);
        self.call("view", vec![maker.into()], usage.span)
    }

    /// The values that a call gives to a component when it runs.
    fn use_arguments(&mut self, usage: &'p CompUse) -> Vec<js::Expr> {
        let program = self.program;
        let of = &program.comps[usage.comp];
        let mut out = Vec::new();
        for prop in &of.props {
            let given = usage.props.iter().find(|(cell, _)| *cell == prop.cell);
            out.push(match (given, &prop.default) {
                // Its locals are those of the code around it.
                (Some((_, code)), _) => self.value(&code.expr, Want::Keep),
                (None, Some(default)) if !super::super::members::reads_cells(default) => {
                    self.code(None, default, Want::Keep)
                }
                _ => js::Expr::Null,
            });
        }
        for i in 0..of.events.len() as u32 {
            let event = mosaic_ir::HandlerEvent::Comp(i);
            let handler = usage.handlers.iter().find(|handler| handler.event == event);
            out.push(match handler {
                Some(handler) => self.event_function(handler),
                None => js::Expr::Undefined,
            });
        }
        while matches!(out.last(), Some(js::Expr::Undefined)) {
            out.pop();
        }
        out
    }

    // Functions of the library

    /// A function of the library about views, canvases, layouts, themes or tests of views.
    pub(in crate::code) fn view_intrinsic(&mut self, name: &str, args: Vec<js::Expr>) -> js::Expr {
        let at = self.at;
        if let Some(function) = on_canvas(name) {
            return self.call(function, args, at);
        }
        if let Some(function) = in_test(name) {
            let mut args = args;
            if name == "testview.restart" {
                args.push(self.names_of_stand_ins());
            }
            if let Some(whats) = opened_by(name) {
                if name == "testview.open" {
                    let app = self.program.app.iter();
                    let schemes = app.flat_map(|app| &app.schemes);
                    let schemes = schemes.map(|s| js::Expr::str(s));
                    args.push(js::Expr::Array(schemes.collect()));
                }
                args.push(self.told_from_outside(whats));
            }
            return self.call(function, args, at);
        }
        let mut args = args.into_iter();
        let mut next = || args.next().unwrap_or(js::Expr::Undefined);
        match name {
            "canvas.save" | "canvas.restore" => {
                let method = if name == "canvas.save" {
                    "save"
                } else {
                    "restore"
                };
                js::Expr::method(next(), method, Vec::new())
            }
            "child.width" | "child.height" | "child.natural_width" => {
                let field = name.trim_start_matches("child.");
                next().named(Name::field(field))
            }
            "child.place" | "child.measure" => {
                let of = next();
                let place = of.named(Name::field(name.trim_start_matches("child.")));
                let mut args: Vec<js::Expr> = args.collect();
                while matches!(args.last(), Some(js::Expr::Undefined)) {
                    args.pop();
                }
                js::Expr::call(place, args, at)
            }
            "claim" => {
                self.views.can_claim = true;
                self.uses(crate::runtime::Part::CLAIM);
                match self.body.cells.dress() {
                    Some(gesture) => self.call("claim", vec![gesture.into()], at),
                    None => self.missing("`claim()` outside of a gesture"),
                }
            }
            "focus.back" | "focus.to" => {
                self.uses(crate::runtime::Part::FOCUS);
                let listener = super::events::Listener::MouseDown;
                self.hears(listener);
                self.hears(super::events::Listener::PointerDown);
                let mut owner = self.owner();
                let comp = self.body.cells.comp().map(|id| &self.program.comps[id]);
                if comp.is_some_and(|comp| matches!(comp.kind, CompKind::Gesture { .. })) {
                    // It looks in the component that attaches the gesture. What is around the instance can be a block.
                    owner = owner.member("_for");
                }
                if name == "focus.back" {
                    return self.call("focusBack", vec![owner], at);
                }
                self.call("focusTo", vec![owner, next()], at)
            }
            "router.view" => {
                let place = next();
                self.router_view(place)
            }
            _ => self.missing(&format!("`{name}`")),
        }
    }

    /// `dark`, `motion`, `reduced_motion`, `can_hover`, `direction` or `theme` after the `with` of a test, for what it renders.
    pub(in crate::code) fn setting(&mut self, name: &str, value: js::Expr) -> js::Expr {
        let name = js::Expr::str(name);
        self.call("setAround", vec![name, value], self.at)
    }

    /// The names of the services that a test has in place of the usual ones.
    fn names_of_stand_ins(&mut self) -> js::Expr {
        let services = self.program.services.iter_enumerated();
        let others: Vec<_> = services
            .filter(|(id, service)| self.defaults[*id] != service.default)
            .map(|(id, _)| id)
            .collect();
        let names = others.into_iter();
        js::Expr::Array(
            names
                .map(|id| js::Expr::Str(self.service_name(id).text))
                .collect(),
        )
    }

    /// `(o, value) => service(o, 'arrivals', …).arrive(value)`: tells the program that is shown what comes from outside, with the first of these functions
    /// that it has. Without one it is `undefined`.
    pub(in crate::code) fn told_from_outside(&mut self, whats: &[FromOutside]) -> js::Expr {
        let program = self.program;
        let mut whats = whats.iter().filter_map(|what| what.find(program));
        let Some((service, method)) = whats.next() else {
            return js::Expr::Undefined;
        };
        let (o, value) = (self.var("o"), self.var("value"));
        let mut args = vec![o.into(), js::Expr::Str(self.service_name(service).text)];
        if let Some(default) = self.defaults[service] {
            args.push(self.default_maker(default));
        }
        let instance = self.call("service", args, self.at);
        let func = program.services[service].methods[method as usize];
        let name = Name::field(short_name(program.funcs[func].name.as_str()));
        let call = js::Expr::call(instance.named(name), vec![value.into()], self.at);
        js::Func::arrow(vec![o, value], vec![Stmt::expr(call)]).into()
    }

    /// `render Panel(open: true) with { … } at (300px, 200px)`
    pub(in crate::code) fn render(&mut self, e: &'p Expr) -> js::Expr {
        let ExprKind::Render(render) = &e.kind else {
            unreachable!("only for `render`");
        };
        let program = self.program;
        let of = &program.comps[render.comp];
        let at = e.span;
        // All values first, in the order of the source.
        let mut parts = Vec::new();
        parts.extend(render.props.iter().map(|(_, e)| (e, Want::Keep)));
        let mut values = self.values(&parts).into_iter();
        let given: Vec<js::Expr> = values.by_ref().collect();
        let given: Vec<js::Expr> = given.into_iter().map(|v| self.stable("v", v)).collect();
        let up = self.var("up");
        let mut makes = Vec::new();
        for (id, service) in &render.services {
            let make = match &service.kind {
                ExprKind::MakeService(comp, props) => {
                    let parts: Vec<_> = props.iter().map(|(_, e)| (e, Want::Keep)).collect();
                    let values = self.values(&parts);
                    let mut values: Vec<_> = (props.iter().map(|(cell, _)| *cell).zip(values))
                        .map(|(cell, value)| (cell, self.stable("v", value)))
                        .collect();
                    let up = self.var("up");
                    let outer = self.body.owner.replace(up.into());
                    let (mut stmts, made) = self.apart(|g| g.instance_with(*comp, &mut values));
                    self.body.owner = outer;
                    stmts.push(Stmt::new(Js::Return(Some(made))));
                    js::Func::arrow(vec![up], stmts).into()
                }
                _ => {
                    let made = self.value(service, Want::Read);
                    let made = self.stable("service", made);
                    js::Func::giving(Vec::new(), made).into()
                }
            };
            makes.push(Prop::Named(self.service_name(*id), make));
        }
        let mut around = Vec::new();
        for (id, value) in &render.contexts {
            let value = self.value(value, Want::Keep);
            let value = self.stable("v", value);
            around.push(if let Some(name) = program.contexts[*id].setting() {
                self.setting(name, value)
            } else {
                let name = js::Expr::Str(self.context_name(*id).text);
                self.call("provide", vec![up.into(), name, value], at)
            });
        }
        let size = render.size.as_ref().map(|(width, height)| {
            let sides = self.values(&[(width, Want::Read), (height, Want::Read)]);
            js::Expr::Array(sides)
        });
        let mut body: Vec<Stmt> = Vec::new();
        if !render.services.is_empty() || !render.contexts.is_empty() {
            let home = self.call("newHome", vec![up.into()], at);
            body.push(Stmt::expr(home));
        }
        if !makes.is_empty() {
            let serve = self.call("serve", vec![up.into(), js::Expr::Object(makes)], at);
            body.push(Stmt::expr(serve));
        }
        body.extend(around.into_iter().map(Stmt::expr));
        // The component, whose events go into a list. It is made again by a `restart`.
        let events = self.var("events");
        let mut args: Vec<js::Expr> = vec![up.into()];
        let mut again: Vec<Stmt> = Vec::new();
        args.extend(self.props_outside(of, &mut again, |prop| {
            let at = render.props.iter().position(|(cell, _)| *cell == prop)?;
            Some(given[at].clone())
        }));
        for (i, event) in of.events.iter().enumerate() {
            let params: Vec<Var> = event.params.iter().map(|_| self.var("x")).collect();
            let mut props = vec![Prop::Named(Name::new("_tag"), js::Expr::int(i as i64))];
            let is_plain = of.events.iter().all(|event| event.params.is_empty());
            for (i, param) in params.iter().enumerate() {
                props.push(Prop::Named(Name::new(&format!("_{i}")), (*param).into()));
            }
            let value = if is_plain {
                js::Expr::int(i as i64)
            } else {
                js::Expr::Object(props)
            };
            let push = js::Expr::method(events.into(), "push", vec![value]);
            args.push(js::Func::arrow(params, vec![Stmt::expr(push)]).into());
        }
        let maker = self.component_maker(render.comp);
        let made = js::Expr::call(maker.into(), args, at);
        again.push(Stmt::new(Js::Return(Some(made))));
        let again = js::Func::arrow(Vec::new(), again);
        body.push(Stmt::new(Js::Return(Some(again.into()))));
        let prepare = js::Func::arrow(vec![up, events], body);
        let owner = self.owner();
        let mut all = vec![owner, prepare.into()];
        all.extend(size);
        self.call("renderTest", all, at)
    }

    /// The properties of a component that nothing of the program is around, with what is `given` and otherwise their defaults. `null` is for one that the
    /// component has to compute.
    pub(super) fn props_outside(
        &mut self,
        of: &'p mosaic_ir::Component,
        body: &mut Vec<Stmt>,
        mut given: impl FnMut(mosaic_ir::CellId) -> Option<js::Expr>,
    ) -> Vec<js::Expr> {
        let mut args = Vec::new();
        for prop in &of.props {
            args.push(match (given(prop.cell), &prop.default) {
                (Some(value), _) => value,
                (None, Some(default)) if !super::super::members::reads_cells(default) => {
                    let (stmts, value) =
                        self.outside(|g| g.apart(|g| g.code(None, default, Want::Keep)));
                    body.extend(stmts);
                    value
                }
                _ => js::Expr::Null,
            });
        }
        args
    }

    /// The view of the current route.
    fn router_view(&mut self, place: js::Expr) -> js::Expr {
        let routes: Vec<_> = (self.program.app.iter())
            .flat_map(|app| app.routes.iter().cloned())
            .collect();
        // The places of a route in a `for` are a list of their own.
        let patterns = routes.iter().map(|route| {
            let mut places = route.places.iter().map(|place| js::Expr::str(place));
            match (route.is_many, places.next()) {
                (false, Some(only)) => only,
                (_, first) => js::Expr::Array(first.into_iter().chain(places).collect()),
            }
        });
        let patterns = js::Expr::Array(patterns.collect());
        let list = match self.views.routes {
            Some(var) => var,
            None => {
                let var = self.var("routes");
                self.views.routes = Some(var);
                self.constant_item(var, patterns);
                let makers = self.var("pages");
                self.views.pages = Some(makers);
                let pages = routes.iter().map(|route| self.page_maker(route));
                let pages = js::Expr::Array(pages.collect());
                self.constant_item(makers, pages);
                var
            }
        };
        let pages = self.views.pages.expect("both are made together");
        self.call(
            "routeView",
            vec![list.into(), pages.into(), place],
            Span::default(),
        )
    }

    /// `view((b, [id]) => …)` for the component of a route, whose properties are the values of the pattern's names. In a `for`, the number of the item
    /// comes after these.
    fn page_maker(&mut self, route: &mosaic_ir::Route) -> js::Expr {
        let program = self.program;
        let comp = route.comp;
        let names: Vec<&str> = route.names().collect();
        let of = &program.comps[comp];
        let maker = self.component_maker(comp);
        let plan = self.plan();
        let [b, v, d, c, new] = ["b", "v", "d", "c", "v"].map(|name| self.var(name));
        let number = route
            .is_many
            .then(|| of.props.first().map(|prop| prop.cell));
        let number = number.flatten();
        let value = |of_: Var, i: usize| -> js::Expr {
            if number == Some(of.props[i].cell) {
                return js::Expr::from(of_).index(js::Expr::int(names.len() as i64));
            }
            let name = of.cells[of.props[i].cell].name;
            match names.iter().position(|n| *n == name.as_str()) {
                Some(at) => js::Expr::from(of_).index(js::Expr::int(at as i64)),
                None => js::Expr::str(""),
            }
        };
        let mut args = vec![b.into()];
        args.extend((0..of.props.len()).map(|i| value(v, i)));
        let made = js::Expr::call(maker.into(), args, of.span);
        let set = |name: &str, value: js::Expr| {
            Stmt::expr(js::Expr::assign(Self::member(b, name), value))
        };
        let mut body = vec![Stmt::constant(c, made), set("_n", Self::member(c, "_n"))];
        if !plan.is_fixed(comp) {
            body.push(set("_e", Self::member(c, "_e")));
        }
        if !of.props.is_empty() {
            let args = (0..of.props.len()).map(|i| value(new, i)).collect();
            let call = js::Expr::call(Self::member(c, "_p"), args, of.span);
            let update = js::Func::arrow(vec![d, new], vec![Stmt::expr(call)]);
            body.push(set("_u", update.into()));
        }
        let maker = js::Func::arrow(vec![b, v], body);
        self.call("view", vec![maker.into()], of.span)
    }
}

/// Functions of the runtime for what a program paints.
fn on_canvas(name: &str) -> Option<&'static str> {
    Some(match name {
        "canvas.fill_rect" => "fillRect",
        "canvas.stroke_rect" => "strokeRect",
        "canvas.fill_circle" => "fillCircle",
        "canvas.stroke_circle" => "strokeCircle",
        "canvas.line" => "strokeLine",
        "canvas.arc" => "strokeArc",
        "canvas.fill_path" => "fillPath",
        "canvas.stroke_path" => "strokePath",
        "canvas.text" => "drawText",
        "canvas.measure" => "measureText",
        "canvas.image" => "coverWith",
        "canvas.sprites" => "drawSprites",
        "canvas.translate" => "moveBy",
        "canvas.rotate" => "turnBy",
        "canvas.scale" => "scaleBy",
        "canvas.clip_rect" => "clipTo",
        "canvas.clip_path" => "clipPath",
        _ => return None,
    })
}

/// Functions of the runtime for the hands and eyes of a test.
fn in_test(name: &str) -> Option<&'static str> {
    Some(match name {
        "testview.events" => "eventsOf",
        "testview.text" => "textOf",
        "testview.find" => "findOne",
        "testview.find_all" => "findAll",
        "testview.by_id" => "findById",
        "testview.has" => "isThere",
        "testview.press" => "pressKey",
        "testview.hold" => "pressAndHold",
        "testview.release" => "releaseKey",
        "testview.shortcut" => "pressShortcut",
        "testview.press_text" => "pressText",
        "testview.type" => "typeText",
        "testview.select" => "selectText",
        "testview.compose" => "composeText",
        "testview.finish" => "finishText",
        "testview.paste" => "pasteItems",
        "testview.resize" => "resizeTo",
        "testview.close" => "wantsToClose",
        "testview.open" => "openAddress",
        "testview.open_files" => "openPaths",
        "testview.hide" => "hideWindow",
        "testview.show" => "showWindow",
        "testview.spoken" => "spokenBy",
        "testview.announced" => "announcedBy",
        "testview.title" => "titleBy",
        "testview.matches_picture" => "matchesPicture",
        "testview.settle" => "settleAll",
        "testview.restart" => "restart",
        "found.click" => "clickOn",
        "found.context_menu" => "contextMenuOn",
        "found.double_click" => "doubleClickOn",
        "found.hover" => "hoverOver",
        "found.type" => "typeInto",
        "found.find" => "findWithin",
        "found.find_all" => "findAllWithin",
        "found.focus" => "focusHere",
        "found.drag" => "dragBy",
        "found.drop" => "dropOnto",
        "found.scroll" => "scrollBy",
        "found.pull" => "pullBy",
        "found.pinch" => "pinchBy",
        "found.text" => "textIn",
        "found.label" => "labelOf",
        "found.value" => "valueOf",
        "found.checked" => "isChecked",
        "found.selected" => "isSelected",
        "found.disabled" => "isOff",
        "found.focused" => "isFocused",
        "found.bounds" => "boundsOf",
        "found.shown" => "shownOf",
        _ => return None,
    })
}

/// Whether a value depends on the theme, also through functions. `varying` has the tokens that aren't the same everywhere, and parts that `skips` finds don't count.
pub(super) fn reads_tokens(
    program: &mosaic_ir::Program,
    varying: &BitSet,
    e: &Expr,
    skips: &dyn Fn(&Expr) -> bool,
) -> bool {
    struct Search<'p> {
        program: &'p mosaic_ir::Program,
        varying: &'p BitSet,
        skips: &'p dyn Fn(&Expr) -> bool,
        seen: BitSet,
        found: bool,
    }
    impl Visitor for Search<'_> {
        fn expr(&mut self, e: &Expr) {
            if !(self.skips)(e) {
                walk::walk_expr(self, e);
            }
        }
        fn token_id(&mut self, id: &TokenId) {
            use mosaic_base::Idx;
            self.found |= self.varying.contains(id.index());
        }
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            use mosaic_base::Idx;
            if !self.found && !self.seen.contains(id.index()) {
                self.seen.insert(id.index());
                walk::walk_func(self, &self.program.funcs[*id]);
            }
        }
    }
    let mut search = Search {
        program,
        varying,
        skips,
        seen: BitSet::new(),
        found: false,
    };
    search.expr(e);
    search.found
}
