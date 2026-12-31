//! Which piles there can be around each component and in each block.

use std::collections::{BTreeSet, HashSet};

use mosaic_abi::PropId;
use mosaic_base::{BitSet, Idx, IndexVec};

use super::{PileId, Stacks, Window};
use crate::{
    Attr, BlockId, CellId, CellKind, Code, CompId, CompUse, Const, ContextId, DimensionKind, Expr,
    ExprKind, FuncBody, Local, LocalId, Node, OpaqueId, Pattern, Program, Render, Stmt, StmtKind,
    ThemeId, Ty, TyId, View,
    visit::{Visitor, read},
};

/// The piles that there can be at the places of a program.
///
/// This is the smallest answer that can be found by following names, `if`, `match` and `none` through constants, `let`, computed
/// values and functions. For any other theme it takes all that stand as a value somewhere in the program, and for a view that
/// it can't follow, such as one in a list, those of all places that show such a view. So there can be more than there will be, but none is missing.
///
/// A component that nobody shows counts as shown in a window, and without an `app`, so does everything that is exported. What
/// tests render isn't in it, unless somebody asks for that with [`Self::find`].
#[derive(Clone, Debug)]
pub struct Places {
    /// What there is around, by the number of the place.
    sets: Vec<BitSet>,
    /// The place of each component. Those of its blocks come behind it.
    comps: IndexVec<CompId, usize>,
    /// Each pile that a `theme:` puts somewhere, with the one that is around it there.
    pairs: BTreeSet<(PileId, PileId)>,
}

/// What puts a theme on others.
pub trait Lay {
    /// The pile with this theme on top, as [`Stacks::on`].
    fn on(&mut self, pile: PileId, theme: ThemeId, is_dark: Option<bool>) -> PileId;
    /// The pile of a window that a test gives a theme, as [`Stacks::alone`].
    fn alone(&mut self, theme: ThemeId, is_dark: Option<bool>) -> PileId;
}

impl Lay for &Stacks {
    fn on(&mut self, pile: PileId, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        Stacks::on(self, pile, theme, is_dark)
    }

    fn alone(&mut self, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        Stacks::alone(self, theme, is_dark)
    }
}

impl Places {
    /// Finds the piles of a program in windows like these.
    pub fn of(program: &Program, mut stacks: &Stacks, windows: &[Window]) -> Self {
        let mut finder = Finder::new(program, false);
        finder.program();
        let windows = windows.iter().map(|window| stacks.window(*window).index());
        finder.solve(&mut stacks, windows.collect())
    }

    /// The same with something else that knows what a theme makes of others. `windows` are the piles of the windows. `has_tests` is for what tests and
    /// explorations show.
    pub fn find(program: &Program, lay: &mut dyn Lay, windows: &[PileId], has_tests: bool) -> Self {
        let mut finder = Finder::new(program, has_tests);
        finder.program();
        finder.solve(lay, windows.iter().map(|pile| pile.index()).collect())
    }

    /// The piles that there can be around a component: the themes for its computed values, functions and handlers.
    pub fn around(&self, comp: CompId) -> impl Iterator<Item = PileId> + '_ {
        self.sets[self.comps[comp]].iter().map(PileId::new)
    }

    /// The piles that there can be in a block, outside of the views in it that have a theme of their own.
    pub fn in_block(&self, comp: CompId, block: BlockId) -> impl Iterator<Item = PileId> + '_ {
        let place = self.comps[comp] + 1 + block.index();
        self.sets[place].iter().map(PileId::new)
    }

    /// Every pile that there can be somewhere.
    pub fn all(&self) -> impl Iterator<Item = PileId> + '_ {
        let mut all = BitSet::default();
        for set in &self.sets {
            all.union_with(set);
        }
        all.iter().map(PileId::new).collect::<Vec<_>>().into_iter()
    }

    /// Each pile that a `theme:` puts somewhere, with the one that is around it there first.
    pub fn pairs(&self) -> &BTreeSet<(PileId, PileId)> {
        &self.pairs
    }
}

/// Where a view is that can't be followed.
const ANYWHERE: usize = 0;
/// Directly in a window.
const WINDOW: usize = 1;

/// The themes that a `theme:` can put on top.
#[derive(Clone, Default)]
struct Choice {
    tops: Vec<(ThemeId, Option<bool>)>,
    /// It can also be `none`, which leaves everything as it is around.
    is_none: bool,
    /// It is what a test gives a window, and nothing lies below it.
    is_alone: bool,
}

impl Choice {
    fn add(&mut self, tops: &[(ThemeId, Option<bool>)]) {
        for top in tops {
            if !self.tops.contains(top) {
                self.tops.push(*top);
            }
        }
    }

    fn apply(&self, lay: &mut dyn Lay, around: &BitSet) -> BitSet {
        let mut set = if self.is_none {
            around.clone()
        } else {
            BitSet::default()
        };
        for (theme, is_dark) in &self.tops {
            if self.is_alone {
                set.insert(lay.alone(*theme, *is_dark).index());
                continue;
            }
            for pile in around.iter().map(PileId::new) {
                set.insert(lay.on(pile, *theme, *is_dark).index());
            }
        }
        set
    }
}

/// Whatever is around one place is around another too, after a `theme:` between them.
struct Step {
    to: usize,
    choice: Option<Choice>,
}

struct Finder<'p> {
    program: &'p Program,
    steps: Vec<Vec<Step>>,
    comps: IndexVec<CompId, usize>,
    /// Every theme that stands as a value somewhere, in all forms that it can get.
    named: Vec<(ThemeId, Option<bool>)>,
    /// Views that are only used where it is known, by their addresses.
    followed: HashSet<*const Expr>,
    /// Code whose views have been given a place already.
    shown: HashSet<(usize, *const Expr)>,
    /// The component of the code that is looked at for views that can't be followed.
    comp: Option<CompId>,
    /// What tests show counts too.
    has_tests: bool,
    /// The themes that tests give the windows of all that they render.
    given: Vec<Choice>,
}

impl<'p> Finder<'p> {
    fn new(program: &'p Program, has_tests: bool) -> Self {
        let mut next = WINDOW + 1;
        let comps = program.comps.iter().map(|comp| {
            let place = next;
            next += 1 + comp.blocks.len() + comp.cells.len();
            place
        });
        let comps = comps.collect();
        Self {
            program,
            steps: (0..next).map(|_| Vec::new()).collect(),
            comps,
            named: Named::of(program),
            followed: HashSet::new(),
            shown: HashSet::new(),
            comp: None,
            has_tests,
            given: Vec::new(),
        }
    }

    // Places

    fn inside(&self, comp: CompId, block: BlockId) -> usize {
        self.comps[comp] + 1 + block.index()
    }

    /// Where a component shows the views that it is given in a property, or that a pattern has bound to a name.
    fn slot(&self, comp: CompId, cell: CellId) -> usize {
        self.comps[comp] + 1 + self.program.comps[comp].blocks.len() + cell.index()
    }

    fn step(&mut self, from: usize, to: usize) {
        self.steps[from].push(Step { to, choice: None });
    }

    /// The place under a `theme:`, if there is one among these attributes.
    fn under(&mut self, comp: Option<CompId>, at: usize, attrs: &[Attr]) -> usize {
        let Some(attr) = attrs.iter().find(|attr| attr.prop == PropId::Theme) else {
            return at;
        };
        let choice = self.choice(comp, &attr.value.locals, &attr.value.expr);
        self.after(at, choice)
    }

    fn after(&mut self, at: usize, choice: Choice) -> usize {
        let to = self.steps.len();
        self.steps.push(Vec::new());
        let choice = Some(choice);
        self.steps[at].push(Step { to, choice });
        to
    }

    /// The themes that code can give.
    fn choice(&self, comp: Option<CompId>, locals: &IndexVec<LocalId, Local>, e: &Expr) -> Choice {
        let mut themes = Themes {
            finder: self,
            choice: Choice::default(),
            seen: HashSet::new(),
        };
        themes.expr(comp, &Lets::of(locals, e), e);
        themes.choice
    }

    // Views

    fn program(&mut self) {
        let program = self.program;
        if let Some(app) = &program.app {
            let windows = app.windows.iter().map(|window| window.comp);
            let provided = app.provides.iter().map(|(_, provided)| provided.comp);
            for comp in windows.chain(provided) {
                self.step(WINDOW, self.comps[comp]);
            }
        }
        for (id, comp) in program.comps.iter_enumerated() {
            if program.app.is_none() && comp.exported {
                self.step(WINDOW, self.comps[id]);
            }
            if !comp.blocks.is_empty() {
                self.step(self.comps[id], self.inside(id, BlockId(0)));
            }
            for prop in &comp.props {
                if let Some(default) = &prop.default {
                    self.show(Some(id), self.slot(id, prop.cell), &default.expr);
                }
            }
            for (block, of) in comp.blocks.iter_enumerated() {
                for view in &of.views {
                    self.view_at(id, self.inside(id, block), view);
                }
            }
        }
        if self.has_tests {
            self.tests();
        }
        // Whatever is left over goes somewhere else.
        for (id, comp) in program.comps.iter_enumerated() {
            self.comp = Some(id);
            read::walk_component(self, comp);
        }
        for func in &program.funcs {
            self.comp = func.owner.map(|(comp, _)| comp);
            self.func(func);
        }
        self.comp = None;
        for global in &program.globals {
            self.code(&global.value);
        }
    }

    fn view_at(&mut self, comp: CompId, at: usize, view: &View) {
        match view {
            View::Node(node) => self.node_at(comp, at, node),
            View::Comp(usage) => self.usage(Some(comp), at, usage),
            View::If { then, or_else, .. } => {
                for block in [Some(*then), *or_else].into_iter().flatten() {
                    self.step(at, self.inside(comp, block));
                }
            }
            View::Match { value, arms, .. } => {
                for arm in arms {
                    self.bind(Some(comp), &arm.pattern, &value.expr);
                    self.step(at, self.inside(comp, arm.body));
                }
            }
            View::For { pattern, body, .. } => {
                self.unknown_in(comp, pattern);
                self.step(at, self.inside(comp, *body));
            }
            View::ProvideContext { body, .. } => {
                self.step(at, self.inside(comp, *body));
            }
            View::ProvideService { value, body, .. } => {
                self.step(at, self.comps[value.comp]);
                self.step(at, self.inside(comp, *body));
            }
            View::Slot { value, .. } => self.show(Some(comp), at, &value.expr),
        }
    }

    fn node_at(&mut self, comp: CompId, at: usize, node: &Node) {
        let at = self.under(Some(comp), at, &node.attrs);
        for usage in node.comp.iter().map(|usage| &**usage).chain(&node.gestures) {
            self.usage(Some(comp), at, usage);
        }
        for child in &node.children {
            self.view_at(comp, at, child);
        }
    }

    fn usage(&mut self, comp: Option<CompId>, at: usize, usage: &CompUse) {
        let at = self.under(comp, at, &usage.outer);
        self.step(at, self.comps[usage.comp]);
        for (cell, value) in &usage.props {
            self.show(comp, self.slot(usage.comp, *cell), &value.expr);
        }
        for gesture in &usage.outer_gestures {
            self.usage(comp, at, gesture);
        }
    }

    /// The views that this expression gives are shown at a place.
    fn show(&mut self, comp: Option<CompId>, at: usize, e: &Expr) {
        if !self.is_view(e.ty) || !self.shown.insert((at, e)) {
            return;
        }
        match &e.kind {
            ExprKind::ViewBlock(block) => {
                if let Some(comp) = comp {
                    self.step(at, self.inside(comp, *block));
                }
                self.followed.insert(e);
            }
            ExprKind::MakeView(usage) => {
                self.usage(comp, at, usage);
                self.followed.insert(e);
            }
            ExprKind::Cell(cell) => {
                let Some(comp) = comp else {
                    return self.shows_any(at);
                };
                match &self.program.comps[comp].cells[*cell].kind {
                    CellKind::Prop | CellKind::Bound => self.step(at, self.slot(comp, *cell)),
                    CellKind::Computed(code) | CellKind::Let(code) => {
                        self.show(Some(comp), at, &code.expr);
                    }
                    _ => self.shows_any(at),
                }
                self.followed.insert(e);
            }
            // The body of one is code of the component, too.
            ExprKind::Call(func, ..) | ExprKind::Closure(func, _) => {
                let program = self.program;
                let func = &program.funcs[*func];
                match &func.body {
                    FuncBody::Expr(body) => {
                        let comp = func.owner.map(|(comp, _)| comp);
                        self.show(comp, at, body);
                        for value in Lets::of(&func.locals, body).returned {
                            self.show(comp, at, value);
                        }
                    }
                    // What `Router()` shows: the page of any route.
                    FuncBody::Intrinsic(_) => {
                        for route in program.app.iter().flat_map(|app| &app.routes) {
                            self.step(at, self.comps[route.comp]);
                        }
                    }
                    _ => self.shows_any(at),
                }
                self.followed.insert(e);
            }
            // A slot with parameters.
            ExprKind::CallValue(e, _)
            | ExprKind::Some(e)
            | ExprKind::Convert(_, e)
            | ExprKind::Block(_, Some(e)) => self.show(comp, at, e),
            ExprKind::If(_, then, or_else) => {
                self.show(comp, at, then);
                if let Some(or_else) = or_else {
                    self.show(comp, at, or_else);
                }
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.show(comp, at, &arm.body);
                }
            }
            ExprKind::None | ExprKind::Panic(_) | ExprKind::Block(_, None) => {}
            _ => self.shows_any(at),
        }
    }

    /// A view is shown here that can't be followed.
    fn shows_any(&mut self, at: usize) {
        if at != ANYWHERE && self.steps[at].iter().all(|step| step.to != ANYWHERE) {
            self.step(at, ANYWHERE);
        }
    }

    /// Views in something that a pattern takes apart can't be followed.
    fn unknown_in(&mut self, comp: CompId, pattern: &Pattern) {
        for cell in Cells::of(pattern) {
            if self.is_view(self.program.comps[comp].cells[cell].ty) {
                self.shows_any(self.slot(comp, cell));
            }
        }
    }

    /// The views that this expression gives are shown wherever the names in a pattern are.
    fn bind(&mut self, comp: Option<CompId>, pattern: &Pattern, e: &Expr) {
        let Some(of) = comp else { return };
        if !self.is_view(e.ty) {
            return self.unknown_in(of, pattern);
        }
        for cell in Cells::of(pattern) {
            self.show(comp, self.slot(of, cell), e);
        }
    }

    fn render(&mut self, render: &Render) {
        let comp = self.comp;
        let mut given = self.given.clone();
        let own = render.contexts.iter().filter(|(id, _)| self.is_theme(*id));
        given.extend(own.map(|(_, e)| self.choice(comp, &IndexVec::new(), e)));
        self.rendered(render.comp, given);
        for (cell, value) in &render.props {
            self.show(comp, self.slot(render.comp, *cell), value);
        }
    }

    /// What a test or an exploration shows is in a window, or in one with a theme that is given.
    fn rendered(&mut self, comp: CompId, given: Vec<Choice>) {
        self.step(WINDOW, self.comps[comp]);
        for mut choice in given {
            choice.is_alone = true;
            let at = self.after(WINDOW, choice);
            self.step(at, self.comps[comp]);
        }
    }

    fn is_theme(&self, id: ContextId) -> bool {
        self.program.contexts[id].setting() == Some("theme")
    }

    fn tests(&mut self) {
        let program = self.program;
        for explore in &program.explores {
            let mut all = explore.vary.iter().chain(&explore.across);
            let has_themes = all.any(|of| matches!(of.what, DimensionKind::Theme));
            let named = Choice {
                tops: self.named.clone(),
                ..Choice::default()
            };
            let given = has_themes.then_some(named).into_iter().collect();
            self.rendered(explore.comp, given);
        }
        // What a test gives with its name counts for all that it renders, also in functions.
        let contexts = program.tests.iter().flat_map(|test| &test.contexts);
        let given = contexts.filter(|(id, _)| self.is_theme(*id));
        self.given = given
            .map(|(_, code)| self.choice(None, &code.locals, &code.expr))
            .collect();
    }

    /// Whether this is the type of a view, flat or in space, that of a function that gives one, or an optional one.
    fn is_view(&self, ty: TyId) -> bool {
        match self.program.types.get(ty) {
            Ty::View | Ty::ScenePart => true,
            Ty::Optional(inner) => self.is_view(*inner),
            Ty::Func { ret, .. } => self.is_view(*ret),
            _ => false,
        }
    }

    // The solution

    fn solve(mut self, lay: &mut dyn Lay, windows: BitSet) -> Places {
        let mut sets = vec![BitSet::default(); self.steps.len()];
        sets[ANYWHERE] = windows.clone();
        sets[WINDOW] = windows;
        self.spread(lay, &mut sets, vec![ANYWHERE, WINDOW]);
        // Those that nobody shows.
        let mut is_shown = vec![false; self.steps.len()];
        for step in self.steps.iter().flatten() {
            is_shown[step.to] = true;
        }
        for place in &self.comps {
            if sets[*place].is_empty() && !is_shown[*place] {
                sets[*place] = sets[WINDOW].clone();
                self.spread(lay, &mut sets, vec![*place]);
            }
        }
        // What is left are those that show each other, and what only these show. Of each circle, the first one counts.
        for place in &self.comps {
            if !sets[*place].is_empty() {
                continue;
            }
            let inside = self.inside_of(*place);
            let mut left = self.comps.iter().filter(|left| sets[**left].is_empty());
            if left.all(|left| inside.contains(*left) || !self.inside_of(*left).contains(*place)) {
                sets[*place] = sets[WINDOW].clone();
                self.spread(lay, &mut sets, vec![*place]);
            }
        }
        let mut pairs = BTreeSet::new();
        for (steps, around) in self.steps.iter().zip(&sets) {
            let choices = steps.iter().filter_map(|step| step.choice.as_ref());
            for choice in choices.filter(|choice| !choice.is_alone) {
                for pile in around.iter().map(PileId::new) {
                    let tops = choice.tops.iter();
                    pairs.extend(tops.map(|(theme, form)| (pile, lay.on(pile, *theme, *form))));
                }
            }
        }
        Places {
            sets,
            comps: std::mem::take(&mut self.comps),
            pairs,
        }
    }

    /// All places that a place leads to.
    fn inside_of(&self, place: usize) -> BitSet {
        let mut found = BitSet::default();
        let mut open = vec![place];
        while let Some(place) = open.pop() {
            let new = self.steps[place].iter().map(|step| step.to);
            open.extend(new.filter(|to| found.insert(*to)));
        }
        found
    }

    fn spread(&self, lay: &mut dyn Lay, sets: &mut [BitSet], mut open: Vec<usize>) {
        while let Some(place) = open.pop() {
            for Step { to, choice } in &self.steps[place] {
                let set = match choice {
                    Some(choice) => choice.apply(lay, &sets[place]),
                    None => sets[place].clone(),
                };
                if sets[*to].union_with(&set) {
                    open.push(*to);
                }
            }
        }
    }
}

/// The cells that a pattern gives a value to.
struct Cells(Vec<CellId>);

impl Cells {
    fn of(pattern: &Pattern) -> Vec<CellId> {
        let mut cells = Self(Vec::new());
        cells.pattern(pattern);
        cells.0
    }
}

impl Visitor for Cells {
    fn cell(&mut self, id: &CellId) {
        self.0.push(*id);
    }
}

/// Finds the views whose place isn't known.
impl Visitor for Finder<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Is(value, pattern) = &e.kind {
            self.bind(self.comp, pattern, value);
        }
        let is_source = matches!(
            e.kind,
            ExprKind::ViewBlock(_)
                | ExprKind::MakeView(_)
                | ExprKind::Cell(_)
                | ExprKind::Call(..)
                | ExprKind::Closure(..)
        );
        if is_source && !self.followed.contains(&std::ptr::from_ref(e)) {
            self.show(self.comp, ANYWHERE, e);
        }
        if let ExprKind::Render(render) = &e.kind
            && self.has_tests
        {
            self.render(render);
        }
        if let ExprKind::MakeService(comp, _) = &e.kind {
            self.step(ANYWHERE, self.comps[*comp]);
        }
        read::walk_expr(self, e);
    }
}

/// Finds which themes an expression can give.
struct Themes<'a, 'p> {
    finder: &'a Finder<'p>,
    choice: Choice,
    /// What has been looked at, by address.
    seen: HashSet<*const Expr>,
}

impl Themes<'_, '_> {
    fn code(&mut self, comp: Option<CompId>, code: &Code) {
        let lets = Lets::of(&code.locals, &code.expr);
        self.expr(comp, &lets, &code.expr);
    }

    fn expr(&mut self, comp: Option<CompId>, lets: &Lets<'_>, e: &Expr) {
        if !self.seen.insert(e) {
            return;
        }
        let program = self.finder.program;
        match &e.kind {
            ExprKind::Const(Const::Int(id)) => match u32::try_from(*id) {
                Ok(id) => self.choice.add(&[(ThemeId(id), None)]),
                Err(_) => self.any(e.ty),
            },
            ExprKind::None => self.choice.is_none = true,
            ExprKind::Some(e) | ExprKind::Convert(_, e) | ExprKind::Block(_, Some(e)) => {
                self.expr(comp, lets, e);
            }
            ExprKind::If(_, then, Some(or_else)) => {
                self.expr(comp, lets, then);
                self.expr(comp, lets, or_else);
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.expr(comp, lets, &arm.body);
                }
            }
            ExprKind::Local(id) => match lets.values.get(*id) {
                Some(Some(value)) => self.expr(comp, lets, value),
                _ => self.any(e.ty),
            },
            ExprKind::Global(id) => self.code(None, &program.globals[*id].value),
            ExprKind::Cell(id) => {
                let cell = comp.map(|comp| &program.comps[comp].cells[*id].kind);
                match cell {
                    Some(CellKind::Computed(code) | CellKind::Let(code)) => self.code(comp, code),
                    _ => self.any(e.ty),
                }
            }
            ExprKind::Call(id, _, args) => {
                let func = &program.funcs[*id];
                match &func.body {
                    FuncBody::Expr(body) if !func.is_async => {
                        let lets = Lets::of(&func.locals, body);
                        let comp = func.owner.map(|(comp, _)| comp);
                        self.expr(comp, &lets, body);
                        for value in &lets.returned {
                            self.expr(comp, &lets, value);
                        }
                        if lets.has_others {
                            self.any(e.ty);
                        }
                    }
                    FuncBody::Intrinsic(name) if form_of(name.as_str()).is_some() => {
                        let mut inner = Themes {
                            finder: self.finder,
                            choice: Choice::default(),
                            seen: HashSet::new(),
                        };
                        inner.expr(comp, lets, &args[0]);
                        let form = form_of(name.as_str());
                        let tops = inner.choice.tops.iter().map(|(theme, _)| (*theme, form));
                        self.choice.add(&tops.collect::<Vec<_>>());
                    }
                    _ => self.any(e.ty),
                }
            }
            // They never give a value.
            ExprKind::Panic(_) | ExprKind::Block(_, None) => {}
            _ => self.any(e.ty),
        }
    }

    /// It can be every theme that somebody names.
    fn any(&mut self, ty: TyId) {
        self.choice.add(&self.finder.named);
        self.choice.is_none |= matches!(self.finder.program.types.get(ty), Ty::Optional(_));
    }
}

/// The form that a function of the library makes of a theme.
fn form_of(name: &str) -> Option<bool> {
    match name {
        "theme.dark" => Some(true),
        "theme.light" => Some(false),
        _ => None,
    }
}

/// What is known about the locals and the results of a function.
struct Lets<'e> {
    /// The value of each local that is set once, in a block or a branch.
    values: IndexVec<LocalId, Option<&'e Expr>>,
    /// The values of every `return` in a block or a branch.
    returned: Vec<&'e Expr>,
    /// It can also return somewhere else, as in a loop.
    has_others: bool,
}

impl<'e> Lets<'e> {
    fn of(locals: &IndexVec<LocalId, Local>, e: &'e Expr) -> Self {
        /// Counts what leaves the function.
        struct Leaves(usize);
        impl Visitor for Leaves {
            fn stmt(&mut self, stmt: &Stmt) {
                self.0 += usize::from(matches!(stmt.kind, StmtKind::Return(_)));
                read::walk_stmt(self, stmt);
            }
            fn expr(&mut self, e: &Expr) {
                self.0 += usize::from(matches!(e.kind, ExprKind::Try { .. }));
                read::walk_expr(self, e);
            }
        }
        let mut leaves = Leaves(0);
        leaves.expr(e);
        let mut lets = Self {
            values: locals.iter().map(|_| None).collect(),
            returned: Vec::new(),
            has_others: false,
        };
        lets.look(locals, e);
        lets.has_others = leaves.0 != lets.returned.len();
        lets
    }

    fn look(&mut self, locals: &IndexVec<LocalId, Local>, e: &'e Expr) {
        let (stmts, last) = match &e.kind {
            ExprKind::Block(stmts, last) => (stmts, last),
            ExprKind::If(_, then, or_else) => {
                self.look(locals, then);
                or_else.iter().for_each(|e| self.look(locals, e));
                return;
            }
            ExprKind::Match(_, arms) => {
                arms.iter().for_each(|arm| self.look(locals, &arm.body));
                return;
            }
            ExprKind::Convert(_, e) => return self.look(locals, e),
            _ => return,
        };
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::Let(id, value) if !locals[*id].mutable => self.values[*id] = Some(value),
                StmtKind::Return(Some(value)) => self.returned.push(value),
                StmtKind::Expr(e) => self.look(locals, e),
                _ => {}
            }
        }
        last.iter().for_each(|e| self.look(locals, e));
    }
}

/// Every theme that stands as a value in a program, in all forms that it can get there: what the program can put in force besides the
/// themes of the app.
pub fn named(program: &Program) -> Vec<(ThemeId, Option<bool>)> {
    Named::of(program)
}

/// Finds every theme that stands as a value in a program, and which forms it makes of them.
struct Named<'p> {
    program: &'p Program,
    theme: OpaqueId,
    themes: Vec<ThemeId>,
    forms: Vec<Option<bool>>,
}

impl<'p> Named<'p> {
    fn of(program: &'p Program) -> Vec<(ThemeId, Option<bool>)> {
        let mut opaques = program.opaques.iter_enumerated();
        let Some((theme, _)) = opaques.find(|(_, ty)| ty.name == "Theme") else {
            return Vec::new();
        };
        let mut named = Self {
            program,
            theme,
            themes: Vec::new(),
            forms: vec![None],
        };
        read::walk_program(&mut named, program);
        let forms = &named.forms;
        let all = named.themes.iter();
        all.flat_map(|theme| forms.iter().map(|form| (*theme, *form)))
            .collect()
    }
}

impl Visitor for Named<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Const(Const::Int(id)) => {
                if let Ty::Opaque(ty) = self.program.types.get(e.ty)
                    && *ty == self.theme
                    && let Ok(id) = u32::try_from(*id)
                    && !self.themes.contains(&ThemeId(id))
                {
                    self.themes.push(ThemeId(id));
                }
            }
            ExprKind::Call(id, ..) => {
                if let FuncBody::Intrinsic(name) = &self.program.funcs[*id].body
                    && let Some(form) = form_of(name.as_str())
                    && !self.forms.contains(&Some(form))
                {
                    self.forms.push(Some(form));
                }
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
