//! What every program has from the library.

use std::rc::Rc;

use crate::ast::*;

/// `Result` in [`Program::types`].
pub const RESULT: usize = 0;
/// `Order`.
pub const ORDER: usize = 1;
/// `Load`.
pub const LOAD: usize = 2;
/// `JsonError`.
pub const JSON_ERROR: usize = 3;
/// `Point`.
pub const POINT: usize = 4;
/// `Json`.
pub const JSON: usize = 5;
/// `Rest`, which has what a struct doesn't know of an object in JSON.
pub const REST: usize = 6;
/// How many types there are from the library.
pub const LIBRARY: usize = 7;

/// The case `ok` of a `Result`.
pub const OK: usize = 0;
/// The case `error` of a `Result`.
pub const ERROR: usize = 1;
/// The case `less` of an `Order`.
pub const LESS: usize = 0;
/// The case `loading` of a `Load`.
pub const LOADING: usize = 0;
/// The case `failed` of a `Load`.
pub const FAILED: usize = 1;
/// The case `ready` of a `Load`.
pub const READY: usize = 2;

impl Program {
    /// A program without items. It knows some types of the library.
    pub fn empty() -> Self {
        let mut program = Self::default();
        let this = program.add_name("self");
        assert_eq!(this, SELF);
        let this = program.add_name("Self");
        assert_eq!(this, SELF_TYPE);
        let mut add = |name: &str, params: &[&str], shape: &dyn Fn(&mut Self, &[Id]) -> Shape| {
            let name = program.add_name(name);
            let params: Vec<Id> = params.iter().map(|p| program.add_name(p)).collect();
            let shape = shape(&mut program, &params);
            program.types.push(TypeDef {
                name,
                params,
                shape,
                is_library: true,
                members: Vec::new(),
            });
        };
        let part = |ty| Field {
            lent: false,
            name: None,
            ty,
            default: None,
        };
        add("Result", &["T", "E"], &|p, ids| {
            Shape::Enum(vec![
                (p.add_name("ok"), vec![part(Type::Param(ids[0]))]),
                (p.add_name("error"), vec![part(Type::Param(ids[1]))]),
            ])
        });
        add("Order", &[], &|p, _| {
            Shape::Enum(
                ["less", "equal", "greater"]
                    .map(|c| (p.add_name(c), Vec::new()))
                    .to_vec(),
            )
        });
        add("Load", &["T", "E"], &|p, ids| {
            Shape::Enum(vec![
                (p.add_name("loading"), Vec::new()),
                (p.add_name("failed"), vec![part(Type::Param(ids[1]))]),
                (p.add_name("ready"), vec![part(Type::Param(ids[0]))]),
            ])
        });
        let field = |p: &mut Self, name: &str, ty| Field {
            lent: false,
            name: Some(p.add_name(name)),
            ty,
            default: None,
        };
        add("JsonError", &[], &|p, _| {
            Shape::Struct(vec![
                field(p, "message", Type::Str),
                field(p, "path", Type::Str),
            ])
        });
        add("Point", &[], &|p, _| {
            Shape::Struct(vec![
                field(p, "x", Type::Dim(Dim::Px)),
                field(p, "y", Type::Dim(Dim::Px)),
            ])
        });
        let json = || Type::Named(JSON, Vec::new());
        let by_name = || Type::Map(Rc::new(Type::Str), Rc::new(json()));
        add("Json", &[], &|p, _| {
            Shape::Enum(vec![
                (p.add_name("null"), Vec::new()),
                (p.add_name("bool"), vec![part(Type::Bool)]),
                (p.add_name("number"), vec![part(Type::Float)]),
                (p.add_name("text"), vec![part(Type::Str)]),
                (p.add_name("list"), vec![part(json().list())]),
                (p.add_name("object"), vec![part(by_name())]),
            ])
        });
        add("Rest", &[], &|p, _| {
            let mut values = field(p, "values", by_name());
            values.default = Some(Expr::new(Kind::Map(Vec::new()), by_name()));
            Shape::Struct(vec![values])
        });
        program.fixed = program.names.len() as Id;
        program
    }
}

/// The name `self`.
pub const SELF: Id = 0;
/// The type parameter `Self` of a trait. An `extend` can use it, too.
pub const SELF_TYPE: Id = 1;

impl Shape {
    /// The field of a struct with what the others don't know in JSON.
    pub fn rest(&self) -> Option<usize> {
        match self {
            Self::Struct(fields) => {
                (fields.iter()).position(|field| matches!(field.ty, Type::Named(REST, _)))
            }
            _ => None,
        }
    }
}

/// A `Result`.
pub fn result(ok: Type, error: Type) -> Type {
    Type::Named(RESULT, vec![ok, error])
}
