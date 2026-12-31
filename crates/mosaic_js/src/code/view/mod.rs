//! Views: components, blocks, nodes and everything that they do, in the form that sections 2 to 14 of the runtime's README describe.
//!
//! [`plan::Plan`] looks at the whole program first and decides which elements and classes there are. After that, each component becomes a function. The views
//! that come and go together, those of a component or of a block, are a [`Frame`] while their code is generated: statements that make them, and statements
//! that bring them up to date, each with the cells that it depends on.

mod attached;
mod attrs;
mod carry;
mod component;
pub(super) mod element;
mod events;
pub(super) mod facts;
pub(crate) mod guest;
pub(crate) mod html;
mod laid;
mod lets;
pub(super) mod live;
mod meaning;
mod motions;
mod parts;
mod place;
pub(super) mod plan;
mod silent;
mod special;
pub(crate) mod start;
mod surroundings;
mod uses;
mod values;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::{BitSet, Span};
use mosaic_ir::{BlockId, CellId, Code, CompId, Expr, FuncId, TokenId};

use super::needs::Site;
use super::{Gen, Missing, Order};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::walk::{VisitMut, write as walk_mut};
use crate::js::{self, Item, Name, Stmt, Var};
use crate::runtime::Part;
use html::Hole;
use plan::Beside;
pub(in crate::code) use plan::Plan;
pub(crate) use plan::outermost;
#[cfg(test)]
pub(crate) use special::INPUT_KINDS;
pub(super) use surroundings::Size;

/// What the generator knows about views while it works.
#[derive(Default)]
pub(super) struct Views<'p> {
    plan: Option<Rc<Plan<'p>>>,
    facts: Option<Rc<facts::Facts>>,
    beside: Option<Rc<Beside>>,
    silent: Option<Rc<HashSet<FuncId>>>,
    /// Views whose code is being generated, the innermost last.
    frames: Vec<Frame>,
    /// Functions that make components.
    makers: HashMap<CompId, Var>,
    templates: HashMap<(String, bool), Var>,
    /// What stands for the ends of an expression whose text is known, by their addresses.
    pub(super) ends: HashMap<usize, values::End>,
    /// What the page has to listen to.
    listeners: BTreeSet<events::Listener>,
    /// Something can stay at the upper end of a scroll.
    has_heads: bool,
    /// The view whose code is being generated.
    at: Option<Span>,
    /// Something has an address, or can have one.
    has_links: bool,
    /// Something in a list says whether it is chosen.
    has_choices: bool,
    /// Some addresses are written into the page by the script.
    sets_links: bool,
    /// Something is disabled, or can be.
    has_disabled: bool,
    /// Something can become `inert`.
    has_inert: bool,
    /// Themes that code uses as values.
    themes: HashMap<u32, Var>,
    /// Those of parts that follow the page, whose numbers come behind those of all others.
    theme_pairs: Vec<crate::css::Pair>,
    /// Views for calls in functions, by the address of the call.
    calls: HashMap<usize, Var>,
    /// The view of a text.
    text: Option<Var>,
    /// Tokens that code reads, which the objects of themes need.
    tokens: BTreeSet<TokenId>,
    /// How many themes and tokens there were when those objects were made last.
    finished_themes: (usize, usize),
    theme_items: Vec<Item>,
    /// Constants for the runtime, by their text.
    scripts: HashMap<String, Var>,
    /// Gestures claim presses.
    can_claim: bool,
    /// Components that are told what to do with their roots.
    dressed: Option<HashSet<CompId>>,
    /// The patterns of the routes, and what each shows.
    routes: Option<Var>,
    pages: Option<Var>,
}

impl Views<'_> {
    /// The objects of the themes that something uses.
    pub(super) fn take_themes(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.theme_items)
    }
}

/// Something that is done again when one of these cells has changed.
struct Piece {
    bits: u32,
    stmts: Vec<Stmt>,
}

/// The views of a component or block while their code is generated.
pub(super) struct Frame {
    block: BlockId,
    /// The owner of components, places and effects in it.
    owner: Var,
    /// The cells that have changed, in the function that brings the views up to date.
    changed: Var,
    /// What has to be there before anything of the views is made.
    first: Vec<Stmt>,
    make: Vec<Stmt>,
    update: Vec<Piece>,
    /// What needs everything to be made.
    last: Vec<Stmt>,
    /// The first bit that no cell around has.
    next_bit: u32,
    /// Something in it marks, waits or does something when it is removed.
    is_owner: bool,
    /// The views that are being generated are in a list that makes only what is near.
    is_lazy: bool,
    /// Something that makes components or blocks is done by the function that brings the views up to date, so all of them have to be from now on.
    loud: bool,
    /// What is generated now belongs to a node that a piece makes.
    is_late: bool,
    /// Owners that a piece makes, so what belongs to them has to wait for it.
    late_owners: Vec<Var>,
    /// The bits of a theme that a view around gives.
    theme_bits: u32,
    /// Its outermost views are those of the component.
    is_root: bool,
    /// The views that are being generated are among those.
    at_root: bool,
    /// What is generated now is only made when the size of the component is known.
    knows_size: bool,
    /// Variables that stand for the node behind a component, until that is known.
    holes: Vec<(Var, Hole)>,
    /// `let`s that a piece sets, or that may need one of those.
    lets: Vec<CellId>,
    /// Views that are values and were made already, by the address of their expression. The same block can be generated again for another place, which
    /// doesn't see these.
    made: HashMap<usize, js::Expr>,
}

impl Frame {
    /// The cells that anything in it depends on.
    fn uses(&self) -> u32 {
        self.update.iter().fold(0, |bits, piece| bits | piece.bits)
    }

    const fn is_loud(&self) -> bool {
        self.loud
    }
}

/// The last bit is shared by all cells that didn't get one of their own.
const LAST_BIT: u32 = 1 << 30;

/// Gives a bit, and moves on to the next one.
pub(super) const fn take_bit(next: &mut u32) -> u32 {
    let bit = *next;
    if bit != LAST_BIT {
        *next = bit << 1;
    }
    bit
}

impl<'p> Gen<'p> {
    /// Everything about the views of the program.
    pub(super) fn plan(&mut self) -> Rc<Plan<'p>> {
        if let Some(plan) = &self.views.plan {
            return plan.clone();
        }
        let wanted = self.wanted();
        let plan = Rc::new(Plan::of(self.program, self.options, wanted));
        self.missing.extend(plan.too_much.iter().map(|at| Missing {
            what: "a style with so many conditions for the size of one view".into(),
            at: *at,
        }));
        self.missing.extend(plan.unsaid.iter().map(|at| {
            Missing {
            what: "a style that depends on whether each of several views in one has something in it"
                .into(),
            at: *at,
        }
        }));
        self.views.plan = Some(plan.clone());
        plan
    }

    /// Whether anything that was generated shows views.
    pub fn has_views(&self) -> bool {
        self.views.plan.is_some()
    }

    pub(super) fn view_facts(&mut self) -> Rc<facts::Facts> {
        if let Some(facts) = &self.views.facts {
            return facts.clone();
        }
        let facts = facts::Facts::of(
            self.program,
            &self.services,
            &self.options.entry.open(self.program),
            self.options.entry == crate::Entry::Tests,
        );
        let facts = Rc::new(facts);
        self.views.facts = Some(facts.clone());
        facts
    }

    /// Which views something can come, go or change its place beside.
    fn beside(&mut self) -> Rc<Beside> {
        if let Some(beside) = &self.views.beside {
            return beside.clone();
        }
        let (plan, facts) = (self.plan(), self.view_facts());
        let beside = Rc::new(Beside::of(&plan, &facts, &self.services));
        self.views.beside = Some(beside.clone());
        beside
    }

    /// Handlers that nothing would happen without.
    fn silent(&mut self) -> Rc<HashSet<FuncId>> {
        if let Some(silent) = &self.views.silent {
            return silent.clone();
        }
        let silent = Rc::new(silent::silent(&self.plan()));
        self.views.silent = Some(silent.clone());
        silent
    }

    /// The same, if any views have been generated.
    pub(super) fn known_silent(&self) -> Option<&HashSet<FuncId>> {
        self.views.silent.as_deref()
    }

    /// Whether effects can be noticed in the middle of an update, so that views have to be made and updated exactly in their order.
    fn is_ordered(&mut self) -> bool {
        self.view_facts().is_ordered
    }

    // Frames

    fn frame(&mut self) -> &mut Frame {
        self.views.frames.last_mut().expect("views are generated")
    }

    /// Generates views in a frame of their own.
    fn in_frame<T>(
        &mut self,
        block: BlockId,
        owner: Var,
        next_bit: u32,
        f: impl FnOnce(&mut Self) -> T,
    ) -> (Frame, T) {
        let changed = self.changing_var("d");
        let outer = self.views.frames.last();
        let theme_bits = outer.map_or(0, |frame| frame.theme_bits);
        let is_root = outer.is_none_or(|frame| frame.at_root);
        let knows_size = outer.is_some_and(|frame| frame.knows_size);
        self.views.frames.push(Frame {
            block,
            owner,
            changed,
            first: Vec::new(),
            make: Vec::new(),
            update: Vec::new(),
            last: Vec::new(),
            next_bit,
            is_owner: false,
            is_lazy: false,
            loud: false,
            is_late: false,
            late_owners: Vec::new(),
            theme_bits,
            is_root,
            at_root: is_root,
            knows_size,
            holes: Vec::new(),
            lets: Vec::new(),
            made: HashMap::new(),
        });
        let result = f(self);
        let frame = self.views.frames.pop().expect("it was put there");
        (frame, result)
    }

    /// A statement that makes something.
    fn make(&mut self, stmt: Stmt) {
        self.frame().make.push(stmt);
    }

    /// Something that is done when the views are made, and again when one of these cells has changed.
    fn piece(&mut self, bits: u32, stmts: Vec<Stmt>) {
        if stmts.is_empty() {
            return;
        }
        if bits == 0 && self.frame().update.is_empty() {
            self.frame().make.extend(stmts);
            return;
        }
        if let Some(last) = self.frame().update.last_mut()
            && last.bits == bits
        {
            last.stmts.extend(stmts);
            return;
        }
        self.frame().update.push(Piece { bits, stmts });
    }

    /// The same, for what never changes and may be done before everything that does.
    fn once(&mut self, stmts: Vec<Stmt>) {
        if !self.frame().is_late {
            self.frame().make.extend(stmts);
            return;
        }
        // The node that this is about is made by a piece, so it has to wait for it.
        let mut late = Vec::with_capacity(stmts.len());
        for stmt in stmts {
            match stmt.kind {
                Js::Let(_, parts) => {
                    for (name, value) in parts {
                        let js::tree::Binding::Var(var) = name else {
                            unreachable!("only code of the program takes values apart")
                        };
                        self.make(Stmt::variable(var, None));
                        late.extend(value.map(|value| Stmt {
                            kind: Js::Expr(js::Expr::assign(var.into(), value)),
                            at: stmt.at,
                        }));
                    }
                }
                _ => late.push(stmt),
            }
        }
        self.piece(0, late);
    }

    /// Something that is done when the views are made, after everything that comes before it.
    fn when_new(&mut self, stmts: Vec<Stmt>) {
        if self.frame().is_loud() {
            self.piece(0, stmts);
        } else {
            self.once(stmts);
        }
    }

    /// [`Gen::once`] for something that belongs to the owner.
    fn once_owned(&mut self, stmts: Vec<Stmt>) {
        let owner = self.frame().owner;
        if self.frame().late_owners.contains(&owner) {
            self.when_new(stmts);
        } else {
            self.once(stmts);
        }
    }

    /// A piece that makes components or blocks.
    fn loud_piece(&mut self, bits: u32, stmts: Vec<Stmt>) {
        self.frame().loud = true;
        self.frame().update.push(Piece { bits, stmts });
    }

    /// The component whose views are being generated.
    fn current_comp(&self) -> CompId {
        self.body.cells.comp().expect("views are in a component")
    }

    /// The cells that have changed.
    fn changed_cells(&mut self) -> js::Expr {
        self.frame().changed.into()
    }

    /// `d & bits`
    fn has_changed(&mut self, bits: u32) -> js::Expr {
        let d = self.changed_cells();
        js::Expr::binary(Binary::BitAnd, d, js::Expr::int(bits.into()))
    }

    /// `d < 0`: the views are being made.
    fn is_new(&mut self) -> js::Expr {
        let d = self.changed_cells();
        js::Expr::binary(Binary::Lt, d, js::Expr::int(0))
    }

    /// The function that brings views up to date, and its first call. `values` are those that a block gets, and `first` what it does with them.
    fn updater(
        &mut self,
        owner: Var,
        frame: &mut Frame,
        params: Vec<(js::tree::Binding, Option<js::Expr>)>,
        first: Vec<Stmt>,
        args: Vec<js::Expr>,
    ) -> Option<Stmt> {
        let pieces = std::mem::take(&mut frame.update);
        if pieces.is_empty() && first.is_empty() {
            return None;
        }
        let d = js::Expr::from(frame.changed);
        let mut body = first;
        for piece in pieces {
            if piece.bits == 0 {
                let test = js::Expr::binary(Binary::Lt, d.clone(), js::Expr::int(0));
                body.push(Stmt::new(Js::If(test, piece.stmts, Vec::new())));
            } else {
                let bits = js::Expr::int(piece.bits.into());
                let test = js::Expr::binary(Binary::BitAnd, d.clone(), bits);
                body.push(Stmt::new(Js::If(test, piece.stmts, Vec::new())));
            }
        }
        let mut func = js::Func::arrow(vec![frame.changed], body);
        func.params.extend(params);
        let set = js::Expr::assign(js::Expr::from(owner).member("_u"), func.into());
        let mut all = vec![js::Expr::int(-1)];
        all.extend(args);
        Some(Stmt::expr(js::Expr::call(set, all, Span::default())))
    }

    // Cells

    /// The bits of the cells that the value of a code depends on.
    fn bits_of(&self, code: &Code) -> u32 {
        self.bits_besides(code, &|_| false)
    }

    /// The same without the theme if only parts of it ask for that which `skips` finds.
    fn bits_besides(&self, code: &Code, skips: &dyn Fn(&Expr) -> bool) -> u32 {
        let Some(comp) = self.body.cells.comp() else {
            return 0;
        };
        let mut read = BitSet::new();
        self.reads(code, &mut read);
        let cells: Vec<CellId> = read.iter().map(mosaic_base::Idx::new).collect();
        let mut bits = self.bits_of_calls(code);
        for id in cells {
            bits |= self.sources(comp, id, &mut BitSet::new());
        }
        bits | self.bits_of_tokens(code, skips)
    }

    /// A template, which equal ones share.
    fn template(&mut self, html: String, has_many: bool) -> Var {
        if let Some(var) = self.views.templates.get(&(html.clone(), has_many)) {
            return *var;
        }
        let var = self.var("T");
        let mut args = vec![js::Expr::str(&html)];
        if has_many {
            args.push(js::Expr::Bool(true));
        }
        if has_many || html.starts_with("<!") {
            self.uses(Part::SEVERAL);
        }
        let value = self.call("template", args, Span::default());
        self.count += 1;
        let item = Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        };
        self.items.push((Order::Constant(self.count), item));
        self.views.templates.insert((html, has_many), var);
        var
    }

    /// Notes that the program uses a part of the runtime.
    pub(in crate::code) fn uses(&mut self, part: Part) {
        self.asks.note(part.name(), self.site());
        self.runtime.parts.add(part);
    }

    /// What code is being generated for.
    pub(in crate::code) fn site(&self) -> Site {
        let at = match self.views.at {
            Some(at) if !self.views.frames.is_empty() => at,
            _ => self.at,
        };
        Site {
            comp: self.body.cells.comp(),
            at,
        }
    }

    /// The plan, if anything that was generated shows views.
    pub(in crate::code) fn known_plan(&self) -> Option<Rc<Plan<'p>>> {
        self.views.plan.clone()
    }

    /// `owner._name`
    pub(in crate::code) fn member(of: impl Into<js::Expr>, name: &str) -> js::Expr {
        of.into().named(Name::new(name))
    }
}

/// Puts an expression where a variable stands for it.
pub(super) fn replace_var(e: &mut js::Expr, var: Var, by: &js::Expr) {
    struct Replace<'a>(Var, &'a js::Expr);
    impl VisitMut for Replace<'_> {
        fn expr(&mut self, e: &mut js::Expr) {
            if matches!(e, js::Expr::Var(var) if *var == self.0) {
                *e = self.1.clone();
            } else {
                walk_mut::expr(self, e);
            }
        }
    }
    Replace(var, by).expr(e);
}

/// Components whose properties can get other values, and which.
type Moving = HashSet<(CompId, CellId)>;
