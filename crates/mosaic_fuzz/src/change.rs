//! Other forms of a program that mean the same.
//!
//! A part of Mosaic must do the same for both, and an editor that goes from one to the other must
//! say what it would say about the new one alone.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::ast::*;
use crate::closed::Closed;
use crate::make::Case;
use crate::program::SELF;
use crate::rng::Rng;
use crate::ui::*;
use crate::value::Value;
use crate::walk::{Change, Visit};

/// A way to change a program without changing what it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Other names for everything whose name isn't printed.
    Rename,
    /// Another order of the declarations of the module.
    Reorder,
    /// A value gets a name before it is used.
    Name,
    /// An `if` is written as a `match`, and one with `else` the other way round.
    Match,
    /// A view moves into a component of its own.
    Component,
    /// Code that never runs is added, and declarations that nothing uses.
    Dead,
    /// Expressions that read nothing become constants, which are evaluated while compiling.
    Constant,
}

/// All ways.
pub const WAYS: [Way; 7] = [
    Way::Rename,
    Way::Reorder,
    Way::Name,
    Way::Match,
    Way::Component,
    Way::Dead,
    Way::Constant,
];

/// Another form of a program that means the same, and how it was made. The seed chooses the way.
/// Nothing if the program has no place for it.
pub fn changed(case: &Case, seed: u64) -> Option<(Case, &'static str)> {
    let mut rng = Rng::new(seed ^ 0x6368_616e);
    let way = *rng.pick(&WAYS);
    way.change(case, &mut rng).map(|new| (new, way.name()))
}

impl Way {
    /// Its name for the command line and for messages.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rename => "rename",
            Self::Reorder => "reorder",
            Self::Name => "name",
            Self::Match => "match",
            Self::Component => "component",
            Self::Dead => "dead",
            Self::Constant => "constant",
        }
    }

    /// The changed program, or nothing if it has no place for this change. What the program does
    /// isn't predicted again.
    pub fn change(self, case: &Case, rng: &mut Rng) -> Option<Case> {
        let mut new = case.clone();
        let is_changed = match self {
            Self::Rename => rename(&mut new.program, rng),
            Self::Reorder => {
                let mut order: Vec<usize> = (0..case.program.items.len()).collect();
                rng.shuffle(&mut order);
                new.program.items = order
                    .iter()
                    .map(|i| case.program.items[*i].clone())
                    .collect();
                !order.is_sorted()
            }
            Self::Name => name_values(&mut new.program, rng),
            Self::Match => {
                let mut choices = Choices { rng, any: false };
                choices.walk_program(&mut new.program);
                choices.any
            }
            Self::Component => own_component(&mut new.program, rng),
            Self::Dead => dead_code(&mut new.program, rng),
            Self::Constant => constants(&mut new.program, rng),
        };
        is_changed.then_some(new)
    }
}

/// Texts of names that are seen from outside: they are printed, or belong to the library.
fn visible(program: &Program) -> BTreeSet<Rc<str>> {
    let mut all: BTreeSet<Rc<str>> = program.names[..program.fixed as usize]
        .iter()
        .cloned()
        .collect();
    all.extend(["children", "compare", "describe", "other"].map(Rc::from));
    for def in &program.types {
        match &def.shape {
            Shape::Struct(fields) => all.extend(
                fields
                    .iter()
                    .filter_map(|f| f.name)
                    .map(|id| program.names[id as usize].clone()),
            ),
            Shape::Enum(cases) => {
                let names = cases.iter().flat_map(|(id, fields)| {
                    [Some(*id)].into_iter().chain(fields.iter().map(|f| f.name))
                });
                all.extend(names.flatten().map(|id| program.names[id as usize].clone()));
            }
            Shape::Refined(..) => {}
        }
    }
    all
}

fn rename(program: &mut Program, rng: &mut Rng) -> bool {
    const PARTS: &[&str] = &[
        "ba", "co", "du", "fe", "gi", "ka", "lo", "mu", "ne", "pi", "ra", "so", "tu", "ve", "wi",
        "zo", "ö", "ж",
    ];
    let visible = visible(program);
    let mut used: BTreeSet<Rc<str>> = program.names.iter().cloned().collect();
    let mut new: BTreeMap<Rc<str>, Rc<str>> = BTreeMap::new();
    let old: Vec<Rc<str>> = program.names.clone();
    // The event that belongs to a property has its name from it.
    let property = |i: usize| {
        old[i]
            .strip_suffix("_change")
            .filter(|p| old.iter().any(|name| **name == **p))
    };
    let (events, others): (Vec<usize>, Vec<usize>) = (program.fixed as usize..old.len())
        .filter(|i| !visible.contains(&old[*i]))
        // The language has a use for these two names.
        .filter(|i| !matches!(&*old[*i], "children" | "change"))
        .partition(|i| property(*i).is_some());
    for i in others {
        let old = old[i].clone();
        let name = new.entry(old.clone()).or_insert_with(|| {
            loop {
                let mut name: String = (0..rng.below(2) + 2).map(|_| *rng.pick(PARTS)).collect();
                // One that ends in a number can't be a word that means something.
                name.push_str(&rng.below(100).to_string());
                if old.starts_with(char::is_uppercase) {
                    let mut chars = name.chars();
                    name = chars
                        .next()
                        .into_iter()
                        .flat_map(char::to_uppercase)
                        .chain(chars)
                        .collect();
                }
                let name: Rc<str> = name.into();
                if used.insert(name.clone()) {
                    return name;
                }
            }
        });
        program.names[i] = name.clone();
    }
    for i in events {
        if let Some(name) = property(i).and_then(|property| new.get(property)) {
            program.names[i] = format!("{name}_change").into();
        }
    }
    !new.is_empty()
}

pub(crate) fn new_name(program: &mut Program, start: &str) -> Id {
    let mut n = 1;
    while program
        .names
        .iter()
        .any(|name| **name == *format!("{start}{n}"))
    {
        n += 1;
    }
    program.add_name(&format!("{start}{n}"))
}

/// Gives names to values that a statement uses first.
fn name_values(program: &mut Program, rng: &mut Rng) -> bool {
    struct Names<'r> {
        rng: &'r mut Rng,
        next: Id,
        count: u32,
    }
    impl Change for Names<'_> {
        fn block(&mut self, block: &mut Block) {
            let mut new = Vec::new();
            for mut stmt in std::mem::take(block) {
                let value = match &mut stmt {
                    Stmt::Print(e) | Stmt::Return(Some(e)) => Some(e),
                    Stmt::Let {
                        value, other: None, ..
                    } => Some(value),
                    Stmt::Assign(place, None, value)
                        if place.path.iter().all(|s| !matches!(s, Step::Index(_))) =>
                    {
                        Some(value)
                    }
                    _ => None,
                };
                if let Some(value) = value
                    // A task can have a name, but no type.
                    && !matches!(value.ty, Type::Void | Type::Text(_))
                    && !matches!(value.kind, Kind::Spawn(_))
                    && self.rng.chance(30)
                {
                    let id = self.next;
                    self.next += 1;
                    self.count += 1;
                    let ty = value.ty.clone();
                    let old = std::mem::replace(value, Expr::var(id, ty.clone()));
                    new.push(Stmt::Let {
                        mutable: false,
                        pat: Pat::Name(id),
                        ty: Some(ty),
                        value: old,
                        other: None,
                    });
                }
                new.push(stmt);
            }
            *block = new;
        }
    }
    let mut names = Names {
        rng,
        next: program.names.len() as Id,
        count: 0,
    };
    names.walk_program(program);
    let count = names.count;
    for i in 0..count {
        let mut n = i;
        while program
            .names
            .iter()
            .any(|name| **name == *format!("named{n}"))
        {
            n += count;
        }
        program.add_name(&format!("named{n}"));
    }
    count > 0
}

struct Choices<'r> {
    rng: &'r mut Rng,
    any: bool,
}

fn lit(value: bool) -> Expr {
    Expr::lit(Value::Bool(value), Type::Bool)
}

impl Change for Choices<'_> {
    fn expr(&mut self, e: &mut Expr) {
        let Kind::If(choice) = &mut e.kind else {
            return;
        };
        let [Cond::Test(cond)] = &choice.conds[..] else {
            return;
        };
        if !self.rng.chance(50) {
            return;
        }
        self.any = true;
        let cond = cond.clone();
        let (then, other) = (std::mem::take(&mut choice.then), choice.other.take());
        if let (Some(other), true) = (other.clone(), self.rng.chance(30)) {
            let cond = Expr::new(Kind::Not(Box::new(cond)), Type::Bool);
            e.kind = Kind::If(Box::new(If {
                conds: vec![Cond::Test(cond)],
                then: other,
                other: Some(then),
            }));
            return;
        }
        let last = if self.rng.chance(50) {
            Pat::Any
        } else {
            Pat::Lit(lit(false))
        };
        let arm = |pat, body| Arm {
            pat,
            guard: None,
            body,
        };
        let arms = vec![
            arm(Pat::Lit(lit(true)), then),
            arm(last, other.unwrap_or_default()),
        ];
        e.kind = Kind::Match(Box::new(Match { on: cond, arms }));
    }

    fn view(&mut self, view: &mut View) {
        let View::If(conds, then, other) = view else {
            return;
        };
        let [Cond::Test(cond)] = &conds[..] else {
            return;
        };
        if self.rng.chance(50) {
            self.any = true;
            let arms = vec![
                (Pat::Lit(lit(true)), None, std::mem::take(then)),
                (Pat::Any, None, other.take().unwrap_or_default()),
            ];
            *view = View::Match(cond.clone(), arms);
        }
    }
}

/// What a view reads of what is around it.
#[derive(Default)]
struct Reads {
    locals: BTreeMap<Id, Type>,
    members: BTreeMap<Id, Type>,
    /// Whether it does more than read.
    is_tied: bool,
}

impl Visit for Reads {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            Kind::Var(id) => {
                self.locals.insert(*id, e.ty.clone());
            }
            Kind::Member(id) => {
                self.members.insert(*id, e.ty.clone());
            }
            Kind::Consumed(_)
            | Kind::Shared(..)
            | Kind::Emit(..)
            | Kind::Await(_)
            | Kind::Raw(_)
            | Kind::Chain(..)
            | Kind::Lambda(_)
            | Kind::Quantifier { .. } => {
                self.is_tied = true;
            }
            _ => {}
        }
    }
    fn view(&mut self, view: &View) {
        self.is_tied |= match view {
            View::Slot(_) | View::Raw(_) | View::Provide(..) => true,
            View::Node(node) => {
                !node.handlers.is_empty()
                    || node
                        .args
                        .iter()
                        .any(|(_, a)| !matches!(a, NodeArg::Value(_)))
            }
            View::Use(call) => {
                !call.handlers.is_empty()
                    || !call.extra.is_empty()
                    || call
                        .props
                        .iter()
                        .any(|p| matches!(p.value, PropValue::Bind(_)))
            }
            _ => false,
        };
    }
}

/// Moves a view that only shows something into a component of its own, which gets what it reads as
/// properties.
fn own_component(program: &mut Program, rng: &mut Rng) -> bool {
    struct Find {
        count: usize,
        chosen: Option<(usize, usize, View)>,
        part: usize,
        only: Option<usize>,
    }
    impl Visit for Find {
        fn views(&mut self, views: &Vec<View>) {
            for view in views {
                let fits = matches!(view, View::Node(_) | View::Use(_) | View::Text(_)) && {
                    let mut reads = Reads::default();
                    reads.walk_view(view);
                    let is_plain = |ty: &Type| {
                        !ty.any(&|t| {
                            matches!(
                                t,
                                Type::Func(..) | Type::View | Type::Param(_) | Type::Of(..)
                            )
                        })
                    };
                    !reads.is_tied
                        && reads
                            .locals
                            .values()
                            .chain(reads.members.values())
                            .all(is_plain)
                };
                if fits {
                    if self.only == Some(self.count) {
                        self.chosen = Some((self.part, self.count, view.clone()));
                    }
                    self.count += 1;
                }
            }
        }
    }
    let mut find = Find {
        count: 0,
        chosen: None,
        part: 0,
        only: None,
    };
    let look = |program: &Program, find: &mut Find| {
        find.count = 0;
        for (i, part) in program.parts.iter().enumerate() {
            find.part = i;
            find.walk_views(&part.root);
        }
    };
    look(program, &mut find);
    if find.count == 0 {
        return false;
    }
    find.only = Some(rng.below(find.count));
    look(program, &mut find);
    let Some((from, _, view)) = find.chosen else {
        return false;
    };
    let mut reads = Reads::default();
    reads.walk_view(&view);
    // Names that the view binds itself stay in it.
    let mut inner = Program {
        parts: vec![program.parts[from].clone()],
        ..Program::default()
    };
    inner.parts[0].root = vec![view.clone()];
    inner.parts[0].members.clear();
    let bound = crate::walk::local_names(&inner);
    let free: Vec<(Id, Type, bool)> = (reads
        .locals
        .iter()
        .filter(|(id, _)| !bound.contains(id) && **id != SELF))
    .map(|(id, ty)| (*id, ty.clone(), false))
    .chain(reads.members.iter().map(|(id, ty)| (*id, ty.clone(), true)))
    .collect();
    let mut props = Vec::new();
    let mut new_ids = BTreeMap::new();
    for (id, ty, is_member) in &free {
        let name = new_name(program, "given");
        new_ids.insert((*id, *is_member), name);
        props.push(Field {
            lent: false,
            name: Some(name),
            ty: ty.clone(),
            default: None,
        });
    }
    struct Rebind(BTreeMap<(Id, bool), Id>);
    impl Change for Rebind {
        fn expr(&mut self, e: &mut Expr) {
            let key = match e.kind {
                Kind::Var(id) => (id, false),
                Kind::Member(id) => (id, true),
                _ => return,
            };
            if let Some(new) = self.0.get(&key) {
                e.kind = Kind::Member(*new);
            }
        }
    }
    let mut root = vec![view];
    Rebind(new_ids).walk_views(&mut root);
    let name = new_name(program, "Moved");
    let part = program.parts.len();
    program.parts.push(Part {
        name,
        kind: PartKind::Component,
        props,
        events: Vec::new(),
        consumes: Vec::new(),
        members: Vec::new(),
        root,
    });
    program.items.push(Item::Part(part));
    let given = (free.into_iter().enumerate())
        .map(|(prop, (id, ty, is_member))| {
            let kind = if is_member {
                Kind::Member(id)
            } else {
                Kind::Var(id)
            };
            Prop {
                prop,
                named: true,
                value: PropValue::Value(Expr::new(kind, ty)),
            }
        })
        .collect();
    let call = View::Use(Use {
        part,
        props: given,
        handlers: Vec::new(),
        extra: Vec::new(),
        children: None,
    });
    struct Put {
        find: Find,
        at: usize,
        call: Option<View>,
    }
    impl Change for Put {
        fn views(&mut self, views: &mut Vec<View>) {
            for view in views {
                let before = self.find.count;
                self.find.views(&vec![view.clone()]);
                if before == self.at && self.find.count > before && self.call.is_some() {
                    *view = self.call.take().expect("checked");
                }
            }
        }
    }
    let at = find.only.expect("set above");
    let mut put = Put {
        find: Find {
            count: 0,
            chosen: None,
            part: 0,
            only: None,
        },
        at,
        call: Some(call),
    };
    for part in &mut program.parts[..part] {
        put.walk_views(&mut part.root);
    }
    put.call.is_none()
}

/// Statements that do nothing. `print` may only stand where something is printed already, because constants can use a function that
/// doesn't.
const IDLE: &[&str] = &[
    "while \"left\".count > 9 { break }",
    "for unneeded in [1].take(0) { if unneeded > 1 { continue } }",
    "if [1, 2].count > 2 { panic(\"never\") }",
    "if \"left\" == \"right\" { print(\"no\") }",
];

/// Whether this is one of the statements that [`Way::Dead`] adds. Nothing says whether what stands before it always leaves.
pub fn is_added(text: &str) -> bool {
    IDLE.contains(&text)
}

/// Goes through the expressions that could be constants. A name in a pattern is another thing, so
/// those of patterns don't count.
struct Places<'p, F> {
    closed: &'p Closed<'p>,
    each: F,
}

impl<F: FnMut(&mut Expr)> Change for Places<'_, F> {
    fn expr(&mut self, e: &mut Expr) {
        if self.closed.is_closed(e) {
            (self.each)(e);
        }
    }

    fn walk_pat(&mut self, _: &mut Pat) {}
}

/// Up to three expressions that could be constants, with their values.
pub(crate) fn closed_values(program: &Program, rng: &mut Rng) -> Vec<(usize, Expr, Value)> {
    let closed = Closed::new(program);
    let mut all = Vec::new();
    let each = |e: &mut Expr| all.push(e.clone());
    Places {
        closed: &closed,
        each,
    }
    .walk_program(&mut program.clone());
    let mut found = Vec::new();
    for _ in 0..12 {
        if found.len() == 3 || all.is_empty() {
            break;
        }
        let at = rng.below(all.len());
        if let Some(value) = closed.value(&all[at]) {
            found.push((at, all[at].clone(), value));
        }
    }
    found
}

/// Makes constants of some expressions.
fn constants(program: &mut Program, rng: &mut Rng) -> bool {
    let mut any = false;
    for _ in 0..rng.below(4) + 1 {
        let Some((at, value, _)) = closed_values(program, rng).into_iter().next() else {
            break;
        };
        any = true;
        let id = new_name(program, "constant");
        let old = program.clone();
        let mut count = 0;
        let each = |e: &mut Expr| {
            if count == at {
                e.kind = Kind::Const(id);
            }
            count += 1;
        };
        Places {
            closed: &Closed::new(&old),
            each,
        }
        .walk_program(program);
        let place = rng.below(program.items.len() + 1);
        let ty = value.ty.clone();
        program
            .items
            .insert(place, Item::Const(id, Some(ty), value));
    }
    any
}

/// Adds blocks whose condition doesn't hold, and declarations that nothing uses.
fn dead_code(program: &mut Program, rng: &mut Rng) -> bool {
    struct Dead<'r> {
        rng: &'r mut Rng,
        count: usize,
    }
    impl Change for Dead<'_> {
        fn block(&mut self, block: &mut Block) {
            // Nothing can stand behind the value of a block, or behind what leaves it.
            let goes_on =
                (block.last()).is_some_and(|s| matches!(s, Stmt::Let { .. } | Stmt::Assign(..)));
            if self.rng.chance(25) {
                let prints = block.iter().any(|s| matches!(s, Stmt::Print(_)));
                let some = &IDLE[..IDLE.len() - usize::from(!prints)];
                let places = block.len() + usize::from(goes_on);
                if places > 0 {
                    block.insert(
                        self.rng.below(places),
                        Stmt::Raw((*self.rng.pick(some)).into()),
                    );
                    self.count += 1;
                }
            }
        }
        fn views(&mut self, views: &mut Vec<View>) {
            // The root of a component can be only one, also after a `let`.
            let count = views.iter().filter(|v| !matches!(v, View::Let(..))).count();
            if self.rng.chance(25) && count > 1 {
                const NEVER: &[&str] = &[
                    "if \"left\" == \"right\" { Text(\"never\") }",
                    "match \"left\".count { case 9 => Text(\"never\"), case _ => {} }",
                ];
                views.insert(
                    self.rng.below(views.len() + 1),
                    View::Raw((*self.rng.pick(NEVER)).into()),
                );
                self.count += 1;
            }
        }
    }
    let mut dead = Dead { rng, count: 0 };
    dead.walk_program(program);
    let rng = dead.rng;
    const ITEMS: &[&str] = &[
        "func never_used(n: int) -> int = if n > 0 { never_used(n - 1) } else { n }",
        "const no_need = [1, 2, 3].map(n => n * 2)",
        "struct NeverUsed { a: int = 1; b: string? = none }",
        "component NeverUsedView { property label: string; state n = 0; Text(\"$label $n\") }",
    ];
    let at = rng.below(program.items.len() + 1);
    program
        .items
        .insert(at, Item::Raw((*rng.pick(ITEMS)).into()));
    true
}
