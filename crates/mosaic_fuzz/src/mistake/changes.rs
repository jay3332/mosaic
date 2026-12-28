//! Mistakes that are made by changing a right program itself, at any place in it.

use std::collections::{BTreeMap, BTreeSet};

use super::{CLOSE, File, Finder, Mistake, OPEN};
use crate::ast::*;
use crate::change::{closed_values, new_name};
use crate::closed::Closed;
use crate::make::Case;
use crate::print;
use crate::rng::Rng;
use crate::ui::*;
use crate::value::Value;
use crate::walk::{Change, Visit};

/// A way to break a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Break {
    /// A name that nothing has.
    Name,
    /// A value of another type where a type is written.
    Type,
    /// An operand of another type.
    Operand,
    /// A call without its last argument.
    Missing,
    /// A call with one argument more.
    More,
    /// A `match` without one of its cases.
    Arm,
    /// An `if` with a value, without `else`.
    Else,
    /// A `let` that is assigned to.
    Let,
    /// A field that isn't there.
    Field,
    /// A function whose last `return` is gone.
    Return,
    /// A component without a property that it needs.
    Property,
    /// A component without a handler that it needs.
    Handler,
    /// An argument that a component doesn't have.
    Argument,
    /// Two items with one name.
    Twice,
    /// A constant that stops, depending on the value of a part of the program.
    Constant,
}

/// All of them.
pub const BREAKS: [Break; 15] = [
    Break::Name,
    Break::Type,
    Break::Operand,
    Break::Missing,
    Break::More,
    Break::Arm,
    Break::Else,
    Break::Let,
    Break::Field,
    Break::Return,
    Break::Property,
    Break::Handler,
    Break::Argument,
    Break::Twice,
    Break::Constant,
];

impl Break {
    /// The code of the rule that it breaks.
    pub fn code(self) -> &'static str {
        match self {
            Self::Name => "name.unknown",
            Self::Type => "type.mismatch",
            Self::Operand => "type.operator",
            Self::Missing | Self::More => "call.arguments",
            Self::Arm => "match.missing",
            Self::Else => "type.missing_else",
            Self::Let => "assign.target",
            Self::Field => "type.unknown_member",
            Self::Return => "function.missing_return",
            Self::Property => "component.missing_property",
            Self::Handler => "event.unhandled",
            Self::Argument => "component.unknown_argument",
            Self::Twice => "name.duplicate",
            Self::Constant => "const.stops",
        }
    }

    /// Breaks a right program somewhere, if it has a place for that.
    pub fn change(self, case: &Case, rng: &mut Rng) -> Option<Mistake> {
        if self == Self::Constant {
            return constant(case, rng);
        }
        let old = &case.program;
        let mut breaker = Breaker {
            old,
            how: self,
            at: None,
            count: 0,
            chained: BTreeSet::new(),
            is_given: false,
            once: BTreeMap::new(),
        };
        if self == Self::Let {
            let mut writes = Writes::default();
            writes.walk_program(old);
            breaker.once = writes
                .0
                .into_iter()
                .filter(|(_, (declared, written))| *declared && *written == 1)
                .collect();
        }
        breaker.walk(&mut old.clone());
        let count = breaker.count;
        if count == 0 {
            return None;
        }
        breaker.at = Some(rng.below(count));
        breaker.count = 0;
        let mut new = case.clone();
        breaker.walk(&mut new.program);
        let wrong = File::new("main.mos", &new.source());
        // The place can be in something that isn't printed.
        (!wrong.marks.is_empty()).then(|| Mistake {
            code: self.code(),
            is_warning: false,
            // Without `else` the type is `void`, which can be what is reported.
            is_free: self == Self::Else,
            others: Vec::new(),
            finder: Finder::Checker,
            right: vec![File::new("main.mos", &case.source())],
            wrong: vec![wrong],
        })
    }
}

/// A constant that is computed from what an expression of the program gives, and stops only if it
/// is computed right or only if it isn't.
fn constant(case: &Case, rng: &mut Rng) -> Option<Mistake> {
    let is_plain = |ty: &Type| {
        matches!(
            ty,
            Type::Bool | Type::Int(_) | Type::Float | Type::Float32 | Type::Dim(_)
        ) || matches!(ty, Type::Bytes | Type::Char | Type::Str | Type::Color)
    };
    let has_literal = |value: &Value| match value {
        Value::Float(_) | Value::Float32(_) | Value::Dim(..) => value.as_float().is_finite(),
        _ => true,
    };
    let closed = Closed::new(&case.program);
    let found = (0..4).flat_map(|_| closed_values(&case.program, rng));
    let found: Vec<_> = found
        .filter(|(_, e, value)| is_plain(&e.ty) && has_literal(value))
        // Texts for people have a value for each language, and JSON isn't always written and read while compiling.
        .filter(|(_, e, _)| !closed.calls(e, &["text", "json.encode", "json.decode"]))
        .take(1)
        .collect();
    let (_, e, value) = found.into_iter().next()?;
    let divides = matches!(e.ty, Type::Int(_)) && rng.chance(50);
    let form = |is_wrong: bool| {
        let mut new = case.clone();
        let program = &mut new.program;
        let (known, sure) = (new_name(program, "known"), new_name(program, "sure"));
        let ty = e.ty.clone();
        let literal = print::expression(program, &Expr::lit(value.clone(), ty.clone()));
        let (known_name, name) = (program.name(known), program.name(sure));
        let text = if divides {
            let one = if is_wrong { "" } else { " + 1" };
            format!(
                "{} = 1 / ({known_name} - ({literal}){one})",
                print::ty(program, &ty)
            )
        } else {
            let compare = if is_wrong { "==" } else { "!=" };
            format!(
                "int = if {known_name} {compare} ({literal}) {{ panic(\"it stops\") }} else {{ 1 }}"
            )
        };
        let text = marked(&format!("const {name}: {text}"));
        program.items.push(Item::Const(known, Some(ty), e.clone()));
        program.items.push(Item::Raw(text.into()));
        vec![File::new("main.mos", &new.source())]
    };
    let (right, wrong) = (form(false), form(true));
    Some(Mistake {
        code: Break::Constant.code(),
        is_warning: false,
        is_free: false,
        others: Vec::new(),
        finder: Finder::Checker,
        right,
        wrong,
    })
}

/// How often each local name is declared with `var`, and written.
#[derive(Default)]
struct Writes(BTreeMap<Id, (bool, u32)>);

impl Visit for Writes {
    fn expr(&mut self, e: &Expr) {
        if let Kind::Lend(place) = &e.kind
            && let Root::Local(id) = place.root
        {
            self.0.entry(id).or_default().1 += 2;
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                mutable: true,
                pat: Pat::Name(id),
                ..
            } => self.0.entry(*id).or_default().0 = true,
            Stmt::Assign(place, ..) => {
                if let Root::Local(id) = place.root {
                    self.0.entry(id).or_default().1 += 1;
                }
            }
            // This would be another code.
            Stmt::Mutate { on, .. } | Stmt::MutateOwn { on, .. } => {
                if let Root::Local(id) = on.root {
                    self.0.entry(id).or_default().1 += 2;
                }
            }
            _ => {}
        }
    }
}

struct Breaker<'p> {
    old: &'p Program,
    how: Break,
    at: Option<usize>,
    count: usize,
    /// Names for the values in the middle of `a?.b`, which can't be printed alone.
    chained: BTreeSet<Id>,
    /// The expression that is looked at is what a lambda gives.
    is_given: bool,
    /// Variables that are assigned to once.
    once: BTreeMap<Id, (bool, u32)>,
}

fn marked(text: &str) -> String {
    format!("{OPEN}{text}{CLOSE}")
}

fn is_concrete(ty: &Type) -> bool {
    !ty.any(&|t| matches!(t, Type::Param(_) | Type::Of(..) | Type::View))
}

impl Breaker<'_> {
    /// Counts a place. Says whether it is the one to be changed.
    fn here(&mut self) -> bool {
        self.count += 1;
        self.at == Some(self.count - 1)
    }

    fn raw(text: String) -> Kind {
        Kind::Raw(text.into())
    }

    /// Whether the expression means the same when it is printed alone.
    fn is_alone(&self, e: &Expr) -> bool {
        self.chained.is_empty() || crate::walk::uses(e).is_disjoint(&self.chained)
    }

    /// A value that fits into no place for the type. A refinement type of the program can stand for
    /// any base.
    fn misfit(&self, ty: &Type) -> Option<&'static str> {
        Some(match ty {
            Type::Str | Type::Char => "2.5",
            Type::Int(_)
            | Type::Float
            | Type::Float32
            | Type::Bool
            | Type::Dim(_)
            | Type::Bytes
            | Type::Tuple(_)
            | Type::List(_)
            | Type::Map(..)
            | Type::Set(_) => "\"wrong\"",
            Type::Named(def, _) => match &self.old.types[*def].shape {
                Shape::Refined(base, ..) => self.misfit(base)?,
                _ => "\"wrong\"",
            },
            _ => return None,
        })
    }

    fn mismatch(&mut self, ty: &Type, value: &mut Expr) {
        if is_concrete(ty)
            && let Some(wrong) = self.misfit(ty)
            && self.here()
        {
            value.kind = Self::raw(marked(wrong));
        }
    }

    fn walk(&mut self, program: &mut Program) {
        match self.how {
            Break::Return => {
                for func in &mut program.funcs {
                    if let Some(Body::Block(block)) = &mut func.body
                        && matches!(block.last(), Some(Stmt::Return(Some(_))))
                        && self.here()
                    {
                        block.pop();
                        block.insert(0, Stmt::Raw(OPEN.to_string().into()));
                        block.push(Stmt::Raw(CLOSE.to_string().into()));
                    }
                }
            }
            Break::Twice => {
                for i in 0..program.items.len() {
                    let item = program.items[i].clone();
                    if matches!(
                        item,
                        Item::Func(_) | Item::Const(..) | Item::Type(_) | Item::Part(_)
                    ) && self.here()
                    {
                        let text = marked(&print::item(self.old, &item));
                        program.items[i] = Item::Raw(text.clone().into());
                        program.items.push(Item::Raw(text.into()));
                    }
                }
            }
            Break::Type => {
                for func in &mut program.funcs {
                    // Without a type, what a constant of an `extend` must be is said by the trait.
                    if let (Some(Body::Expr(value)), false) =
                        (&mut func.body, func.mode == Mode::Const)
                    {
                        self.mismatch(&func.result, value);
                    }
                }
                self.walk_program(program);
            }
            _ => self.walk_program(program),
        }
    }
}

impl Change for Breaker<'_> {
    fn expr(&mut self, e: &mut Expr) {
        if let Kind::Chain(_, id, _) = e.kind {
            self.chained.insert(id);
        }
        let is_lambda = matches!(&e.kind, Kind::Lambda(it) if matches!(it.body, Body::Expr(_)));
        let is_given = std::mem::replace(&mut self.is_given, is_lambda);
        let old = self.old;
        match (self.how, &mut e.kind) {
            (Break::Name, Kind::Var(id)) => {
                if !self.chained.contains(id) && self.here() {
                    e.kind = Self::raw(marked("no_such_name"));
                }
            }
            (Break::Operand, Kind::Binary(Op::Add | Op::Sub | Op::Mul | Op::Div, a, b)) => {
                let is_number = matches!(
                    a.ty,
                    Type::Int(_) | Type::Float | Type::Float32 | Type::Dim(_)
                );
                // A literal takes the type that the other side asks for, and then it is another
                // mistake.
                if is_number
                    && !matches!(a.kind, Kind::Lit(Value::Int(..), _))
                    && self.is_alone(a)
                    && self.here()
                {
                    b.kind = Self::raw("\"wrong\"".into());
                    e.kind = Self::raw(format!("({})", marked(&print::expression(old, e))));
                }
            }
            (Break::Missing | Break::More, Kind::Call { func, written, .. }) => {
                let def = &old.funcs[*func];
                let count = def.params.len();
                if !def.generics.is_empty() || *written || !self.is_alone(e) {
                    return;
                }
                let Kind::Call { args, .. } = &mut e.kind else {
                    return;
                };
                if self.how == Break::More {
                    if args.iter().all(|a| !a.named) && args.len() == count && self.here() {
                        let text = print::expression(old, e);
                        let start = text
                            .strip_suffix(')')
                            .expect("a call ends with its arguments");
                        let comma = if count == 0 { "" } else { ", " };
                        e.kind = Self::raw(marked(&format!("{start}{comma}1)")));
                    }
                } else if args
                    .last()
                    .is_some_and(|a| def.params[a.param].default.is_none())
                    && self.here()
                {
                    args.pop();
                    e.kind = Self::raw(marked(&print::expression(old, e)));
                }
            }
            (Break::Arm, Kind::Match(choice)) => {
                if !self.is_alone_match(choice) {
                    return;
                }
                if let Some(arm) =
                    removable(choice.arms.iter().map(|a| (&a.pat, a.guard.is_some())))
                    && self.here()
                {
                    choice.arms.remove(arm);
                    e.kind = Self::raw(marked(&print::expression(old, e)));
                }
            }
            // A lambda may give nothing, and then `map` makes a list of that. The specification doesn't say yet whether it may.
            (Break::Else, Kind::If(choice)) if !is_given => {
                let has_value =
                    e.ty != Type::Void && matches!(choice.then.last(), Some(Stmt::Expr(_)));
                if has_value && choice.other.is_some() && self.is_alone(e) && self.here() {
                    let Kind::If(choice) = &mut e.kind else {
                        return;
                    };
                    choice.other = None;
                    e.kind = Self::raw(marked(&print::expression(old, e)));
                }
            }
            (Break::Field, Kind::Field(on, _)) => {
                if self.is_alone(on) && self.here() {
                    // The printer leaves out `self.`, so another part of it is changed than the
                    // field.
                    let on = Expr::new(Kind::Tuple(vec![(**on).clone()]), on.ty.clone());
                    e.kind = Self::raw(format!(
                        "{}.{}",
                        print::expression(old, &on),
                        marked("no_such_field")
                    ));
                }
            }
            (Break::Type, Kind::Call { func, args, .. }) => {
                let def = &old.funcs[*func];
                if def.generics.is_empty() {
                    for arg in args {
                        if matches!(arg.value.kind, Kind::Lend(_)) {
                            continue;
                        }
                        self.mismatch(&def.params[arg.param].ty, &mut arg.value);
                    }
                }
            }
            _ => {}
        }
    }

    fn stmt(&mut self, stmt: &mut Stmt) {
        match (self.how, &mut *stmt) {
            (
                Break::Type,
                Stmt::Let {
                    ty: Some(ty),
                    value,
                    other: None,
                    ..
                },
            ) => {
                let ty = ty.clone();
                self.mismatch(&ty, value);
            }
            (
                Break::Let,
                Stmt::Let {
                    mutable,
                    pat: Pat::Name(id),
                    ..
                },
            ) => {
                if self.once.contains_key(id) && self.here() {
                    *mutable = false;
                    let id = *id;
                    self.once.retain(|other, _| *other == id);
                    self.at = Some(usize::MAX);
                }
            }
            (Break::Let, Stmt::Assign(place, ..))
                if self.at == Some(usize::MAX)
                    && matches!(place.root, Root::Local(id) if self.once.contains_key(&id)) =>
            {
                *stmt = Stmt::Raw(marked(&print::statement(self.old, stmt)).into());
            }
            _ => {}
        }
    }

    fn view(&mut self, view: &mut View) {
        let old = self.old;
        if let View::Match(_, arms) = view {
            if self.how == Break::Arm
                && let Some(arm) =
                    removable(arms.iter().map(|(pat, guard, _)| (pat, guard.is_some())))
                && self.here()
            {
                arms.remove(arm);
                *view = View::Raw(marked(&print::view(old, view)).into());
            }
            return;
        }
        let View::Use(call) = view else { return };
        let part = &old.parts[call.part];
        match self.how {
            Break::Property => {
                // Without a `bind`, a handler is missing too.
                let needed = |p: &Prop| {
                    part.props[p.prop].default.is_none() && !matches!(p.value, PropValue::Bind(_))
                };
                let Some(at) = call.props.iter().rposition(needed) else {
                    return;
                };
                // Values without names after it would move to another property.
                if call.props[at..].iter().skip(1).any(|p| !p.named) || !self.here() {
                    return;
                }
                call.props.remove(at);
            }
            Break::Handler => {
                // What `bind` needs is handled by it.
                let is_bound = |event: Id| {
                    let bound = call
                        .props
                        .iter()
                        .filter(|p| matches!(p.value, PropValue::Bind(_)));
                    bound.into_iter().any(|p| {
                        let name = part.props[p.prop].name.map_or("", |id| old.name(id));
                        let own = format!("{name}_change");
                        [own.as_str(), "change"].contains(&old.name(event))
                    })
                };
                let is_needed = |h: &Handler| {
                    matches!(h.event, EventName::Own(i)
                        if !part.events[i].is_optional && !is_bound(part.events[i].name))
                };
                let Some(at) = call.handlers.iter().position(is_needed) else {
                    return;
                };
                if !self.here() {
                    return;
                }
                call.handlers.remove(at);
            }
            Break::Argument => {
                if !self.here() {
                    return;
                }
                call.extra
                    .push(("no_such_argument", NodeArg::Raw("1".into())));
            }
            _ => return,
        }
        *view = View::Raw(marked(&print::view(old, view)).into());
    }
}

impl Breaker<'_> {
    fn is_alone_match(&self, choice: &Match) -> bool {
        self.chained.is_empty()
            || self.is_alone(&Expr::new(
                Kind::Match(Box::new(choice.clone())),
                Type::Void,
            ))
    }
}

/// The arm whose case no other arm has, in a `match` in which each arm is for one case.
fn removable<'a>(arms: impl Iterator<Item = (&'a Pat, bool)>) -> Option<usize> {
    let mut seen: Vec<(usize, bool)> = Vec::new();
    for (pat, has_guard) in arms {
        let Pat::Case(_, case, parts) = pat else {
            return None;
        };
        let takes_all = parts
            .iter()
            .flatten()
            .all(|p| matches!(p, Pat::Any | Pat::Name(_)));
        seen.push((*case, takes_all && !has_guard));
    }
    let is_single =
        |i: &usize| seen[*i].1 && seen.iter().filter(|(case, _)| *case == seen[*i].0).count() == 1;
    // A match without arms is another mistake.
    (0..seen.len())
        .rev()
        .find(is_single)
        .filter(|_| seen.len() > 1)
}
