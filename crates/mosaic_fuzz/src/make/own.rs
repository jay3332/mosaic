//! Which types the compiler finds without being told: the rules for finding a type, as far as the
//! generator uses them.

use crate::ast::*;

/// What an expression says about its own type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// It has its type by itself.
    Fixed,
    /// It takes on another type easily. Whether it has the right one by itself.
    Flexible(bool),
    /// Where no type is expected, it has none or another one.
    Not,
}

/// The type of several expressions together.
fn join(all: impl IntoIterator<Item = Own>) -> Own {
    let (mut has_fixed, mut is_known) = (false, true);
    for own in all {
        match own {
            Own::Fixed => has_fixed = true,
            Own::Flexible(known) => is_known &= known,
            Own::Not => return Own::Not,
        }
    }
    if has_fixed {
        Own::Fixed
    } else {
        Own::Flexible(is_known)
    }
}

fn of_block(block: &Block) -> Own {
    match block.last() {
        Some(Stmt::Expr(e)) => own(e),
        _ => Own::Not,
    }
}

/// Whether every type parameter is found from an argument that has its type by itself.
fn is_found<'a>(params: &[Id], args: impl Iterator<Item = (&'a Type, &'a Expr)> + Clone) -> bool {
    let mut known: Vec<Id> = Vec::new();
    params.iter().all(|x| {
        let mut any = false;
        for (ty, e) in args.clone() {
            if let (Type::Func(from, to), Kind::Lambda(_)) = (ty, &e.kind) {
                // A lambda gives the type of its result, once those of its parameters are known.
                let is_open =
                    |t: &Type| t.any(&|t| matches!(t, Type::Param(id) if !known.contains(id)));
                any |= to.any(&|t| *t == Type::Param(*x))
                    && !from.iter().any(is_open)
                    && has_result(e, to);
                continue;
            }
            if ty.any(&|t| *t == Type::Param(*x)) {
                match own(e) {
                    Own::Fixed => any = true,
                    Own::Flexible(true) if *ty == Type::Param(*x) => any = true,
                    Own::Flexible(_) if *ty == Type::Param(*x) => {}
                    _ => return false,
                }
            }
        }
        known.extend(any.then_some(*x));
        any
    })
}

/// As [`own`], for a place where a refinement type counts as its base.
fn operand(e: &Expr) -> Own {
    match &e.kind {
        Kind::Convert(inner) if matches!(inner.ty, Type::Named(..)) => own(inner),
        _ => own(e),
    }
}

fn found(is_found: bool) -> Own {
    if is_found { Own::Fixed } else { Own::Not }
}

/// The program in which types are looked up.
#[derive(Clone, Copy)]
pub struct Types<'p>(pub &'p Program);

/// The parameters of a type, and the types in each of its cases.
type ShapeOf = (Vec<Id>, Vec<Vec<Type>>);
/// The type parameters of a function, its parameters and its result.
type FuncOf = (Vec<Id>, Vec<Type>, Type);

thread_local! {
    /// The definitions that [`own`] needs: for each type its parameters and the types of its fields
    /// and payloads.
    static SHAPES: std::cell::RefCell<Vec<ShapeOf>> = const { std::cell::RefCell::new(Vec::new()) };
    static FUNCS: std::cell::RefCell<Vec<FuncOf>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Types<'_> {
    /// Tells [`own`] about declarations that are new since the last time.
    pub fn learn(self) {
        SHAPES.with_borrow_mut(|shapes| {
            shapes.clear();
            shapes.extend(self.0.types.iter().map(|t| {
                let parts =
                    |fields: &[Field]| fields.iter().map(|f| f.ty.clone()).collect::<Vec<_>>();
                let all = match &t.shape {
                    Shape::Struct(fields) => vec![parts(fields)],
                    Shape::Enum(cases) => cases.iter().map(|(_, fields)| parts(fields)).collect(),
                    Shape::Refined(..) => Vec::new(),
                };
                (t.params.clone(), all)
            }));
        });
        FUNCS.with_borrow_mut(|funcs| {
            funcs.clear();
            funcs.extend(self.0.funcs.iter().map(|f| {
                let generics = f.generics.iter().map(|(id, _)| *id);
                let generics = generics.filter(|id| !self.0.is_pinned(*id)).collect();
                (
                    generics,
                    f.params.iter().map(|p| p.ty.clone()).collect(),
                    f.result.clone(),
                )
            }));
        });
    }
}

fn of_parts(def: usize, case: usize, args: &[Arg]) -> Own {
    SHAPES.with_borrow(|shapes| {
        let (params, cases) = &shapes[def];
        if params.is_empty() {
            return Own::Fixed;
        }
        let types = &cases[case];
        found(is_found(
            params,
            args.iter().map(|a| (&types[a.param], &a.value)),
        ))
    })
}

/// What an expression says about its own type.
pub fn own(e: &Expr) -> Own {
    match &e.kind {
        Kind::Lit(..) => match &e.ty {
            Type::Int(kind) => Own::Flexible(*kind == IntKind::Int),
            Type::Float32 => Own::Not,
            _ => Own::Fixed,
        },
        Kind::None => Own::Flexible(false),
        Kind::Convert(_) => Own::Not,
        Kind::Call {
            func,
            written,
            args,
            ..
        } => FUNCS.with_borrow(|funcs| {
            let (generics, params, _) = &funcs[*func];
            found(*written || is_found(generics, args.iter().map(|a| (&params[a.param], &a.value))))
        }),
        Kind::TypeCall {
            of: Type::Named(def, given),
            func,
            args,
        } if !given.is_empty() => {
            let generics = SHAPES.with_borrow(|shapes| shapes[*def].0.clone());
            FUNCS.with_borrow(|funcs| {
                let params = &funcs[*func].1;
                found(is_found(
                    &generics,
                    args.iter().map(|a| (&params[a.param], &a.value)),
                ))
            })
        }
        Kind::Library { name, args, .. } => match (*name, args) {
            ("map" | "flat_map" | "map_values" | "map_error" | "grouped", Some(args))
                if !args.is_empty() =>
            {
                found(has_result(&args[0].value, &Type::Param(0)))
            }
            // The body must be an optional by itself, and a literal isn't.
            ("compact_map", Some(args)) if !args.is_empty() => {
                found(own_result(&args[0].value) == Own::Fixed)
            }
            ("fold" | "ok_or", Some(args)) => found(matches!(own(&args[0].value), Own::Fixed)),
            _ => Own::Fixed,
        },
        Kind::LibraryStatic { of, name, args } => match (of, *name) {
            (Some(Type::List(_)), _) => found(matches!(
                own(&args[1].value),
                Own::Fixed | Own::Flexible(true)
            )),
            (Some(Type::Set(_)), _) => found(matches!(
                own(&args[0].value),
                Own::Fixed | Own::Flexible(true)
            )),
            (None, "min" | "max" | "clamp") => found(matches!(
                join(args.iter().map(|a| own(&a.value))),
                Own::Fixed | Own::Flexible(true)
            )),
            (None, "panic") => Own::Not,
            (None, "run") => {
                found(asks_for_type(&e.ty) || has_result(&args[0].value, &Type::Param(0)))
            }
            _ => Own::Fixed,
        },
        Kind::Binary(op, a, b) => match op {
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::And | Op::Or | Op::Xor => {
                match (operand(a), operand(b)) {
                    (Own::Flexible(a), Own::Flexible(b)) => Own::Flexible(a && b),
                    (Own::Not, _) | (_, Own::Not) => Own::Not,
                    _ => Own::Fixed,
                }
            }
            Op::Shl | Op::Shr => own(a),
            _ => Own::Fixed,
        },
        Kind::Negate(a) => own(a),
        Kind::Not(a) => own(a),
        Kind::If(choice) => join([
            of_block(&choice.then),
            choice.other.as_ref().map_or(Own::Not, of_block),
        ]),
        Kind::Match(choice) => join(choice.arms.iter().map(|arm| of_block(&arm.body))),
        Kind::List(items) => {
            if matches!(e.ty, Type::Set(_)) && !items.is_empty() {
                return Own::Not;
            }
            if items.is_empty() {
                Own::Flexible(false)
            } else {
                join(items.iter().map(own))
            }
        }
        Kind::Map(entries) => {
            if entries.is_empty() {
                return Own::Flexible(false);
            }
            let (keys, values) = (
                join(entries.iter().map(|e| own(&e.0))),
                join(entries.iter().map(|e| own(&e.1))),
            );
            match (keys, values) {
                (Own::Flexible(a), Own::Flexible(b)) => Own::Flexible(a && b),
                (Own::Not | Own::Flexible(false), _) | (_, Own::Not | Own::Flexible(false)) => {
                    Own::Not
                }
                _ => Own::Fixed,
            }
        }
        Kind::Tuple(parts) => {
            let all: Vec<Own> = parts.iter().map(own).collect();
            if all.iter().all(|o| matches!(o, Own::Flexible(_))) {
                Own::Flexible(all.iter().all(|o| *o == Own::Flexible(true)))
            } else {
                found(
                    all.iter()
                        .all(|o| matches!(o, Own::Fixed | Own::Flexible(true))),
                )
            }
        }
        Kind::New(args) => {
            let Type::Named(def, _) = e.ty else {
                return Own::Not;
            };
            of_parts(def, 0, args)
        }
        Kind::Case {
            case,
            args,
            implied,
        } => {
            let Type::Named(def, _) = e.ty else {
                return Own::Not;
            };
            if *implied {
                Own::Flexible(false)
            } else {
                of_parts(def, *case, args)
            }
        }
        Kind::Lambda(lambda) => found(
            lambda
                .params
                .iter()
                .all(|(id, ty)| id.is_some() && ty.is_some())
                && has_result(e, &Type::Param(0)),
        ),
        Kind::Raw(_) => Own::Fixed,
        _ => Own::Fixed,
    }
}

/// Whether `run` is called with its type argument. A result that is just a type parameter is
/// expected without its `?` and as the base of a refinement type, and what the lambda gives is
/// looked at after that.
pub fn writes_result(program: &Program, ty: &Type) -> bool {
    match ty {
        Type::Optional(_) => true,
        Type::Named(def, _) => matches!(program.types[*def].shape, Shape::Refined(..)),
        _ => false,
    }
}

/// The same for the program that is being made.
fn asks_for_type(ty: &Type) -> bool {
    match ty {
        Type::Optional(_) => true,
        Type::Named(def, _) => SHAPES.with_borrow(|shapes| shapes[*def].1.is_empty()),
        _ => false,
    }
}

/// Whether the result of a lambda, or of the name of one, says what the type parameters in this
/// type are.
fn has_result(e: &Expr, to: &Type) -> bool {
    match own_result(e) {
        Own::Fixed => true,
        // A literal has a type for a type parameter, but none that is made of one.
        Own::Flexible(true) => matches!(to, Type::Param(_)),
        _ => false,
    }
}

/// What a lambda, or the name of one, says about the type of its result.
fn own_result(e: &Expr) -> Own {
    match &e.kind {
        Kind::Lambda(lambda) => match &lambda.body {
            Body::Expr(e) => own(e),
            Body::Block(block) => {
                let mut results = Vec::new();
                returns(block, &mut results);
                if results.is_empty() {
                    Own::Not
                } else {
                    join(results)
                }
            }
        },
        _ => found(own(e) == Own::Fixed),
    }
}

/// What the expressions after `return` in a block say about their types.
fn returns(block: &Block, all: &mut Vec<Own>) {
    for stmt in block {
        match stmt {
            Stmt::Return(Some(e)) => all.push(own(e)),
            Stmt::Expr(Expr {
                kind: Kind::If(choice),
                ..
            }) => {
                returns(&choice.then, all);
                choice.other.iter().for_each(|other| returns(other, all));
            }
            Stmt::Expr(Expr {
                kind: Kind::Match(choice),
                ..
            }) => choice.arms.iter().for_each(|arm| returns(&arm.body, all)),
            Stmt::For(_, _, block)
            | Stmt::While(_, block)
            | Stmt::Let {
                other: Some(block), ..
            } => returns(block, all),
            _ => {}
        }
    }
}

/// Whether a whole number has lost its rest in a division.
pub fn has_lost_rest(e: &Expr) -> bool {
    match &e.kind {
        Kind::Binary(Op::Div, ..) => true,
        Kind::Binary(Op::Add | Op::Sub | Op::Mul, a, b) => has_lost_rest(a) || has_lost_rest(b),
        Kind::Negate(a) | Kind::Convert(a) => has_lost_rest(a),
        Kind::If(choice) => {
            ends_without_rest(&choice.then) || choice.other.as_ref().is_some_and(ends_without_rest)
        }
        Kind::Match(choice) => choice.arms.iter().any(|arm| ends_without_rest(&arm.body)),
        _ => false,
    }
}

/// The same for the value of a block.
fn ends_without_rest(block: &Block) -> bool {
    matches!(block.last(), Some(Stmt::Expr(e)) if has_lost_rest(e))
}

/// Whether the type that its place expects can't change what an expression means.
pub fn is_opaque(e: &Expr) -> bool {
    if own(e) != Own::Fixed {
        return false;
    }
    match &e.kind {
        Kind::If(_)
        | Kind::Match(_)
        | Kind::List(_)
        | Kind::Map(_)
        | Kind::Tuple(_)
        | Kind::Lambda(_) => false,
        Kind::Binary(_, a, b) => is_opaque(a) || is_opaque(b) || e.ty == Type::Bool,
        Kind::Negate(a) | Kind::Not(a) => is_opaque(a),
        Kind::New(_) | Kind::Case { .. } => {
            matches!(&e.ty, Type::Named(_, args) if args.is_empty())
        }
        Kind::Call { func, .. } => FUNCS.with_borrow(|funcs| {
            let (generics, _, result) = &funcs[*func];
            generics.is_empty() || matches!(result, Type::Param(_))
        }),
        Kind::TypeCall {
            of: Type::Named(_, given),
            ..
        } => given.is_empty(),
        Kind::Library { name, .. } => !matches!(
            *name,
            "map"
                | "compact_map"
                | "flat_map"
                | "map_values"
                | "map_error"
                | "grouped"
                | "fold"
                | "ok_or"
        ),
        Kind::LibraryStatic { of, name, .. } => {
            !matches!(of, Some(Type::List(_) | Type::Set(_)))
                && !matches!(*name, "run" | "min" | "max" | "clamp")
        }
        Kind::Chain(..) => false,
        _ => true,
    }
}
