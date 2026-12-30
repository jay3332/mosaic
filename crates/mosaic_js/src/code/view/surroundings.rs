//! What instances know about the window, the device, the theme and their own size, by section 8 of the runtime's README, and what they do by themselves:
//! `mount` and `watch`.

use mosaic_abi::Interaction;
use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::{CellId, CellKind, Code, CompId, FuncBody, PageFact};

use super::html::{Element, NodeRef, Part};
use super::take_bit;
use crate::Entry;
use crate::code::{Gen, Want};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var};
use crate::runtime::Part as Of;

/// The size of an instance, which is known after its first layout, with only the sides that it uses.
#[derive(Clone, Copy)]
pub(in crate::code) struct Size {
    pub known: Var,
    pub width: Option<Var>,
    pub height: Option<Var>,
    pub bits: u32,
    /// It is known from the start.
    is_window: bool,
    /// The function that hears of it, if the root of the instance can be replaced: then all of its roots share it.
    told: Var,
    /// Whether one of them does.
    is_shared: bool,
}

/// A fact, with the bit that `surroundings()` has for it and the name of its value there.
fn fact(name: &str) -> Option<(i64, &'static str)> {
    Some(match name {
        "window.width" => (1, "_width"),
        "window.height" => (2, "_height"),
        "dark" => (4, "_dark"),
        "reduced_motion" => (8, "_less"),
        "direction" => (16, "_mirrored"),
        "can_hover" => (32, "_hovers"),
        _ => return None,
    })
}

/// What is known about whether somebody looks at the window: the name of its value in `sight`, with its bit.
fn seen(name: &str) -> Option<(i64, &'static str)> {
    Some(match name {
        "window.visible" => (1, "_visible"),
        "window.active" => (2, "_active"),
        "window.full_screen" => (4, "_full"),
        _ => return None,
    })
}

impl<'p> Gen<'p> {
    /// Declares the cells that come from outside: facts, the size of the instance and the theme.
    pub(super) fn declare_surroundings(&mut self, comp: CompId, next_bit: &mut u32) {
        let program = self.program;
        let of = &program.comps[comp];
        let cells = self.cells();
        let o = self.owner();
        let mut mask = 0;
        let mut bit = 0;
        let has_parts = self.has_theme_parts();
        let mut around = None;
        for (id, cell) in of.cells.iter_enumerated() {
            let CellKind::Environment(name) = &cell.kind else {
                continue;
            };
            let Some((flag, member)) = fact(name.as_str()) else {
                continue;
            };
            if *name == "dark" && has_parts {
                // The theme here says it, and not the device.
                continue;
            }
            if around.is_none() {
                around = Some(self.of_runtime("around"));
            }
            let value = around.clone().expect("it was made").member(member);
            let bits = cells.bits(id).map_or(0, |(_, bits)| bits);
            cells.bind(id, value);
            mask |= flag;
            if bits != 0 {
                if bit == 0 {
                    bit = bits;
                }
                // One bit for all of them: they seldom change.
                cells.set_bits(id, bit);
            }
        }
        if mask != 0 {
            let from = self.call("surroundings", Vec::new(), Span::default());
            if bit == 0 {
                self.out.push(Stmt::expr(from));
            } else {
                self.uses(Of::SCOPE);
                let args = vec![
                    o.clone(),
                    from,
                    js::Expr::int(mask),
                    js::Expr::int(bit.into()),
                ];
                let follow = self.call("follow", args, Span::default());
                self.out.push(Stmt::expr(follow));
            }
        }
        self.declare_sight(comp);
        self.declare_theme(comp, has_parts, next_bit);
        self.declare_states(comp, next_bit);
        let plan = self.plan();
        let Some(sides) = plan.sized.get(&comp).copied() else {
            return;
        };
        // What fills the window has its size from the start, and what is as wide has its width.
        let is_window = self.options.entry == Entry::App
            && (plan.fills_window(comp) || !sides.height && plan.is_as_wide_as_window(comp));
        let bits = take_bit(next_bit);
        let mut declare = |name, value| {
            let var = self.changing_var(name);
            self.out.push(Stmt::variable(var, Some(value)));
            var
        };
        let known = declare("known", js::Expr::int(is_window.into()));
        let width = (sides.width).then(|| declare("width", js::Expr::global("innerWidth")));
        let height = (sides.height).then(|| declare("height", js::Expr::global("innerHeight")));
        for (id, cell) in of.cells.iter_enumerated() {
            let var = match cell.kind {
                CellKind::SelfWidth => width,
                CellKind::SelfHeight => height,
                _ => continue,
            };
            cells.bind(id, var.expect("the cell uses it").into());
            cells.set_bits(id, bits);
        }
        self.uses(Of::SIZE);
        cells.set_size(Size {
            known,
            width,
            height,
            bits,
            is_window,
            told: self.var("told"),
            is_shared: false,
        });
    }

    /// `window.visible`, `window.active` and `window.full_screen`: of the window that a component is in, and for a service of any window.
    pub(in crate::code) fn declare_sight(&mut self, comp: CompId) {
        let of = &self.program.comps[comp];
        let (mut mask, mut bit) = (0, 0);
        let mut found = Vec::new();
        for (id, cell) in of.cells.iter_enumerated() {
            if let CellKind::Environment(name) = &cell.kind
                && let Some((flag, member)) = seen(name.as_str())
            {
                let bits = self.cells().bits(id).map_or(0, |(_, bits)| bits);
                mask |= flag;
                if member == "_full" {
                    self.uses(Of::FULL);
                }
                if bit == 0 {
                    bit = bits;
                }
                found.push((id, member, bits));
            }
        }
        if found.is_empty() {
            return;
        }
        let o = self.owner();
        let mut from = if of.implements.is_some() {
            self.call("lookOut", Vec::new(), Span::default())
        } else {
            self.call("sightOf", vec![o.clone()], Span::default())
        };
        if bit != 0 {
            self.uses(Of::SCOPE);
            let args = vec![o, from, js::Expr::int(mask), js::Expr::int(bit.into())];
            from = self.call("follow", args, Span::default());
        }
        let sight = self.var("sight");
        self.out.push(Stmt::constant(sight, from));
        let cells = self.cells();
        for (id, member, bits) in found {
            cells.bind(id, js::Expr::from(sight).member(member));
            if bits != 0 {
                // One bit for all of them, since they often change together.
                cells.set_bits(id, bit);
            }
        }
    }

    /// `self.hovered` and its like, which share a bit because they change together.
    fn declare_states(&mut self, comp: CompId, next_bit: &mut u32) {
        let mut is = None;
        for (id, cell) in self.program.comps[comp].cells.iter_enumerated() {
            let CellKind::SelfIs(what) = cell.kind else {
                continue;
            };
            let name = match what {
                Interaction::Hovered => "_hovered",
                Interaction::Pressed => "_pressed",
                Interaction::Focused => "_focused",
                _ => unreachable!("a component can only ask for these"),
            };
            let (is, bits) = *is.get_or_insert_with(|| {
                let bits = take_bit(next_bit);
                let args = vec![self.owner(), js::Expr::int(bits.into())];
                let states = self.call("statesOf", args, Span::default());
                let var = self.var("is");
                self.out.push(Stmt::constant(var, states));
                (var, bits)
            });
            let cells = self.cells();
            cells.bind(id, js::Expr::from(is).member(name));
            cells.set_bits(id, bits);
        }
    }

    /// Follows the theme if anything in the component asks for it.
    fn declare_theme(&mut self, comp: CompId, has_parts: bool, next_bit: &mut u32) {
        let program = self.program;
        let of = &program.comps[comp];
        let is_dark = |cell: &mosaic_ir::Cell| matches!(&cell.kind, CellKind::Environment(name) if *name == "dark");
        let asks_dark = has_parts && of.cells.iter().any(is_dark);
        let mut reads = asks_dark;
        mosaic_ir::visit::each_code(of, &mut |_, code| {
            reads = reads || self.reads_tokens(&code.expr);
        });
        if !reads || (!asks_dark && self.has_one_look()) {
            return;
        }
        let o = self.owner();
        let from = if has_parts {
            self.call("themeOf", vec![o.clone()], Span::default())
        } else {
            self.of_runtime("ownTheme")
        };
        let bit = take_bit(next_bit);
        let args = vec![o, from, js::Expr::int(1), js::Expr::int(bit.into())];
        let follow = self.call("follow", args, Span::default());
        let theme = self.var("theme");
        self.out.push(Stmt::constant(theme, follow));
        let cells = self.cells();
        cells.set_theme(theme, bit);
        let theme = js::Expr::from(theme);
        if has_parts {
            for (id, cell) in of.cells.iter_enumerated() {
                if is_dark(cell) {
                    cells.bind(id, theme.clone().member("_v").member("_dark"));
                    cells.set_bits(id, bit);
                }
            }
        }
    }

    /// Leaves out what follows the theme if nothing has needed it: most tokens are only in the style sheet.
    pub(super) fn finish_theme(&mut self) {
        match self.body.cells.theme() {
            Some((var, false)) if !super::events::uses(&self.out, var) => self.out.retain(|stmt| {
                !matches!(&stmt.kind, js::tree::StmtKind::Let(_, parts)
                    if matches!(parts[..], [(js::tree::Binding::Var(v), _)] if v == var))
            }),
            Some(_) => self.uses(Of::THEME),
            None => {}
        }
    }

    /// Whether there is only one theme, so that tokens never change.
    fn has_one_look(&mut self) -> bool {
        self.view_facts().themes.len() < 2
    }

    /// `known`, the width of the instance, and their bit.
    pub(super) fn own_width(&mut self) -> (Var, js::Expr, u32) {
        let size = self.body.cells.size().expect("the plan knows who asks");
        let width = size.width.expect("the plan knows what it asks for");
        (size.known, width.into(), size.bits)
    }

    /// `const told = (w, h) => { … }`, which hears of the size, if the instance has more than one root. The runtime then knows that another root with the
    /// size of the one before is nothing new, and tells of one new size in a frame at most.
    pub(super) fn told_size(&mut self) -> Option<Stmt> {
        let size = self.body.cells.size().filter(|size| size.is_shared)?;
        let f = self.hears_of(size).into();
        Some(Stmt::constant(size.told, f))
    }

    /// `w => { known = 1, width = w, … }`, with only the sides that count.
    fn hears_of(&mut self, size: Size) -> js::Func {
        let o = self.owner();
        let (w, h) = (self.var("w"), self.var("h"));
        let sides = [(size.width, w), (size.height, h)];
        let sides: Vec<_> = (sides.into_iter())
            .filter_map(|(own, new)| Some((own?, new)))
            .collect();
        let set = |to: Var, value: js::Expr| Stmt::expr(js::Expr::assign(to.into(), value));
        let mut body = vec![set(size.known, js::Expr::int(1))];
        body.extend(sides.iter().map(|(own, new)| set(*own, (*new).into())));
        let mark = self.call(
            "mark",
            vec![o, js::Expr::int(size.bits.into())],
            Span::default(),
        );
        body.push(Stmt::expr(mark));
        // The first size is what they compare with.
        for watch in self.body.cells.watches() {
            let remember = self.call("remember", vec![watch.into()], Span::default());
            body.push(Stmt::expr(remember));
        }
        if size.is_window {
            // The first one is often that of the window, which is known.
            let is_new =
                sides
                    .iter()
                    .fold(js::Expr::from(size.known).negated(), |test, (own, new)| {
                        let differs = js::Expr::binary(Binary::Ne, (*own).into(), (*new).into());
                        js::Expr::binary(Binary::Or, test, differs)
                    });
            body = vec![Stmt::new(Js::If(is_new, body, Vec::new()))];
        }
        let params = if size.height.is_some() {
            vec![w, h]
        } else {
            vec![w]
        };
        js::Func::arrow(params, body)
    }

    /// `watchSize(owner, node, w => { … }, 1)` for a root of the instance. The last number tells which sides count: 1 is the width, 2 the height.
    pub(super) fn watch_root(&mut self, owner: Var, node: js::Expr) -> Option<Stmt> {
        let size = self.body.cells.size()?;
        let f = if self.owner() == js::Expr::from(owner) {
            self.hears_of(size).into()
        } else {
            self.body.cells.set_size(Size {
                is_shared: true,
                ..size
            });
            size.told.into()
        };
        let sides = i64::from(size.width.is_some()) + 2 * i64::from(size.height.is_some());
        let args = vec![owner.into(), node, f, js::Expr::int(sides)];
        Some(Stmt::expr(self.call("watchSize", args, Span::default())))
    }

    /// The block that stands where the root of a component will be when its size is known: a box with the sizes that all possible roots have in common.
    pub(super) fn stand_in(&mut self) -> js::Expr {
        let b = self.var("b");
        let plan = self.plan();
        let comp = self.current_comp();
        let mut element = Element::new("div");
        let css = &plan.views[plan.stand_ins[&comp]];
        element.set("class", &css.classes.concat());
        let node = NodeRef::default();
        element.node = node.clone();
        let mut text = String::new();
        super::html::write(&[Part::Element(element)], &mut text);
        let template = self.template(text, false);
        let made = js::Expr::call(template.into(), Vec::new(), Span::default());
        let n = Self::member(b, "_n");
        let mut body = vec![Stmt::expr(js::Expr::assign(n.clone(), made))];
        body.extend(self.watch_root(b, n));
        js::Func::arrow(vec![b], body).into()
    }

    /// `mount`s, which run after the first layout.
    pub(super) fn declare_mounts(&mut self, comp: CompId) {
        let program = self.program;
        for id in &program.comps[comp].mounts {
            let run = self.effect(*id, true);
            let owner = self.owner();
            let mount = self.call("mount", vec![owner, run], program.funcs[*id].span);
            self.out.push(Stmt::expr(mount));
        }
    }

    /// `page(title: …)`. A running page has no use for the other facts.
    pub(super) fn declare_title(&mut self, comp: CompId) {
        // The title belongs to the page around it.
        if matches!(self.options.entry, Entry::Parts(_)) {
            return;
        }
        let page = &self.program.comps[comp].page;
        if self.options.tells_facts {
            for (fact, code) in page {
                self.declare_fact(comp, *fact, code);
            }
            return;
        }
        let Some((_, title)) = page.iter().find(|(fact, _)| *fact == PageFact::Title) else {
            return;
        };
        self.uses(Of::TITLE);
        let known = self.waits_for_size(title);
        let read = self.read_when_known(comp, title, known);
        let args = vec![self.owner(), read];
        let titled = self.call("titled", args, title.expr.span);
        self.out.push(Stmt::expr(titled));
    }

    /// A fact in the place of the title, with its name, for [`crate::first::facts`]. Structured data is the text of its JSON.
    fn declare_fact(&mut self, comp: CompId, fact: PageFact, code: &'p Code) {
        self.uses(Of::TITLE);
        let at = code.expr.span;
        let known = self.waits_for_size(code);
        let mut read = self.read_when_known(comp, code, known);
        if fact == PageFact::About {
            let (mut stmts, json) = self.apart(|g| {
                let value = js::Expr::call(read, Vec::new(), at);
                g.encode(value, code.expr.ty, None, None, at)
            });
            stmts.push(Stmt::new(Js::Return(Some(json))));
            read = js::Func::arrow(Vec::new(), stmts).into();
        }
        let told = js::Expr::Array(vec![js::Expr::str(fact.name()), read]);
        let args = vec![self.owner(), told];
        let titled = self.call("titled", args, at);
        self.out.push(Stmt::expr(titled));
    }

    /// A function that gives the value which some code has at any time, and `unknown` as long as it needs a size that isn't `known`.
    fn read_when_known(
        &mut self,
        comp: CompId,
        code: &'p Code,
        known: Option<js::Expr>,
    ) -> js::Expr {
        let (mut stmts, value) = self.apart(|g| {
            let outer = std::mem::replace(&mut g.body.is_later, true);
            let value = g.code(Some(comp), code, Want::Keep);
            g.body.is_later = outer;
            value
        });
        let value = match known {
            Some(known) if stmts.is_empty() => {
                let unknown = self.of_runtime("unknown");
                js::Expr::cond(known, value, unknown)
            }
            Some(known) => {
                let unknown = self.of_runtime("unknown");
                let test = known.negated();
                let leave = Stmt::new(Js::Return(Some(unknown)));
                stmts.insert(0, Stmt::new(Js::If(test, vec![leave], Vec::new())));
                value
            }
            None => value,
        };
        stmts.push(Stmt::new(Js::Return(Some(value))));
        js::Func::arrow(Vec::new(), stmts).into()
    }

    /// `watch`es, which remember the first values of what they look at.
    pub(super) fn declare_watches(&mut self, comp: CompId) {
        let program = self.program;
        for watch in &program.comps[comp].watches {
            self.may_put_off(comp, &watch.value.expr);
            let known = self.waits_for_size(&watch.value);
            let waits = known.is_some();
            let read = self.read_when_known(comp, &watch.value, known);
            let run = self.effect(watch.func, false);
            let mut args = vec![self.owner(), read, run];
            args.extend(self.same(watch.value.expr.ty));
            let made = self.call("watch", args, program.funcs[watch.func].span);
            if waits {
                let var = self.var("w");
                self.out.push(Stmt::constant(var, made));
                self.body.cells.add_watch(var);
            } else {
                self.out.push(Stmt::expr(made));
            }
        }
    }

    /// The bits of all cells that a function of the instance reads.
    pub(super) fn bits_of_function(&self, id: mosaic_ir::FuncId) -> u32 {
        let comp = self.current_comp();
        let mut bits = self.bits_of_services(self.services.in_func(id));
        for cell in self.program.funcs[id].reads.iter() {
            bits |= self.sources(comp, CellId::new(cell), &mut BitSet::new());
        }
        let theme = self.body.cells.theme_bits();
        if theme != 0
            && let FuncBody::Expr(body) = &self.program.funcs[id].body
            && self.reads_tokens(body)
        {
            self.body.cells.ask_theme();
            bits |= theme;
        }
        bits
    }
}
