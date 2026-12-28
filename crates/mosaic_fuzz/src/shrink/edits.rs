//! Small changes of a program that make it smaller.

use std::collections::{BTreeSet, HashSet};
use std::ops;
use std::rc::Rc;

use crate::ast::*;
use crate::make::Case;
use crate::make::items::uses_services;
use crate::make::own::{Own, Types, is_opaque, own};
use crate::program::SELF;
use crate::ui::*;
use crate::value::Value;
use crate::walk::{Change, Visit};

/// Things that can be taken out in pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Script,
    Stmts,
    Views,
    Members,
}

pub const SCRIPT: Range = Range::Script;
pub const STMTS: Range = Range::Stmts;
pub const VIEWS: Range = Range::Views;
pub const MEMBERS: Range = Range::Members;

impl Range {
    pub fn take(self, range: ops::Range<usize>) -> Edit {
        Edit::Take(self, range)
    }
}

/// Things that are looked at one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Single {
    /// Statements and views with others inside, which take their place.
    Unwraps,
    /// Expressions, which get simpler.
    Exprs,
    /// Properties, parameters, and what is consumed.
    Parts,
}

pub const UNWRAPS: Single = Single::Unwraps;
pub const EXPRS: Single = Single::Exprs;
pub const PARTS: Single = Single::Parts;

/// A change. Numbers count things in the order of [`crate::walk`].
#[derive(Clone, Debug)]
pub enum Edit {
    /// Takes out items of the module.
    Items(Vec<usize>),
    /// Takes out a range.
    Take(Range, ops::Range<usize>),
    /// Puts what is in one of the blocks of a statement, or of a view, in its place.
    Unwrap(usize, usize),
    /// Writes a simple value for an expression.
    Simple(usize),
    /// Writes one of the values inside for an expression.
    Inside(usize, usize),
    /// Takes away a property of a component.
    Prop(usize, usize, usize),
    /// Takes away a parameter of a function.
    Param(usize, usize, usize),
    /// Takes away something that is consumed.
    Consume(usize, usize, usize),
}

impl Edit {
    /// Where it changes something, among those of the same kind.
    pub fn place(&self) -> usize {
        match self {
            Self::Items(items) => items.first().copied().unwrap_or(0),
            Self::Take(_, range) => range.start,
            Self::Unwrap(at, _) | Self::Simple(at) | Self::Inside(at, _) => *at,
            Self::Prop(at, ..) | Self::Param(at, ..) | Self::Consume(at, ..) => *at,
        }
    }

    pub fn apply(&self, case: &mut Case) {
        let program = &mut case.program;
        match self {
            Self::Items(items) => {
                for i in items.iter().rev() {
                    let item = program.items.remove(*i);
                    blank(program, &item);
                }
            }
            Self::Take(Range::Script, range) => {
                case.script.drain(range.clone());
            }
            Self::Take(Range::Members, range) => take_members(program, range),
            Self::Take(kind, range) => Take {
                kind: *kind,
                range: range.clone(),
                next: 0,
            }
            .walk_program(program),
            Self::Unwrap(at, which) => Unwrap {
                at: *at,
                which: *which,
                next: 0,
            }
            .walk_program(program),
            Self::Simple(at) | Self::Inside(at, _) => {
                Types(program).learn();
                let same = same_func(program);
                let types = program.types.clone();
                let which = if let Self::Inside(_, which) = self {
                    Some(*which)
                } else {
                    None
                };
                Simplify {
                    at: *at,
                    which,
                    next: 0,
                    same,
                    types: &types,
                    after_convert: false,
                }
                .walk_program(program);
            }
            Self::Prop(_, part, prop) => {
                program.parts[*part].props.remove(*prop);
                Unprop {
                    part: *part,
                    prop: *prop,
                }
                .walk_program(program);
            }
            Self::Param(_, func, param) => {
                program.funcs[*func].params.remove(*param);
                Unparam {
                    func: *func,
                    param: *param,
                }
                .walk_program(program);
            }
            Self::Consume(_, part, at) => {
                program.parts[*part].consumes.remove(*at);
            }
        }
    }
}

/// Forgets what an item had, so that nothing finds it any more.
fn blank(program: &mut Program, item: &Item) {
    let mut funcs = Vec::new();
    match item {
        Item::Type(def) => funcs.append(&mut program.types[*def].members),
        Item::Func(func) => funcs.push(*func),
        Item::Trait(of) => {
            funcs.append(&mut program.traits[*of].funcs);
            program.traits[*of].types.clear();
            program.traits[*of].above.clear();
        }
        Item::Impl(of) => {
            funcs.append(&mut program.impls[*of].funcs);
            program.impls[*of].ty = Type::Void;
            program.impls[*of].types.clear();
        }
        Item::Part(part) => {
            let part = &mut program.parts[*part];
            funcs.extend(part.members.iter().filter_map(|m| {
                if let Member::Func(func) = m {
                    Some(*func)
                } else {
                    None
                }
            }));
            part.members.clear();
            part.root.clear();
            part.props.clear();
        }
        Item::Const(..) | Item::Raw(_) => {}
    }
    for func in funcs {
        program.funcs[func].body = None;
        program.funcs[func].params.clear();
        program.funcs[func].needs = None;
    }
}

/// Positions of items whose name nothing else mentions.
pub fn unused_items(case: &Case) -> Vec<usize> {
    let program = &case.program;
    let words = |text: &str| -> HashSet<String> {
        text.split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let texts: Vec<HashSet<String>> = program
        .items
        .iter()
        .map(|item| words(&crate::print::item(program, item)))
        .collect();
    let script = words(&crate::print::script(program, case.app, &case.script));
    let name = |item: &Item| match item {
        Item::Type(def) => Some(program.types[*def].name),
        Item::Func(func) if case.main == Some(*func) => None,
        Item::Func(func) => Some(program.funcs[*func].name),
        Item::Const(name, ..) => Some(*name),
        Item::Trait(of) => Some(program.traits[*of].name),
        Item::Part(part) => Some(program.parts[*part].name),
        Item::Impl(_) | Item::Raw(_) => None,
    };
    (program.items.iter().enumerate())
        .filter(|(i, item)| match name(item) {
            Some(id) => {
                let name = program.name(id);
                !script.contains(name)
                    && !texts
                        .iter()
                        .enumerate()
                        .any(|(j, words)| j != *i && words.contains(name))
            }
            None => matches!(item, Item::Impl(_)),
        })
        .map(|(i, _)| i)
        .collect()
}

/// How many things of a kind there are.
pub fn count(case: &Case, kind: Range) -> usize {
    match kind {
        Range::Script => case.script.len(),
        Range::Members => {
            let parts: usize = case.program.parts.iter().map(|p| p.members.len()).sum();
            let traits = case.program.traits.iter();
            parts
                + traits.map(|t| t.funcs.len() + t.types.len()).sum::<usize>()
                + case
                    .program
                    .types
                    .iter()
                    .map(|t| t.members.len())
                    .sum::<usize>()
        }
        Range::Stmts | Range::Views => {
            let mut counts = Counts::default();
            counts.walk_program(&case.program);
            if kind == Range::Stmts {
                counts.stmts
            } else {
                counts.views
            }
        }
    }
}

#[derive(Default)]
struct Counts {
    stmts: usize,
    views: usize,
    exprs: usize,
}

impl Visit for Counts {
    fn block(&mut self, block: &Block) {
        self.stmts += block.len();
    }
    fn views(&mut self, views: &Vec<View>) {
        self.views += views.len();
    }
    fn expr(&mut self, _: &Expr) {
        self.exprs += 1;
    }
}

fn take_members(program: &mut Program, range: &ops::Range<usize>) {
    let mut next = 0;
    let mut stays = || {
        next += 1;
        !range.contains(&(next - 1))
    };
    let mut gone = Vec::new();
    for part in &mut program.parts {
        part.members.retain(|member| {
            let stays = stays();
            if let (Member::Func(func), false) = (member, stays) {
                gone.push(*func);
            }
            stays
        });
    }
    for def in &mut program.types {
        def.members.retain(|func| {
            let stays = stays();
            gone.extend((!stays).then_some(*func));
            stays
        });
    }
    // What a trait doesn't ask for any more, no `extend` gives.
    let Program {
        traits,
        impls,
        funcs,
        names,
        ..
    } = &mut *program;
    for (of, one) in traits.iter_mut().enumerate() {
        let mut names_gone = Vec::new();
        one.funcs.retain(|func| {
            let stays = stays();
            if !stays {
                gone.push(*func);
                names_gone.push(names[funcs[*func].name as usize].clone());
            }
            stays
        });
        let mut types_gone = Vec::new();
        one.types.retain(|(id, _)| {
            let stays = stays();
            types_gone.extend((!stays).then_some(*id));
            stays
        });
        for given in impls.iter_mut().filter(|i| i.of == Bound::Trait(of)) {
            given.types.retain(|(id, _)| !types_gone.contains(id));
            given.funcs.retain(|func| {
                let stays = !names_gone.contains(&names[funcs[*func].name as usize]);
                gone.extend((!stays).then_some(*func));
                stays
            });
        }
    }
    for func in gone {
        blank(program, &Item::Func(func));
    }
}

struct Take {
    kind: Range,
    range: ops::Range<usize>,
    next: usize,
}

impl Take {
    fn from<T>(&mut self, all: &mut Vec<T>) {
        all.retain(|_| {
            self.next += 1;
            !self.range.contains(&(self.next - 1))
        });
    }
}

impl Change for Take {
    fn block(&mut self, block: &mut Block) {
        if self.kind == Range::Stmts {
            self.from(block);
        }
    }
    fn views(&mut self, views: &mut Vec<View>) {
        if self.kind == Range::Views {
            self.from(views);
        }
    }
}

/// The number of things of a kind.
pub fn singles(case: &Case, kind: Single) -> usize {
    let mut counts = Counts::default();
    match kind {
        Single::Unwraps => {
            counts.walk_program(&case.program);
            counts.stmts + counts.views
        }
        Single::Exprs => {
            counts.walk_program(&case.program);
            counts.exprs
        }
        Single::Parts => {
            let parts: usize = case
                .program
                .parts
                .iter()
                .map(|p| p.props.len() + p.consumes.len())
                .sum();
            parts
                + case
                    .program
                    .funcs
                    .iter()
                    .map(|f| f.params.len())
                    .sum::<usize>()
        }
    }
}

/// What can be tried for one thing.
pub fn choices(case: &Case, kind: Single, at: usize) -> Vec<Edit> {
    match kind {
        Single::Unwraps => {
            let mut find = Blocks {
                at,
                next: 0,
                blocks: 0,
            };
            find.walk_program(&case.program);
            (0..find.blocks)
                .map(|which| Edit::Unwrap(at, which))
                .collect()
        }
        Single::Exprs => {
            let mut find = Alike {
                at,
                next: 0,
                choices: Vec::new(),
                is_done: false,
            };
            find.walk_program(&case.program);
            find.choices
        }
        Single::Parts => {
            let parts = case.program.parts.iter().enumerate().flat_map(|(i, part)| {
                let props = (0..part.props.len()).map(move |prop| Edit::Prop(at, i, prop));
                props.chain((0..part.consumes.len()).map(move |c| Edit::Consume(at, i, c)))
            });
            let params = (case.program.funcs.iter().enumerate()).flat_map(|(i, func)| {
                (0..func.params.len()).map(move |param| Edit::Param(at, i, param))
            });
            parts.chain(params).nth(at).into_iter().collect()
        }
    }
}

/// The blocks of one statement or view, which are numbered together.
struct Blocks {
    at: usize,
    next: usize,
    blocks: usize,
}

fn blocks_of(stmt: &Stmt) -> Vec<&Block> {
    match stmt {
        Stmt::While(_, body) | Stmt::For(_, _, body) | Stmt::Defer(body) => vec![body],
        Stmt::Expr(Expr {
            kind: Kind::If(choice),
            ..
        }) => std::iter::once(&choice.then).chain(&choice.other).collect(),
        Stmt::Expr(Expr {
            kind: Kind::Match(choice),
            ..
        }) => choice.arms.iter().map(|arm| &arm.body).collect(),
        _ => Vec::new(),
    }
}

fn views_of(view: &View) -> Vec<&Vec<View>> {
    match view {
        View::Node(Node {
            children: Some(all),
            ..
        })
        | View::Use(Use {
            children: Some(all),
            ..
        }) => vec![all],
        View::If(_, then, other) => std::iter::once(then).chain(other).collect(),
        View::Match(_, arms) => arms.iter().map(|(_, _, body)| body).collect(),
        View::For(_, _, _, body) | View::Provide(_, _, body) => vec![body],
        _ => Vec::new(),
    }
}

impl Visit for Blocks {
    fn block(&mut self, block: &Block) {
        for stmt in block {
            if self.next == self.at {
                self.blocks = blocks_of(stmt).len();
            }
            self.next += 1;
        }
    }
    fn views(&mut self, views: &Vec<View>) {
        for view in views {
            if self.next == self.at {
                self.blocks = views_of(view).len();
            }
            self.next += 1;
        }
    }
}

struct Unwrap {
    at: usize,
    which: usize,
    next: usize,
}

impl Unwrap {
    fn put<T: Clone>(&mut self, all: &mut Vec<T>, inside: impl Fn(&T) -> Vec<&Vec<T>>) {
        let at = self.at.checked_sub(self.next).filter(|at| *at < all.len());
        self.next += all.len();
        if let Some(at) = at {
            let new = inside(&all[at])[self.which].clone();
            all.splice(at..=at, new);
        }
    }
}

impl Change for Unwrap {
    fn block(&mut self, block: &mut Block) {
        self.put(block, blocks_of);
    }
    fn views(&mut self, views: &mut Vec<View>) {
        self.put(views, views_of);
    }
}

/// Finds what can stand for one expression.
struct Alike {
    at: usize,
    next: usize,
    choices: Vec<Edit>,
    is_done: bool,
}

/// How many of the expressions inside are tried for an expression.
const INSIDE: usize = 5;

impl Visit for Alike {
    fn expr(&mut self, e: &Expr) {
        if self.next == self.at && !self.is_done {
            self.is_done = true;
            let is_simple = matches!(
                e.kind,
                Kind::Lit(..) | Kind::None | Kind::Var(_) | Kind::Lend(_)
            );
            if !is_simple && e.ty != Type::Void {
                self.choices.push(Edit::Simple(self.at));
                let count = inside(e).len().min(INSIDE);
                self.choices
                    .extend((0..count).map(|which| Edit::Inside(self.at, which)));
            }
        }
        self.next += 1;
    }
}

/// The expressions of the same type that are in an expression, the outer ones first.
fn inside(e: &Expr) -> Vec<Expr> {
    struct Same<'e> {
        of: &'e Expr,
        is_first: bool,
        found: Vec<Expr>,
    }
    impl Visit for Same<'_> {
        fn expr(&mut self, e: &Expr) {
            if !std::mem::take(&mut self.is_first)
                && e.ty == self.of.ty
                && !matches!(e.kind, Kind::Convert(_) | Kind::Lend(_))
            {
                self.found.push(e.clone());
            }
        }
    }
    let mut same = Same {
        of: e,
        is_first: true,
        found: Vec::new(),
    };
    same.walk_expr(e);
    same.found
}

/// The function `same<T>(value: T) -> T`, if the program has it.
fn same_func(program: &Program) -> Option<usize> {
    program.items.iter().find_map(|item| match item {
        Item::Func(func) => {
            let f = &program.funcs[*func];
            let is = matches!((&f.generics[..], &f.params[..], &f.body), ([(t, None)], [p], Some(Body::Expr(e)))
                if p.ty == Type::Param(*t) && matches!(e.kind, Kind::Var(id) if Some(id) == p.name));
            is.then_some(*func)
        }
        _ => None,
    })
}

struct Simplify<'t> {
    at: usize,
    which: Option<usize>,
    next: usize,
    same: Option<usize>,
    types: &'t [TypeDef],
    after_convert: bool,
}

impl Change for Simplify<'_> {
    fn expr(&mut self, e: &mut Expr) {
        let is_converted =
            std::mem::replace(&mut self.after_convert, matches!(e.kind, Kind::Convert(_)));
        if self.next == self.at {
            let new = match self.which {
                Some(which) => inside(e).into_iter().nth(which),
                None => simplest(self.types, &e.ty, 3),
            };
            if let Some(mut new) = new {
                let is_known = match own(e) {
                    Own::Fixed => own(&new) == Own::Fixed,
                    Own::Flexible(true) => matches!(own(&new), Own::Fixed | Own::Flexible(true)),
                    _ => true,
                };
                if !is_known || is_converted && !is_opaque(&new) {
                    // What is found about the types around it must not change.
                    let func = self.same.expect("a way to write the type");
                    let ty = new.ty.clone();
                    let args = vec![Arg {
                        param: 0,
                        named: false,
                        value: new,
                    }];
                    new = Expr::new(
                        Kind::Call {
                            func,
                            types: vec![ty.clone()],
                            written: true,
                            args,
                        },
                        ty,
                    );
                }
                *e = new;
            }
            self.after_convert = matches!(e.kind, Kind::Convert(_));
        }
        self.next += 1;
    }
}

/// The simplest value of a type, if there is one that is easy to find.
fn simplest(types: &[TypeDef], ty: &Type, depth: u32) -> Option<Expr> {
    let depth = depth.checked_sub(1)?;
    let args = |fields: &[Field], given: &[(Id, Type)]| -> Option<Vec<Arg>> {
        (fields.iter().enumerate())
            .map(|(param, f)| {
                Some(Arg {
                    param,
                    named: false,
                    value: simplest(types, &f.ty.with(given), depth)?,
                })
            })
            .collect()
    };
    let kind = match ty {
        Type::Bool => Kind::Lit(Value::Bool(false), None),
        Type::Int(kind) => Kind::Lit(Value::Int(*kind, 0), None),
        Type::Float => Kind::Lit(Value::Float(0.0), None),
        Type::Dim(dim) => Kind::Lit(Value::Dim(*dim, 0.0), None),
        Type::Char => Kind::Lit(Value::Char('a'), None),
        Type::Str => Kind::Lit(Value::Str("".into()), None),
        Type::Optional(_) => Kind::None,
        Type::List(_) | Type::Set(_) => Kind::List(Vec::new()),
        Type::Map(..) => Kind::Map(Vec::new()),
        Type::Tuple(parts) => Kind::Tuple(
            parts
                .iter()
                .map(|ty| simplest(types, ty, depth))
                .collect::<Option<_>>()?,
        ),
        Type::Func(params, result) => {
            let body = Body::Expr(simplest(types, result, depth)?);
            Kind::Lambda(Rc::new(Lambda {
                params: vec![(None, None); params.len()],
                body,
            }))
        }
        Type::Named(def, given) => {
            let def = &types[*def];
            let given: Vec<_> = def
                .params
                .iter()
                .copied()
                .zip(given.iter().cloned())
                .collect();
            match &def.shape {
                Shape::Struct(fields) => Kind::New(args(fields, &given)?),
                Shape::Enum(cases) => {
                    let (case, (_, fields)) = cases
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, (_, fields))| fields.len())?;
                    Kind::Case {
                        case,
                        args: args(fields, &given)?,
                        implied: true,
                    }
                }
                Shape::Refined(..) => return None,
            }
        }
        _ => return None,
    };
    Some(Expr::new(kind, ty.clone()))
}

struct Unprop {
    part: usize,
    prop: usize,
}

impl Unprop {
    fn from(&self, props: &mut Vec<Prop>) {
        props.retain(|p| p.prop != self.prop);
        for prop in props {
            prop.prop -= usize::from(prop.prop > self.prop);
        }
    }
}

impl Change for Unprop {
    fn view(&mut self, view: &mut View) {
        match view {
            View::Use(call) if call.part == self.part => self.from(&mut call.props),
            View::Provide(_, Provided::Service(part, props), _) if *part == self.part => {
                self.from(props)
            }
            _ => {}
        }
    }
}

struct Unparam {
    func: usize,
    param: usize,
}

impl Unparam {
    fn from(&self, func: usize, args: &mut Vec<Arg>) {
        if func == self.func {
            args.retain(|a| a.param != self.param);
            for arg in args {
                arg.param -= usize::from(arg.param > self.param);
            }
        }
    }
}

impl Change for Unparam {
    fn expr(&mut self, e: &mut Expr) {
        if let Kind::Call { func, args, .. }
        | Kind::Method { func, args, .. }
        | Kind::TypeCall { func, args, .. } = &mut e.kind
        {
            self.from(*func, args);
        }
    }
    fn stmt(&mut self, stmt: &mut Stmt) {
        if let Stmt::MutateOwn { func, args, .. } = stmt {
            self.from(*func, args);
        }
    }
}

/// Whether every local name that is used is bound somewhere. Each is bound once in a program, so it
/// is in scope then.
pub fn is_closed(program: &Program) -> bool {
    #[derive(Default)]
    struct Holes(BTreeSet<Id>);
    impl Visit for Holes {
        fn expr(&mut self, e: &Expr) {
            if let Kind::Chain(_, hole, _) = e.kind {
                self.0.insert(hole);
            }
        }
    }
    let mut holes = Holes::default();
    holes.walk_program(program);
    let mut uses = crate::walk::Uses::default();
    uses.walk_program(program);
    let bound = crate::walk::local_names(program);
    uses.0
        .iter()
        .all(|id| *id == SELF || bound.contains(id) || holes.0.contains(id))
}

/// Takes `needs` away from functions that don't need anything any more, because that is a warning.
pub fn tidy(program: &mut Program) {
    loop {
        let idle = (0..program.funcs.len()).find(|func| {
            let has_needs = program.funcs[*func]
                .needs
                .as_ref()
                .is_some_and(|n| !n.is_empty());
            has_needs && program.funcs[*func].body.is_some() && !uses_services(program, *func)
        });
        match idle {
            Some(func) => program.funcs[func].needs = Some(Vec::new()),
            None => return,
        }
    }
}
