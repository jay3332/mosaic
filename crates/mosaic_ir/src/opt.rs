//! Makes a program faster and smaller without changing what it does.
//!
//! - [`OptLevel::Dev`] only evaluates what is constant as a whole: constants, the values of tokens in every theme, and codes of views, so that
//!   static styles are static data from the first build on. A property that is computed from tokens alone, such as `color.accent.lighter(0.05)`,
//!   becomes a [derived token](crate::Token::derived). Functions stay as they were written.
//! - [`OptLevel::Release`] also evaluates constant parts of code, picks branches, puts small functions and function values in place of
//!   their calls, and takes out what isn't used: locals, functions, cells, properties and views. It knows the whole program, so a context that
//!   nothing provides with another value than its own is a constant, and so is a token with one value in all themes that can be in force.
//!
//! What stays the same: every value down to the bits of a `float`, whether, where and in which order something stops the program, has
//! an effect or prints, and what the tests of a program see. What waits for the size of its instance, what an instance is told about it, and
//! when an `async computed` runs again also stay, because [`text`] has written them down before. Pure code may be evaluated less often, and pure code whose result is never used not
//! at all when it can't stop the program. Properties and cells that nothing reads are taken out with what computes them, since a cell is
//! only computed when it is read.
//!
//! It works on the result of [`crate::mono`]; programs with type parameters are left as they are.

mod cells;
mod cleanup;
mod constants;
mod counts;
mod eval;
pub mod evaluate;
mod events;
pub(crate) mod facts;
mod fields;
mod inline;
mod intrinsic;
mod json;
mod languages_of_code;
pub mod paths;
mod rows;
mod shape;
mod simplify;
mod tail;
mod value;
mod views;

use std::cell::Cell;

use mosaic_base::{BitSet, Idx, IndexVec, Span, Symbol};

use crate::{
    CellKind, Code, CompId, Component, Const, Expr, ExprKind, Func, FuncBody, FuncId, Local,
    LocalId, Optimize, Program, Stmt, StmtKind, TypeTable, View, effects, mono, text,
    visit::{VisitorMut, write},
};
use constants::Constants;
pub use constants::growing;
use counts::Counts;
use facts::Facts;
use fields::Fields;
use simplify::Body;
use value::Value;

/// How much to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OptLevel {
    /// Nothing.
    None,
    /// What keeps code as it was written.
    #[default]
    Dev,
    /// Everything.
    Release,
}

/// What [`opt`] does.
#[derive(Clone, Debug)]
pub struct OptOptions {
    /// How much to do.
    pub level: OptLevel,
    /// What to favor when making code faster would make it larger.
    pub favor: Optimize,
    /// How much work evaluating a part of the code may take, in steps of about one expression each. For constants and tokens it's always
    /// [`evaluate::MOST_WORK`].
    pub steps: u64,
    /// Keep functions, components and other declarations that nothing uses.
    pub keep_unused: bool,
    /// Functions that stay calls, by their names without types, because what makes the program has something better than their code.
    pub stay: &'static [&'static str],
    /// The address of a picture that comes with the program, by its name, if what runs the program is known. Then a text that has such an address
    /// in it can be made now, and otherwise the running program makes it.
    pub address_of: Option<fn(&str) -> String>,
    /// Whether what makes the program uses the versions of kernels that work on lanes. A kernel that has some isn't put into another one then.
    pub versions: bool,
    /// How the program follows the size of text that a person has chosen, if its app does.
    pub sizes: Sizes,
}

/// What becomes of the themes of a program whose app follows the size of text.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sizes {
    /// The program is only shown in the usual size, so it doesn't follow it any more.
    #[default]
    Usual,
    /// It gets them once for each of [`mosaic_abi::TEXT_SIZES`]: first those that it has, then all of them again for the next step.
    Each,
    /// They stay as they are, for what works that out while the program runs.
    Running,
}

impl Default for OptOptions {
    fn default() -> Self {
        Self {
            level: OptLevel::Dev,
            favor: Optimize::Balanced,
            steps: 100_000,
            keep_unused: false,
            stay: &[],
            address_of: None,
            versions: true,
            sizes: Sizes::Usual,
        }
    }
}

impl OptOptions {
    /// Everything there is, favoring speed, size or neither.
    pub fn release(favor: Optimize) -> Self {
        Self {
            level: OptLevel::Release,
            favor,
            ..Self::default()
        }
    }
}

/// Most times that everything is gone over.
const ROUNDS: u32 = 3;

/// The same as long as each time leaves out more: what only one part of a program needed goes with it, and then what only that needed.
const MOST_ROUNDS: u32 = 8;

/// Optimizes a program, whose effects have to be up to date as [`crate::mono`] leaves them.
pub fn opt(mut program: Program, options: &OptOptions) -> Program {
    let generic = program.funcs.iter().any(|f| !f.generics.is_empty())
        || program.comps.iter().any(|c| !c.generics.is_empty());
    if options.level == OptLevel::None || generic {
        return program;
    }
    if options.sizes == Sizes::Usual
        && let Some(app) = &mut program.app
    {
        app.follows_text_size = false;
    }
    if let Some(address_of) = options.address_of {
        put_addresses(&mut program, address_of);
    }
    // For programs that don't come from `mono`.
    text::record(&mut program);
    // Evaluating parts of code all over a program can't take longer than this.
    let left = Cell::new(options.steps.saturating_mul(200));
    if options.level == OptLevel::Dev {
        Constants::fold(&mut program, options, &left, true);
    } else {
        // What one round leaves out or writes down lets the next one see more.
        let mut before = facts::fingerprint_all(&program);
        let mut parts_before = count_parts(&program);
        let mut round = 0;
        let mut last = ROUNDS;
        while round < last {
            let constants = Constants::fold(&mut program, options, &left, round == 0);
            let mut this = Round {
                constants: &constants,
                options,
                left: &left,
                facts: Facts::new(&program),
                fields: Fields::of(&program),
                counts: Counts::of(&program, &constants.globals),
            };
            this.simplify(&mut program);
            views::simplify(&mut program, &this.facts);
            if !options.keep_unused {
                cells::leave_unread(&mut program);
            }
            effects::compute(&mut program);
            let facts = Facts::new(&program);
            cells::remove_unused(&mut program, &facts);
            events::leave_unsent(&mut program);
            if !options.keep_unused {
                program = prune(program);
            }
            // Small functions are in place of their calls after the first round. The new kernels need one too.
            if round == 0 && rows::join(&mut program, options.versions) {
                effects::compute(&mut program);
                last += 1;
            }
            // By now the texts of files are constants. What only the colors needed goes one part after the other.
            if round == 0 && languages_of_code::leave_out(&mut program) {
                last += 1;
            }
            round += 1;
            let parts = count_parts(&program);
            if round == last && parts < parts_before && last < MOST_ROUNDS {
                last += 1;
            }
            parts_before = parts;
            let after = facts::fingerprint_all(&program);
            if after == before {
                break;
            }
            before = after;
        }
    }
    if options.level == OptLevel::Release {
        effects::compute(&mut program);
    }
    program
}

/// How many functions, components, cells and blocks there are.
fn count_parts(program: &Program) -> usize {
    let of_comps = program.comps.iter();
    let of_comps = of_comps.map(|comp| 1 + comp.cells.len() + comp.blocks.len());
    program.funcs.len() + of_comps.sum::<usize>()
}

/// Writes the addresses of pictures into a program.
fn put_addresses(program: &mut Program, address_of: fn(&str) -> String) {
    struct Put {
        func: FuncId,
        address_of: fn(&str) -> String,
    }

    impl VisitorMut for Put {
        fn expr(&mut self, e: &mut Expr) {
            write::walk_expr(self, e);
            if let ExprKind::Call(func, _, values) = &e.kind
                && *func == self.func
                && let [
                    Expr {
                        kind: ExprKind::Const(Const::Str(name)),
                        ..
                    },
                ] = &values[..]
            {
                let address = Symbol::new(&(self.address_of)(name.as_str()));
                e.kind = ExprKind::Const(Const::Str(address));
            }
        }
    }

    let is_it = |func: &Func| matches!(&func.body, FuncBody::Intrinsic(name) if name.as_str() == "asset_address");
    let found = program
        .funcs
        .indices()
        .find(|func| is_it(&program.funcs[*func]));
    if let Some(func) = found {
        write::walk_program(&mut Put { func, address_of }, program);
    }
}

/// Leaves out what isn't used. Whatever `mono` kept because of its options is still marked.
fn prune(program: Program) -> Program {
    let backup = program.clone();
    // Nothing is generic anymore, so there is nothing that could go wrong.
    mono::mono(program).unwrap_or(backup)
}

/// How large things may get.
#[derive(Clone, Copy)]
struct Budget {
    /// A function of this size is always put in place of its calls.
    small: u32,
    /// One that is called in a single place may have this size.
    once: u32,
    /// One that takes a function value may have this size, and so may that function value.
    higher: u32,
    /// Most a body may grow besides doubling.
    growth: u32,
    /// Most expressions for a value that is written down in place of what computes it.
    value: usize,
}

impl Budget {
    const fn new(favor: Optimize) -> Self {
        match favor {
            Optimize::Balanced => Self {
                small: 10,
                once: 80,
                higher: 60,
                growth: 400,
                value: 64,
            },
            Optimize::Speed => Self {
                small: 40,
                once: 200,
                higher: 200,
                growth: 2000,
                value: 256,
            },
            Optimize::Size | Optimize::Memory => Self {
                small: 3,
                once: 80,
                higher: 24,
                growth: 100,
                value: 16,
            },
        }
    }
}

/// What simplifying a body can look up.
struct Cx<'a> {
    program: &'a Program,
    facts: &'a Facts,
    /// The component that the body belongs to.
    comp: Option<CompId>,
    /// Values of constants, by [`crate::GlobalId`].
    globals: &'a [Option<Value>],
    /// Values of tokens that are the same in every theme, by [`crate::TokenId`].
    tokens: &'a [Option<Value>],
    /// Values of cells of the component that never change, by [`crate::CellId`].
    cells: &'a [Option<Value>],
    fields: &'a Fields,
    counts: &'a Counts,
    budget: Budget,
    steps: u64,
    left: &'a Cell<u64>,
    stay: &'static [&'static str],
}

impl Cx<'_> {
    /// Whether calls of this function stay, see [`OptOptions::stay`].
    fn stays(&self, f: &Func) -> bool {
        let name = f.name.as_str();
        !self.stay.is_empty() && self.stay.contains(&name.split('<').next().unwrap_or(name))
    }

    /// Work that may be spent on one constant.
    fn fuel(&self) -> u64 {
        self.steps.min(self.left.get())
    }

    fn droppable(&self, e: &Expr) -> bool {
        self.facts.droppable(self.program, self.comp, e)
    }

    fn spent(&self, amount: u64) {
        self.left.set(self.left.get().saturating_sub(amount));
    }
}

/// Going once over all code of a program.
struct Round<'a> {
    constants: &'a Constants,
    options: &'a OptOptions,
    left: &'a Cell<u64>,
    facts: Facts,
    fields: Fields,
    counts: Counts,
}

impl Round<'_> {
    fn simplify(&mut self, program: &mut Program) {
        let cells = cells::constant_cells(program, &self.constants.globals);
        let mounts = program.comps.iter().flat_map(|comp| &comp.mounts);
        let mounts: BitSet = mounts.map(|id| id.index()).collect();
        // Callees first, so that what is put in place of calls is already as small as it gets.
        for id in self.facts.order.clone() {
            self.func(program, &cells, id, mounts.contains(id.index()));
        }
        for id in program.comps.indices() {
            let empty = mono::empty_component(&program.comps[id]);
            let mut comp = std::mem::replace(&mut program.comps[id], empty);
            let cx = self.cx(program, Some(id), &cells[id]);
            Codes(&cx).component(&mut comp);
            program.comps[id] = comp;
        }
        for id in program.globals.indices() {
            let mut code = std::mem::replace(&mut program.globals[id].value, nothing());
            run_code(&self.cx(program, None, &[]), &mut code);
            program.globals[id].value = code;
        }
        for id in program.contexts.indices() {
            let mut code = std::mem::replace(&mut program.contexts[id].default, nothing());
            run_code(&self.cx(program, None, &[]), &mut code);
            program.contexts[id].default = code;
        }
        if let Some(mut app) = program.app.take() {
            let cx = self.cx(program, None, &[]);
            for (_, provided) in &mut app.provides {
                Codes(&cx).provided(provided);
            }
            program.app = Some(app);
        }
    }

    fn cx<'c>(
        &'c self,
        program: &'c Program,
        comp: Option<CompId>,
        cells: &'c [Option<Value>],
    ) -> Cx<'c> {
        Cx {
            comp,
            program,
            facts: &self.facts,
            globals: &self.constants.globals,
            tokens: &self.constants.tokens,
            cells,
            fields: &self.fields,
            counts: &self.counts,
            budget: Budget::new(self.options.favor),
            steps: self.options.steps,
            left: self.left,
            stay: self.options.stay,
        }
    }

    fn func(
        &mut self,
        program: &mut Program,
        cells: &IndexVec<CompId, Vec<Option<Value>>>,
        id: FuncId,
        is_mount: bool,
    ) {
        let func = &mut program.funcs[id];
        let FuncBody::Expr(_) = &func.body else {
            return;
        };
        // While it isn't in the program, it can't be put into itself.
        let FuncBody::Expr(mut body) = std::mem::replace(&mut func.body, FuncBody::None) else {
            return;
        };
        let mut locals = std::mem::take(&mut func.locals);
        let given = (func.captures + func.params) as usize;
        let result = func.inout_self.then_some(LocalId(func.captures));
        let comp = func.owner.map(|(comp, _)| comp);
        let cells = comp.map_or(&[][..], |comp| &cells[comp]);
        let own = is_mount.then(|| direct_defers(&body));
        run_body(
            &self.cx(program, comp, cells),
            &mut locals,
            given,
            result,
            &mut body,
        );
        // What stands directly in a `mount` waits until the instance is removed. The `defer` of a function that became part of it
        // doesn't, so it keeps a block of its own.
        if own.is_some_and(|own| direct_defers(&body).iter().any(|span| !own.contains(span))) {
            let (ty, span) = (body.ty, body.span);
            let inner = Stmt {
                kind: StmtKind::Expr(body),
                span,
            };
            body = Expr::new(ExprKind::Block(vec![inner], None), ty, span);
        }
        self.facts.funcs[id].size = facts::size(&body);
        let func = &mut program.funcs[id];
        func.locals = locals;
        func.body = FuncBody::Expr(body);
    }
}

/// Where the `defer`s stand that belong to this block itself.
fn direct_defers(e: &Expr) -> Vec<Span> {
    let stmts = match &e.kind {
        ExprKind::Block(stmts, _) => &stmts[..],
        _ => &[],
    };
    let defers = stmts
        .iter()
        .filter(|s| matches!(s.kind, StmtKind::Defer(_)));
    defers.map(|s| s.span).collect()
}

fn run_body(
    cx: &Cx<'_>,
    locals: &mut IndexVec<LocalId, Local>,
    given: usize,
    result: Option<LocalId>,
    body: &mut Expr,
) {
    // The second time sees what the first one brought together.
    for _ in 0..2 {
        let before = facts::fingerprint(body);
        Body::run(cx, locals, body);
        cleanup::run(cx, locals, given, result, body);
        if facts::fingerprint(body) == before {
            break;
        }
    }
}

fn run_code(cx: &Cx<'_>, code: &mut Code) {
    if value::is_scalar(&code.expr) {
        code.locals = IndexVec::new();
        return;
    }
    run_body(cx, &mut code.locals, 0, None, &mut code.expr);
}

/// Stands in for a code that is being worked on.
fn nothing() -> Code {
    Code::constant(shape::void(mosaic_base::Span::default()))
}

/// Simplifies every code of a component except those of specs, which say what they mean as they are written.
struct Codes<'a>(&'a Cx<'a>);

impl VisitorMut for Codes<'_> {
    fn code(&mut self, code: &mut Code) {
        run_code(self.0, code);
    }
    fn view(&mut self, block: crate::BlockId, view: &mut View) {
        let old = match view {
            View::For { iter, .. } => Some(iter.clone()),
            _ => None,
        };
        write::walk_view(self, block, view);
        // What surely stops has no items, and so no type for them. It is found only in programs that have a mistake, so it stays as it was.
        if let (View::For { iter, .. }, Some(old)) = (view, old)
            && iter.expr.ty == TypeTable::NEVER
        {
            *iter = old;
        }
    }
    fn cell_decl(&mut self, cell: &mut crate::Cell) {
        let old = match &cell.kind {
            CellKind::Async { call, .. } => Some(call.clone()),
            _ => None,
        };
        write::walk_cell(self, cell);
        // In the same way, a call whose input surely stops stays a call.
        if let (CellKind::Async { call, .. }, Some(old)) = (&mut cell.kind, old)
            && call.expr.ty == TypeTable::NEVER
        {
            *call = old;
        }
    }
    fn spec(&mut self, _: &mut crate::Spec) {}
    fn component(&mut self, comp: &mut Component) {
        write::walk_component(self, comp);
    }
}
