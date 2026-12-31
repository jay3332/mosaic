//! Which piles there can be around each component and in each block.

use std::collections::{HashMap, HashSet};

use mosaic_abi::PropId;
use mosaic_base::{BitSet, Idx, IndexVec, Span};

use super::{PileId, Stacks, Window};
use crate::{
    Attr, BlockId, CellId, CellKind, Code, CompId, CompUse, Const, Expr, ExprKind, FuncBody, Local,
    LocalId, Node, OpaqueId, Pattern, Program, Stmt, StmtKind, ThemeId, Ty, TyId, View,
    visit::{Visitor, read},
};

/// The piles that there can be at the places of a program.
///
/// This is the smallest answer that can be found by following names, `if`, `match` and `none` through constants, `let`, computed
/// values and functions. For any other theme it takes all that stand as a value somewhere in the program, and for a view that
/// it can't follow, such as one in a list, every pile. So there can be more than there will be, but none is missing.
///
/// A component that nobody shows counts as shown in a window, and without an `app`, so does everything that is exported. What
/// tests render isn't in it: a test can put a component under any theme.
#[derive(Clone, Debug)]
pub struct Places {
    /// What there is around, by the number of the place.
    sets: Vec<BitSet>,
    /// The place of each component. Those of its blocks come behind it.
    comps: IndexVec<CompId, usize>,
}

/// A theme that a `theme:` puts in force, and one that is around it there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nested {
    /// Where the value of `theme:` is written.
    pub span: Span,
    /// The theme on top of the pile around it.
    pub around: ThemeId,
    /// The one for the part.
    pub theme: ThemeId,
}

/// A theme that the use of a component puts in force in place of the one that its root view has itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Replaced {
    /// Where the value of the use's `theme:` is written.
    pub span: Span,
    /// The component whose root view has a theme.
    pub comp: CompId,
    /// That theme.
    pub own: ThemeId,
    /// The one that the use gives.
    pub by: ThemeId,
}

impl Places {
    /// Finds the piles of a program in windows like these.
    pub fn of(program: &Program, stacks: &Stacks, windows: &[Window]) -> Self {
        let mut finder = Finder::new(program);
        finder.program();
        let windows = windows.iter().map(|window| stacks.window(*window).index());
        finder.solve(stacks, windows.collect())
    }

    /// Themes inside of others in windows like these, each pair once for each `theme:`. Only what can be followed is here, from a window to the
    /// `theme:`: nothing in a view that a list holds or a test renders, and no theme that only the running program knows.
    pub fn nested(program: &Program, stacks: &Stacks, windows: &[Window]) -> Vec<Nested> {
        let mut finder = Finder::new(program);
        finder.is_followed = true;
        finder.program();
        let windows = windows.iter().map(|window| stacks.window(*window).index());
        finder.nested(stacks, windows.collect())
    }

    /// Uses of components with a `theme:` whose root view has one itself. That of the use takes its place.
    pub fn replaced(program: &Program) -> Vec<Replaced> {
        let mut finder = Finder::new(program);
        finder.is_followed = true;
        finder.program();
        let mut found = finder.replaced;
        found.sort_by_key(|replaced| (replaced.span.file, replaced.span.start));
        found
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
        self.sets[ANYWHERE].iter().map(PileId::new)
    }
}

/// Where a view is that can't be followed.
const ANYWHERE: usize = 0;
/// Directly in a window.
const WINDOW: usize = 1;
/// How many places, each with the way to it, are looked at for themes in others. The largest programs have some thousands.
const MOST: usize = 1 << 20;

/// The themes that a `theme:` can put on top.
#[derive(Clone, Default)]
struct Choice {
    tops: Vec<(ThemeId, Option<bool>)>,
    /// Those that it only can be because nobody knows better.
    guessed: Vec<(ThemeId, Option<bool>)>,
    /// It can also be `none`, which leaves everything as it is around.
    is_none: bool,
}

impl Choice {
    fn add(&mut self, tops: &[(ThemeId, Option<bool>)]) {
        add_to(&mut self.tops, tops);
    }

    fn apply(&self, stacks: &Stacks, around: &BitSet) -> BitSet {
        let mut set = if self.is_none {
            around.clone()
        } else {
            BitSet::default()
        };
        for pile in around.iter().map(PileId::new) {
            for (theme, is_dark) in self.tops.iter().chain(&self.guessed) {
                set.insert(stacks.on(pile, *theme, *is_dark).index());
            }
        }
        set
    }
}

fn add_to(all: &mut Vec<(ThemeId, Option<bool>)>, new: &[(ThemeId, Option<bool>)]) {
    for top in new {
        if !all.contains(top) {
            all.push(*top);
        }
    }
}

/// Whatever is around one place is around another too, after a `theme:` between them.
struct Step {
    to: usize,
    choice: Option<Choice>,
    /// Where the `theme:` is.
    span: Span,
    way: Way,
}

/// How a step goes between components.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// It stays in one.
    Inside,
    /// Into one that is given no views.
    Into,
    /// Into one that this use gives views, by its number.
    With(usize),
    /// Back to a view that this use has given.
    Back(usize),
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
    /// Guesses don't count.
    is_followed: bool,
    /// Uses of components that give them views, by their addresses, and the place of each view.
    uses: HashMap<*const CompUse, usize>,
    given: HashMap<(usize, CellId), usize>,
    replaced: Vec<Replaced>,
}

impl<'p> Finder<'p> {
    fn new(program: &'p Program) -> Self {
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
            is_followed: false,
            uses: HashMap::new(),
            given: HashMap::new(),
            replaced: Vec::new(),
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
        self.go(from, to, Way::Inside);
    }

    fn go(&mut self, from: usize, to: usize, way: Way) {
        self.steps[from].push(Step {
            to,
            choice: None,
            span: Span::default(),
            way,
        });
    }

    /// The place under a `theme:`, if there is one among these attributes.
    fn under(&mut self, comp: Option<CompId>, at: usize, attrs: &[Attr]) -> usize {
        let Some((choice, span)) = self.choice(comp, attrs) else {
            return at;
        };
        let to = self.steps.len();
        self.steps.push(Vec::new());
        self.steps[at].push(Step {
            to,
            choice: Some(choice),
            span,
            way: Way::Inside,
        });
        to
    }

    /// The themes that the `theme:` among these attributes can give, and where it is.
    fn choice(&self, comp: Option<CompId>, attrs: &[Attr]) -> Option<(Choice, Span)> {
        let attr = attrs.iter().find(|attr| attr.prop == PropId::Theme)?;
        let mut themes = Themes {
            finder: self,
            choice: Choice::default(),
            seen: HashSet::new(),
        };
        themes.code(comp, &attr.value);
        let mut choice = themes.choice;
        if self.is_followed {
            choice.guessed.clear();
        }
        Some((choice, attr.value.expr.span))
    }

    /// Notes what this use takes the place of: the themes of the root view, and of its root view if that is a component too.
    fn note_replaced(&mut self, comp: Option<CompId>, usage: &CompUse) {
        let Some((choice, span)) = self.choice(comp, &usage.outer) else {
            return;
        };
        let mut seen = vec![usage.comp];
        while let Some(of) = seen.last().copied() {
            let root = self.program.comps[of].blocks.iter().next();
            let (attrs, next) = match root.map(|root| root.views.as_slice()) {
                Some([View::Node(node)]) => (&node.attrs, node.comp.as_deref()),
                Some([View::Comp(usage)]) => (&usage.outer, Some(usage.as_ref())),
                _ => return,
            };
            if let Some((own, _)) = self.choice(Some(of), attrs) {
                for (own, _) in own.tops {
                    let by = choice.tops.iter().map(|(theme, _)| Replaced {
                        span,
                        comp: of,
                        own,
                        by: *theme,
                    });
                    for replaced in by.collect::<Vec<_>>() {
                        if !self.replaced.contains(&replaced) {
                            self.replaced.push(replaced);
                        }
                    }
                }
            }
            match next {
                Some(next) if !seen.contains(&next.comp) => seen.push(next.comp),
                _ => return,
            }
        }
    }

    // Views

    fn program(&mut self) {
        let program = self.program;
        if let Some(app) = &program.app {
            let windows = app.windows.iter().map(|window| window.comp);
            let provided = app.provides.iter().map(|(_, provided)| provided.comp);
            for comp in windows.chain(provided) {
                self.go(WINDOW, self.comps[comp], Way::Into);
            }
        }
        for (id, comp) in program.comps.iter_enumerated() {
            if program.app.is_none() && comp.exported {
                self.go(WINDOW, self.comps[id], Way::Into);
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
            View::For { body, .. } | View::ProvideContext { body, .. } => {
                self.step(at, self.inside(comp, *body));
            }
            View::ProvideService { value, body, .. } => {
                self.go(at, self.comps[value.comp], Way::Into);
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
        if self.is_followed {
            self.note_replaced(comp, usage);
        }
        let at = self.under(comp, at, &usage.outer);
        let mut views = usage.props.iter().filter(|(_, v)| self.is_view(v.expr.ty));
        let way = if views.next().is_some() {
            let next = self.uses.len();
            Way::With(*self.uses.entry(usage).or_insert(next))
        } else {
            Way::Into
        };
        self.go(at, self.comps[usage.comp], way);
        for (cell, value) in &usage.props {
            let Way::With(number) = way else { break };
            if !self.is_view(value.expr.ty) {
                continue;
            }
            let place = match self.given.get(&(number, *cell)) {
                Some(place) => *place,
                None => {
                    let place = self.steps.len();
                    self.steps.push(Vec::new());
                    self.given.insert((number, *cell), place);
                    self.go(self.slot(usage.comp, *cell), place, Way::Back(number));
                    place
                }
            };
            self.show(comp, place, &value.expr);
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
                let Some(comp) = comp else { return };
                match &self.program.comps[comp].cells[*cell].kind {
                    CellKind::Prop | CellKind::Bound => self.step(at, self.slot(comp, *cell)),
                    CellKind::Computed(code) | CellKind::Let(code) => {
                        self.show(Some(comp), at, &code.expr);
                    }
                    _ => {}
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
                            self.go(at, self.comps[route.comp], Way::Into);
                        }
                    }
                    _ => {}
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
            _ => {}
        }
    }

    /// The views that this expression gives are shown wherever the names in a pattern are.
    fn bind(&mut self, comp: Option<CompId>, pattern: &Pattern, e: &Expr) {
        struct Cells(Vec<CellId>);
        impl Visitor for Cells {
            fn cell(&mut self, id: &CellId) {
                self.0.push(*id);
            }
        }
        let Some(of) = comp.filter(|_| self.is_view(e.ty)) else {
            return;
        };
        let mut cells = Cells(Vec::new());
        cells.pattern(pattern);
        for cell in cells.0 {
            self.show(comp, self.slot(of, cell), e);
        }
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

    fn solve(mut self, stacks: &Stacks, windows: BitSet) -> Places {
        let anywhere = Choice {
            guessed: self.named.clone(),
            is_none: true,
            ..Choice::default()
        };
        let mut sets = vec![BitSet::default(); self.steps.len()];
        sets[ANYWHERE] = anywhere.apply(stacks, &windows);
        sets[WINDOW] = windows;
        self.spread(stacks, &mut sets, vec![ANYWHERE, WINDOW]);
        // Those that nobody shows.
        let mut is_shown = vec![false; self.steps.len()];
        for step in self.steps.iter().flatten() {
            is_shown[step.to] = true;
        }
        for place in &self.comps {
            if sets[*place].is_empty() && !is_shown[*place] {
                sets[*place] = sets[WINDOW].clone();
                self.spread(stacks, &mut sets, vec![*place]);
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
                self.spread(stacks, &mut sets, vec![*place]);
            }
        }
        Places {
            sets,
            comps: std::mem::take(&mut self.comps),
        }
    }

    /// In the sets, all uses of a component are mixed: what one of them gives it is around what another one gives, too. This goes back from a
    /// component to the use that led into it.
    fn nested(&self, stacks: &Stacks, windows: BitSet) -> Vec<Nested> {
        let mut found = Vec::new();
        let mut choices = self.steps.iter().flatten().flat_map(|step| &step.choice);
        if choices.all(|choice| choice.tops.is_empty()) {
            return found;
        }
        let mut is_shown = vec![false; self.steps.len()];
        for step in self.steps.iter().flatten() {
            is_shown[step.to] = true;
        }
        let first = self.comps.iter().copied().filter(|at| !is_shown[*at]);
        // The uses that led to a place, each with the ones before it. The first is none at all.
        let mut paths: Vec<(usize, usize)> = vec![(0, usize::MAX)];
        let mut numbers: HashMap<(usize, usize), usize> = HashMap::new();
        let mut open = Vec::new();
        for at in first.chain([WINDOW]) {
            open.extend(windows.iter().map(|pile| (at, 0, PileId::new(pile))));
        }
        let mut seen: HashSet<(usize, usize, PileId)> = open.iter().copied().collect();
        while let Some((at, path, pile)) = open.pop() {
            for step in &self.steps[at] {
                let path = match step.way {
                    Way::Inside => path,
                    Way::Into => 0,
                    Way::With(usage) => {
                        let mut before = path;
                        while before != 0 && paths[before].1 != usage {
                            before = paths[before].0;
                        }
                        // A component in itself, once more.
                        if before != 0 {
                            continue;
                        }
                        *numbers.entry((path, usage)).or_insert_with(|| {
                            paths.push((path, usage));
                            paths.len() - 1
                        })
                    }
                    Way::Back(usage) if paths[path].1 == usage => paths[path].0,
                    Way::Back(_) => continue,
                };
                let mut piles = Vec::new();
                match &step.choice {
                    None => piles.push(pile),
                    Some(choice) => {
                        if choice.is_none {
                            piles.push(pile);
                        }
                        for (theme, is_dark) in &choice.tops {
                            let nested = Nested {
                                span: step.span,
                                around: stacks.top(pile),
                                theme: *theme,
                            };
                            if !found.contains(&nested) {
                                found.push(nested);
                            }
                            piles.push(stacks.on(pile, *theme, *is_dark));
                        }
                    }
                }
                for pile in piles {
                    let next = (step.to, path, pile);
                    if seen.len() < MOST && seen.insert(next) {
                        open.push(next);
                    }
                }
            }
        }
        found.sort_by_key(|nested| (nested.span.file, nested.span.start));
        found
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

    fn spread(&self, stacks: &Stacks, sets: &mut [BitSet], mut open: Vec<usize>) {
        while let Some(place) = open.pop() {
            for Step { to, choice, .. } in &self.steps[place] {
                let set = match choice {
                    Some(choice) => choice.apply(stacks, &sets[place]),
                    None => sets[place].clone(),
                };
                if sets[*to].union_with(&set) {
                    open.push(*to);
                }
            }
        }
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
                        let formed = |tops: &[(ThemeId, Option<bool>)]| {
                            let tops = tops.iter().map(|(theme, _)| (*theme, form));
                            tops.collect::<Vec<_>>()
                        };
                        self.choice.add(&formed(&inner.choice.tops));
                        add_to(&mut self.choice.guessed, &formed(&inner.choice.guessed));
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
        add_to(&mut self.choice.guessed, &self.finder.named);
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
pub(crate) fn named(program: &Program) -> Vec<(ThemeId, Option<bool>)> {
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
