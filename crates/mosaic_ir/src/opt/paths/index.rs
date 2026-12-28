//! Where names get their values, and where functions are called. Each part of the program is looked at when somebody asks for it.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::{Idx, Span};

use super::super::evaluate::Files;
use super::What;
use super::reach::Reach;
use crate::{
    CellId, CellKind, Code, CompId, CompKind, Component, Expr, ExprKind, FuncBody, FuncId,
    GlobalId, Handler, Iter, LocalId, Pattern, PatternVar, PlaceRoot, Program, Stmt, StmtKind, Ty,
    TyId, View,
    effects::Effects,
    visit::{Visitor, read},
};

/// Whose locals an expression uses: those of a function, or its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Owner {
    Func(FuncId),
    Code(u32),
}

/// Something with a value that an expression can use.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Name {
    Local(Owner, LocalId),
    Cell(CompId, CellId),
}

/// A name and where it is used.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wanted {
    pub name: Name,
    pub span: Span,
}

/// An expression, with what is needed to know its names.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub e: Rc<Expr>,
    pub owner: Owner,
    pub comp: Option<CompId>,
}

/// How something gets its value from an expression.
#[derive(Debug)]
pub(super) struct Source {
    pub kind: Kind,
    pub from: Piece,
}

#[derive(Debug)]
pub(super) enum Kind {
    /// It is the value.
    Is(Name),
    /// It is in the value, or in one of its items.
    Pattern(Pattern, Each),
    /// It changes while this block runs.
    Changes(RefCell<Option<Rc<Piece>>>),
}

/// What of a value a pattern is held against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Each {
    One,
    /// Every item of it.
    Item,
    /// The position of every item of it.
    Position,
    /// Every number between the two in it, with the last one or without it.
    Number {
        exclusive: bool,
    },
}

/// A place that calls a function, or makes a value of it.
#[derive(Debug)]
pub(super) struct Mention {
    pub func: FuncId,
    pub piece: Rc<Piece>,
    /// The values of its first locals that are known here. The other ones of a function value come from whoever calls it.
    given: Vec<Option<Rc<Expr>>>,
    pub types: Vec<TyId>,
    /// For a function value, the innermost expression around it whose value holds no function.
    around: RefCell<Option<Rc<Piece>>>,
    /// The function calls itself, so its values are only known by running the call.
    pub is_whole: bool,
}

impl Mention {
    pub fn gives(&self, local: LocalId) -> bool {
        self.given.get(local.index()).is_some()
    }

    pub fn given(&self, local: LocalId) -> Option<Piece> {
        let e = self.given.get(local.index())?.clone()?;
        Some(Piece {
            e,
            ..(*self.piece).clone()
        })
    }

    pub fn around(&self) -> Option<Rc<Piece>> {
        self.around.borrow().clone()
    }
}

/// A part of the program that is looked at as a whole.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(super) enum Unit {
    Global(GlobalId),
    Func(FuncId),
    Comp(CompId),
    /// Everything that is in none of these.
    Rest,
}

pub(super) struct Index<'p> {
    pub program: &'p Program,
    files: &'p dyn Files,
    /// The parts that mention a function.
    users: HashMap<FuncId, BTreeSet<Unit>>,
    /// The parts that mention a constant.
    global_users: HashMap<GlobalId, BTreeSet<Unit>>,
    /// The parts with a computed path.
    with_sites: BTreeSet<Unit>,
    /// Functions that the running program calls by itself, such as handlers.
    run: HashSet<FuncId>,
    /// The parts that were looked at.
    seen: HashSet<Unit>,
    sources: HashMap<Name, Rc<Source>>,
    mentions: HashMap<FuncId, Vec<Rc<Mention>>>,
    sites: Vec<Rc<Piece>>,
    /// The number of codes with locals of their own.
    codes: u32,
}

/// Lets a visitor see a part of the program.
fn visit(program: &Program, unit: Unit, v: &mut dyn Visitor) {
    match unit {
        Unit::Global(id) => v.code(&program.globals[id].value),
        Unit::Func(id) => {
            let func = &program.funcs[id];
            if let FuncBody::Expr(body) = &func.body {
                v.expr(body);
            }
            func.defaults.iter().flatten().for_each(|code| v.code(code));
        }
        Unit::Comp(id) => v.component(&program.comps[id]),
        Unit::Rest => {
            let structs = program.structs.iter().flat_map(|s| &s.fields);
            structs
                .flat_map(|field| &field.default)
                .for_each(|code| v.code(code));
            let contexts = program.contexts.iter();
            contexts.for_each(|context| v.code(&context.default));
            for test in &program.tests {
                let services = test.services.iter().map(|(_, code)| code);
                let contexts = test.contexts.iter().map(|(_, code)| code);
                services.chain(contexts).for_each(|code| v.code(code));
            }
            for explore in &program.explores {
                let all = explore.vary.iter().chain(&explore.across);
                all.for_each(|dimension| v.code(&dimension.values));
            }
            if let Some(app) = &program.app {
                for (_, provided) in &app.provides {
                    v.provided(provided);
                }
                let args = app.windows.iter().flat_map(|window| &window.args);
                args.for_each(|(_, e)| v.code(&Code::constant(e.clone())));
            }
            for theme in &program.themes {
                for e in &theme.values {
                    v.code(&Code::constant(e.clone()));
                }
            }
        }
    }
}

impl<'p> Index<'p> {
    pub fn new(program: &'p Program, files: &'p dyn Files) -> Self {
        let mut users = Users {
            program,
            files,
            unit: Unit::Rest,
            users: HashMap::new(),
            global_users: HashMap::new(),
            with_sites: BTreeSet::new(),
            run: HashSet::new(),
        };
        let globals = program.globals.indices().map(Unit::Global);
        let funcs = program.funcs.indices().map(Unit::Func);
        let comps = program.comps.indices().map(Unit::Comp);
        for unit in globals.chain(funcs).chain(comps).chain([Unit::Rest]) {
            users.unit = unit;
            visit(program, unit, &mut users);
        }
        let conditions = program.refined.iter().map(|refined| refined.condition);
        users.run.extend(conditions);
        Self {
            program,
            files,
            users: users.users,
            global_users: users.global_users,
            with_sites: users.with_sites,
            run: users.run,
            seen: HashSet::new(),
            sources: HashMap::new(),
            mentions: HashMap::new(),
            sites: Vec::new(),
            codes: 0,
        }
    }

    /// All calls that open a file with a computed path.
    pub fn sites(&mut self) -> Vec<Rc<Piece>> {
        for unit in self.with_sites.clone() {
            self.look(unit);
        }
        std::mem::take(&mut self.sites)
    }

    /// Everything that can open files with a computed path.
    pub fn reach(&self) -> Reach<'p> {
        let program = self.program;
        let mut in_component: HashMap<CompId, Vec<Unit>> = HashMap::new();
        for (id, func) in program.funcs.iter_enumerated() {
            if let Some((comp, _)) = func.owner {
                in_component.entry(comp).or_default().push(Unit::Func(id));
            }
        }
        let mut units = HashSet::new();
        let mut open: Vec<Unit> = self.with_sites.iter().copied().collect();
        while let Some(unit) = open.pop() {
            if !units.insert(unit) {
                continue;
            }
            match unit {
                Unit::Global(id) => open.extend(self.global_users.get(&id).into_iter().flatten()),
                Unit::Func(id) => {
                    open.extend(self.users.get(&id).into_iter().flatten());
                    let owner = program.funcs[id].owner;
                    open.extend(owner.map(|(comp, _)| Unit::Comp(comp)));
                }
                Unit::Comp(id) => open.extend(in_component.get(&id).into_iter().flatten()),
                Unit::Rest => {}
            }
        }
        Reach {
            program,
            files: self.files,
            units,
        }
    }

    /// Whether the running program calls a function by itself.
    pub fn is_run(&self, func: FuncId) -> bool {
        self.run.contains(&func)
    }

    fn look(&mut self, unit: Unit) {
        if !self.seen.insert(unit) {
            return;
        }
        let program = self.program;
        let mut walk = Walk {
            comp: match unit {
                Unit::Func(id) => program.funcs[id].owner.map(|(comp, _)| comp),
                Unit::Comp(id) => Some(id),
                _ => None,
            },
            owner: None,
            changing: Vec::new(),
            open_mentions: Vec::new(),
            open_changes: Vec::new(),
            index: self,
        };
        if let Unit::Func(id) = unit {
            let func = &program.funcs[id];
            walk.enter(Owner::Func(id), func.locals.iter().map(|l| l.mutable));
            if let FuncBody::Expr(body) = &func.body {
                walk.expr(body);
            }
            walk.owner = None;
            func.defaults
                .iter()
                .flatten()
                .for_each(|code| walk.code(code));
        } else {
            visit(program, unit, &mut walk);
        }
    }

    /// Where a name gets its value. `None` for parameters, and for what only a running program knows.
    pub fn source(&mut self, name: Name) -> Option<Rc<Source>> {
        match name {
            Name::Local(Owner::Func(id), _) => self.look(Unit::Func(id)),
            Name::Local(Owner::Code(_), _) => {}
            Name::Cell(comp, _) => self.look(Unit::Comp(comp)),
        }
        self.sources.get(&name).cloned()
    }

    /// The places where a function gets values for its first locals. For one that calls itself, only those outside of it.
    pub fn mentions(&mut self, func: FuncId) -> Vec<Rc<Mention>> {
        let users = self.users.get(&func).cloned().unwrap_or_default();
        for unit in &users {
            self.look(*unit);
        }
        let all = self.mentions.get(&func).cloned().unwrap_or_default();
        let above = self.above(func);
        if !above.contains(&func) {
            return all;
        }
        let is_outside = |mention: &&Rc<Mention>| match mention.piece.owner {
            Owner::Func(user) => !self.above(user).contains(&func),
            Owner::Code(_) => true,
        };
        let outside = all.iter().filter(is_outside).map(|mention| {
            Rc::new(Mention {
                func,
                piece: mention.piece.clone(),
                given: mention.given.clone(),
                types: mention.types.clone(),
                around: mention.around.clone(),
                is_whole: true,
            })
        });
        outside.collect()
    }

    /// The functions that call this one, directly or through others.
    fn above(&self, func: FuncId) -> HashSet<FuncId> {
        let mut above = HashSet::new();
        let mut open = vec![func];
        while let Some(func) = open.pop() {
            for unit in self.users.get(&func).into_iter().flatten() {
                if let Unit::Func(user) = unit
                    && above.insert(*user)
                {
                    open.push(*user);
                }
            }
        }
        above
    }

    /// The names whose values a piece of code needs from outside, or what in it isn't known before the program runs.
    pub fn names(&self, piece: &Piece, effects: &Effects) -> Result<Vec<Wanted>, (Span, What)> {
        let mut names = Names {
            piece,
            effects,
            used: Vec::new(),
            made: HashSet::new(),
            wrong: None,
        };
        names.expr(&piece.e);
        if let Some(wrong) = names.wrong {
            return Err(wrong);
        }
        let Names { used, made, .. } = names;
        // They are taken from the end, so the first unknown one is the first in the text.
        let used = used.into_iter().rev();
        Ok(used.filter(|used| !made.contains(&used.name)).collect())
    }

    /// Whether a value of this type can have a function in it that is called later.
    fn holds_function(&self, ty: TyId) -> bool {
        let mut open = vec![ty];
        let mut seen = HashSet::new();
        while let Some(ty) = open.pop() {
            if !seen.insert(ty) {
                continue;
            }
            match self.program.types.get(ty) {
                Ty::Func { .. } | Ty::View | Ty::Task(_) | Ty::Service(..) | Ty::Error => {
                    return true;
                }
                Ty::Struct(id, args) => {
                    open.extend(self.program.structs[*id].fields.iter().map(|f| f.ty));
                    open.extend(args);
                }
                Ty::Enum(id, args) => {
                    let cases = self.program.enums[*id].cases.iter();
                    open.extend(cases.flat_map(|case| &case.payload).map(|(_, ty)| *ty));
                    open.extend(args);
                }
                other => read::walk_ty(&mut Types(&mut open), other),
            }
        }
        false
    }
}

/// Collects the types in a type.
struct Types<'a>(&'a mut Vec<TyId>);

impl Visitor for Types<'_> {
    fn ty(&mut self, id: &TyId) {
        self.0.push(*id);
    }
}

/// The values that a mention gives the first locals of a function.
pub(super) type Values<'v> = dyn Iterator<Item = Option<&'v Expr>> + 'v;

/// Calls `f` for the functions that an expression mentions itself, with the values of their first locals that it gives and the type arguments.
pub(super) fn each_mention(
    program: &Program,
    e: &Expr,
    f: &mut dyn FnMut(FuncId, &mut Values<'_>, &[TyId]),
) {
    match &e.kind {
        ExprKind::Call(func, types, values) => {
            // A function of a service that is called on a value of it has that value before the others.
            let more = values
                .len()
                .saturating_sub(program.funcs[*func].params as usize);
            f(*func, &mut values.iter().skip(more).map(Some), types);
        }
        ExprKind::CallMut(func, types, _, values) => {
            let given = [None].into_iter().chain(values.iter().map(Some));
            f(*func, &mut { given }, types);
        }
        ExprKind::CallTrait {
            of, method, values, ..
        } => {
            let made = program.impls.iter().filter(|made| made.of == *of);
            let own = program.traits[*of].methods.get(*method as usize);
            let all = made.filter_map(|made| made.methods.get(*method as usize));
            let all: BTreeSet<FuncId> = all.chain(own).copied().collect();
            for func in all {
                f(func, &mut values.iter().map(Some), &[]);
            }
        }
        ExprKind::CallService(service, method, values) => {
            let made = program.comps.iter().filter_map(|c| c.implements.as_ref());
            for made in made.filter(|made| made.service == *service) {
                if let Some(func) = made.methods.get(*method as usize) {
                    f(*func, &mut values.iter().map(Some), &[]);
                }
            }
        }
        ExprKind::Closure(func, captures) => f(*func, &mut captures.iter().map(Some), &[]),
        _ => {}
    }
}

/// Whether this opens a file with a path that is computed.
pub(super) fn is_site(files: &dyn Files, e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Call(func, ..) if files.opens(func) && files.is_computed(e.span))
}

/// Finds out which parts of the program mention which functions.
struct Users<'p> {
    program: &'p Program,
    files: &'p dyn Files,
    unit: Unit,
    users: HashMap<FuncId, BTreeSet<Unit>>,
    global_users: HashMap<GlobalId, BTreeSet<Unit>>,
    with_sites: BTreeSet<Unit>,
    run: HashSet<FuncId>,
}

impl Visitor for Users<'_> {
    fn global_id(&mut self, id: &GlobalId) {
        let users = self.global_users.entry(*id).or_default();
        users.insert(self.unit);
    }

    fn expr(&mut self, e: &Expr) {
        if is_site(self.files, e) {
            self.with_sites.insert(self.unit);
        }
        each_mention(self.program, e, &mut |func, _, _| {
            self.users.entry(func).or_default().insert(self.unit);
        });
        read::walk_expr(self, e);
    }

    fn handler(&mut self, handler: &Handler) {
        self.run.insert(handler.func);
    }

    fn component(&mut self, comp: &Component) {
        if let CompKind::Layout(func) | CompKind::Draw(func) = comp.kind {
            self.run.insert(func);
        }
        self.run.extend(comp.pixel.as_ref().map(|pixel| pixel.func));
        self.run.extend(comp.watches.iter().map(|watch| watch.func));
        read::walk_component(self, comp);
    }
}

/// Collects what one part of the program says about names and functions.
struct Walk<'i, 'p> {
    index: &'i mut Index<'p>,
    comp: Option<CompId>,
    /// Whose locals the code uses. `None` outside of code.
    owner: Option<Owner>,
    /// Which of these locals change.
    changing: Vec<bool>,
    /// Function values and variables for which the expression around them wasn't found yet.
    open_mentions: Vec<Rc<Mention>>,
    open_changes: Vec<Rc<Source>>,
}

impl Walk<'_, '_> {
    fn enter(&mut self, owner: Owner, changing: impl Iterator<Item = bool>) {
        self.owner = Some(owner);
        self.changing = changing.collect();
    }

    fn piece(&self, e: &Expr) -> Piece {
        Piece {
            e: Rc::new(e.clone()),
            owner: self.owner.expect("it is in some code"),
            comp: self.comp,
        }
    }

    /// The expression of a code that has its own locals, seen from outside.
    fn piece_of(&mut self, code: &Code) -> Piece {
        self.index.codes += 1;
        Piece {
            e: Rc::new(code.expr.clone()),
            owner: Owner::Code(self.index.codes),
            comp: self.comp,
        }
    }

    /// Notes where the names in a pattern get their values.
    fn binds(&mut self, pattern: &Pattern, each: Each, from: Piece) {
        let mut bound = Bound(Vec::new());
        bound.pattern(pattern);
        if bound.0.is_empty() {
            return;
        }
        let kind = Kind::Pattern(pattern.clone(), each);
        let source = Rc::new(Source { kind, from });
        for var in bound.0 {
            let name = match (var, self.owner, self.comp) {
                (PatternVar::Local(id), Some(owner), _) => Name::Local(owner, id),
                (PatternVar::Cell(id), _, Some(comp)) => Name::Cell(comp, id),
                _ => continue,
            };
            self.index.sources.insert(name, source.clone());
        }
    }
}

impl Visitor for Walk<'_, '_> {
    fn code(&mut self, code: &Code) {
        // Code inside of an expression uses the locals around it.
        if self.owner.is_some() {
            return read::walk_code(self, code);
        }
        self.index.codes += 1;
        let owner = Owner::Code(self.index.codes);
        self.enter(owner, code.locals.iter().map(|l| l.mutable));
        self.expr(&code.expr);
        self.owner = None;
        self.open_mentions.clear();
        self.open_changes.clear();
    }

    fn expr(&mut self, e: &Expr) {
        let (mentions, changes) = (self.open_mentions.len(), self.open_changes.len());
        if is_site(self.index.files, e) {
            let piece = Rc::new(self.piece(e));
            self.index.sites.push(piece);
        }
        let program = self.index.program;
        each_mention(program, e, &mut |func, given, types| {
            let mention = Rc::new(Mention {
                func,
                piece: Rc::new(self.piece(e)),
                given: given.map(|e| e.map(|e| Rc::new(e.clone()))).collect(),
                types: types.to_vec(),
                around: RefCell::default(),
                is_whole: false,
            });
            if matches!(e.kind, ExprKind::Closure(..)) {
                self.open_mentions.push(mention.clone());
            }
            self.index.mentions.entry(func).or_default().push(mention);
        });
        match &e.kind {
            ExprKind::Match(value, arms) => {
                let from = self.piece(value);
                for arm in arms {
                    self.binds(&arm.pattern, Each::One, from.clone());
                }
            }
            ExprKind::Is(value, pattern) => {
                let from = self.piece(value);
                self.binds(pattern, Each::One, from);
            }
            _ => {}
        }
        read::walk_expr(self, e);
        let is_block = matches!(e.kind, ExprKind::Block(..));
        let is_open =
            self.open_mentions.len() > mentions || is_block && self.open_changes.len() > changes;
        if is_open && !self.index.holds_function(e.ty) {
            let around = Rc::new(self.piece(e));
            for mention in self.open_mentions.drain(mentions..) {
                *mention.around.borrow_mut() = Some(around.clone());
            }
            if is_block {
                for source in self.open_changes.drain(changes..) {
                    if let Kind::Changes(block) = &source.kind {
                        *block.borrow_mut() = Some(around.clone());
                    }
                }
            }
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let(id, value) => {
                let owner = self.owner.expect("a statement is in some code");
                let name = Name::Local(owner, *id);
                let changes = self.changing.get(id.index()) == Some(&true);
                let kind = if changes {
                    Kind::Changes(RefCell::default())
                } else {
                    Kind::Is(name)
                };
                let from = self.piece(value);
                let source = Rc::new(Source { kind, from });
                if changes {
                    self.open_changes.push(source.clone());
                }
                self.index.sources.insert(name, source);
            }
            StmtKind::LetPattern(pattern, value, _) => {
                let from = self.piece(value);
                self.binds(pattern, Each::One, from);
            }
            StmtKind::For { pattern, iter, .. } => {
                let (each, from) = match iter {
                    Iter::Value(value) => (Each::Item, self.piece(value)),
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    } => {
                        let both = ExprKind::Tuple(vec![start.clone(), end.clone()]);
                        let both = Expr::new(both, start.ty, start.span.to(end.span));
                        let each = Each::Number {
                            exclusive: *exclusive,
                        };
                        (each, self.piece(&both))
                    }
                };
                self.binds(pattern, each, from);
            }
            _ => {}
        }
        read::walk_stmt(self, stmt);
    }

    fn component(&mut self, comp: &Component) {
        let id = self.comp.expect("it is the one that is looked at");
        for (cell, declared) in comp.cells.iter_enumerated() {
            if let CellKind::Computed(code) | CellKind::Let(code) = &declared.kind {
                let name = Name::Cell(id, cell);
                let source = Source {
                    kind: Kind::Is(name),
                    from: self.piece_of(code),
                };
                self.index.sources.insert(name, Rc::new(source));
            }
        }
        // The page of a route in a `for` gets the number of its item from the outside.
        let program = self.index.program;
        let mut routes = program.app.iter().flat_map(|app| &app.routes);
        if let Some(route) = routes.find(|route| route.comp == id)
            && let (Some(items), Some(number)) = (route.items, comp.props.first())
        {
            let items = Expr::new(
                ExprKind::Global(items),
                program.globals[items].ty,
                program.globals[items].span,
            );
            let from = self.piece_of(&Code::constant(items));
            let number = Pattern::Bind(PatternVar::Cell(number.cell));
            self.binds(&number, Each::Position, from);
        }
        read::walk_component(self, comp);
    }

    fn view(&mut self, block: crate::BlockId, view: &View) {
        match view {
            View::Match { value, arms, .. } => {
                let from = self.piece_of(value);
                for arm in arms {
                    self.binds(&arm.pattern, Each::One, from.clone());
                }
            }
            View::For {
                iter,
                range,
                pattern,
                ..
            } => {
                let from = self.piece_of(iter);
                let each = match range {
                    Some(exclusive) => Each::Number {
                        exclusive: *exclusive,
                    },
                    None => Each::Item,
                };
                self.binds(pattern, each, from);
            }
            _ => {}
        }
        read::walk_view(self, block, view);
    }
}

/// Collects the names that a pattern gives a value.
pub(super) struct Bound(pub Vec<PatternVar>);

impl Visitor for Bound {
    fn pattern(&mut self, pattern: &Pattern) {
        if let Pattern::Bind(var) = pattern {
            self.0.push(*var);
        }
        read::walk_pattern(self, pattern);
    }
}

/// Collects the names in an expression.
struct Names<'a> {
    piece: &'a Piece,
    effects: &'a Effects,
    used: Vec<Wanted>,
    /// Those that get their value in the expression itself.
    made: HashSet<Name>,
    /// The first thing that only a running program has.
    wrong: Option<(Span, What)>,
}

impl Names<'_> {
    fn own(&self, id: LocalId) -> Name {
        Name::Local(self.piece.owner, id)
    }

    fn uses_cell(&mut self, id: CellId, span: Span) {
        if let Some(comp) = self.piece.comp {
            let name = Name::Cell(comp, id);
            self.used.push(Wanted { name, span });
        }
    }

    fn wrong(&mut self, span: Span, what: What) {
        self.wrong.get_or_insert((span, what));
    }

    /// A function that is called, or could be.
    fn calls(&mut self, id: FuncId, span: Span) {
        let does = self.effects.func(id);
        if does.impure || does.prints || !does.needs.is_empty() || !does.writes.is_empty() {
            self.wrong(span, What::Func(id));
        }
        for cell in does.reads.iter() {
            self.uses_cell(CellId::new(cell), span);
        }
    }
}

impl Visitor for Names<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Local(id) => {
                let name = self.own(*id);
                self.used.push(Wanted { name, span: e.span });
            }
            ExprKind::Cell(id) => self.uses_cell(*id, e.span),
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.calls(*func, e.span);
            }
            ExprKind::Token(_)
            | ExprKind::ServiceCell(..)
            | ExprKind::CallService(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeView(_)
            | ExprKind::MakeService(..)
            | ExprKind::Render(_)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..) => self.wrong(e.span, What::Other),
            ExprKind::Error => self.wrong(e.span, What::Wrong),
            ExprKind::Quantifier(q) => {
                let names = q.names.iter().map(|id| self.own(*id));
                self.made.extend(names.collect::<Vec<_>>());
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Let(id, _) = &stmt.kind {
            let name = self.own(*id);
            self.made.insert(name);
        }
        read::walk_stmt(self, stmt);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        if let Pattern::Bind(var) = pattern {
            match (var, self.piece.comp) {
                (PatternVar::Local(id), _) => {
                    let name = self.own(*id);
                    self.made.insert(name);
                }
                (PatternVar::Cell(id), Some(comp)) => {
                    self.made.insert(Name::Cell(comp, *id));
                }
                _ => {}
            }
        }
        read::walk_pattern(self, pattern);
    }

    fn place(&mut self, place: &crate::Place) {
        let span = self.piece.e.span;
        match place.root {
            PlaceRoot::Local(id) => {
                let name = self.own(id);
                self.used.push(Wanted { name, span });
            }
            PlaceRoot::Cell(_) => self.wrong(span, What::Other),
        }
        read::walk_place(self, place);
    }
}
