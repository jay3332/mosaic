use std::cell::Cell;
use std::rc::Rc;
use std::slice::from_ref;

use mosaic_base::{Span, Symbol};
use mosaic_ir::builder::Builder;
use mosaic_ir::{Extern, ExternFunc, Opaque};

use super::*;
use crate::context::Outside;
use crate::platform::{Memory, OperationId};
use crate::{List, Runtime};

/// A program with a C library and a JavaScript one, and a platform that knows some of the functions.
struct World {
    runtime: Runtime,
    funcs: HashMap<&'static str, FuncId>,
}

fn world() -> World {
    let mut b = Builder::new();
    let [int, string, void, byte] =
        [Ty::Int(IntTy::I32), Ty::Str, Ty::Void, Ty::Int(IntTy::U8)].map(|ty| b.ty(ty));
    let optional = b.optional(string);
    let bytes = b.list(byte);
    let file = b.program.opaques.push(Opaque {
        name: Symbol::new("File"),
        foreign: Some("file_t".into()),
        close: None,
        cancel: None,
    });
    let file_ty = b.ty(Ty::Opaque(file));
    let result = b.enumeration(
        "Result<string, string>",
        &[],
        &[("ok", &[string]), ("error", &[string])],
    );
    let result = b.enum_ty(result);
    let point = b.strukt("Point", &[], &[("x", int), ("y", int)]);
    let point = b.struct_ty(point);

    let mut funcs = HashMap::new();
    let mut library = |lang: &str, source: &str, all: &[(&'static str, &[TyId], TyId)]| {
        let id = ExternId(b.program.externs.len() as u32);
        let mut listed = Vec::new();
        for (i, (name, params, ret)) in all.iter().enumerate() {
            let params: Vec<_> = params.iter().map(|ty| ("x", *ty)).collect();
            let func = b.declare(name, &params, *ret);
            b.program.funcs[func].body = FuncBody::Extern(id, i as u32);
            listed.push(ExternFunc {
                func,
                foreign: (*name == "size").then(|| "get_size".into()),
                outs: Vec::new(),
                memory: Vec::new(),
                keeps: Vec::new(),
                is_const: false,
            });
            funcs.insert(*name, func);
        }
        b.program.externs.push(Extern {
            lang: Symbol::new(lang),
            source: source.into(),
            options: Vec::new(),
            funcs: listed,
            span: Span::default(),
        });
    };
    library(
        "c",
        "files.h",
        &[
            ("open", &[string], file_ty),
            ("close", &[file_ty], void),
            ("size", &[file_ty], int),
            ("read", &[file_ty, optional], result),
            ("place", &[point, bytes], point),
        ],
    );
    library(
        "js",
        "lib",
        &[("echo", &[string], string), ("missing", &[], void)],
    );
    b.program.opaques[file].close = Some(funcs["close"]);

    let mut memory = Memory::default();
    let table = &mut memory.foreign;
    table.insert("files.h", "open", |_| {
        Ok(Value::Handle(Rc::new(Handle::Extern {
            raw: 7,
            open: Cell::new(true),
        })))
    });
    table.insert("files.h", "close", |_| Ok(Value::Void));
    table.insert("files.h", "size", |_| Ok(Value::Int(1 << 40)));
    table.insert("files.h", "read", |args| match &args[1] {
        Value::None => Err(Trap::new(Code::ExternFailed, "no name")),
        name => Ok(Value::ok(name.clone())),
    });
    table.insert("files.h", "place", |args| Ok(args[0].clone()));
    table.insert("lib", "echo", |args| match args[0].as_str().as_str() {
        "fail" => Err(Trap::new(Code::ExternFailed, "thrown")),
        _ => Ok(args[0].clone()),
    });
    World {
        runtime: Runtime::bare(b.finish(), memory),
        funcs,
    }
}

impl World {
    fn cx<R>(&mut self, func: &str, f: impl FnOnce(&mut Cx<'_>, FuncId) -> R) -> R {
        let func = self.funcs[func];
        let runtime = &mut self.runtime;
        f(
            &mut Cx {
                runtime,
                outside: Outside::Nothing,
                scope: None,
                func,
                span: Span::default(),
            },
            func,
        )
    }

    fn call(&mut self, func: &str, args: &[Value]) -> Result<Value, (Code, String)> {
        let result = self.cx(func, |cx, func| call(cx, func, args));
        result.map_err(|trap| (trap.code(), trap.message().to_owned()))
    }

    fn stop(&mut self, func: &str, args: &[Value]) -> Code {
        self.call(func, args).unwrap_err().0
    }
}

#[test]
fn values_go_through() {
    let mut world = world();
    assert_eq!(world.call("echo", &["a\0b".into()]), Ok("a\0b".into()));
    let point = Value::structure([Value::Int(1), Value::Int(2)]);
    assert_eq!(
        world.call("place", &[point.clone(), Value::bytes(vec![0, 1])]),
        Ok(point)
    );
}

#[test]
fn closed_handles() {
    let mut world = world();
    let file = world.call("open", &["a".into()]).unwrap();
    assert_eq!(
        world.call("read", &[file.clone(), "a".into()]),
        Ok(Value::ok("a".into()))
    );
    assert_eq!(world.call("close", from_ref(&file)), Ok(Value::Void));
    assert_eq!(
        world.stop("read", &[file.clone(), "a".into()]),
        Code::ExternClosed
    );
    assert_eq!(world.stop("close", &[file]), Code::ExternClosed);
}

#[test]
fn texts_that_c_cant_have() {
    let mut world = world();
    assert_eq!(world.stop("open", &["a\0b".into()]), Code::ExternArgument);
    let file = world.call("open", &["a".into()]).unwrap();
    assert_eq!(
        world.stop("read", &[file, "\0".into()]),
        Code::ExternArgument
    );
}

#[test]
fn failures_are_errors_if_the_type_has_them() {
    let mut world = world();
    let file = world.call("open", &["a".into()]).unwrap();
    assert_eq!(
        world.call("read", &[file, Value::None]),
        Ok(Value::error("no name".into()))
    );
    assert_eq!(world.stop("echo", &["fail".into()]), Code::ExternFailed);
}

#[test]
fn results_of_another_type() {
    let mut world = world();
    let file = world.call("open", &["a".into()]).unwrap();
    let message = "the foreign function `size` gave 1099511627776, which isn't a `int`";
    assert_eq!(
        world.call("size", &[file]),
        Err((Code::ExternResult, message.to_owned()))
    );
}

#[test]
fn functions_that_nobody_provides() {
    let (code, message) = world().call("missing", &[]).unwrap_err();
    assert_eq!(code, Code::TestOutside);
    assert!(
        message.starts_with("`missing` is a JavaScript function of \"lib\", which can't run here."),
        "{message}"
    );
}

#[test]
fn names() {
    let world = world();
    let name = |library, function| Name::new(world.runtime.program(), ExternId(library), function);
    let size = Name {
        lang: "c",
        source: "files.h".into(),
        name: "size",
        foreign: "get_size".into(),
    };
    assert_eq!(name(0, 2), size);
    assert_eq!(
        (name(1, 0).lang, name(1, 0).foreign),
        ("js", "echo".to_owned())
    );
}

#[test]
fn functions_that_take_time() {
    let mut world = world();
    let mut wait = |text: &str| {
        world.cx("echo", |cx, func| {
            let Wait::Operation(request, finish) = start(cx, func, &[text.into()])? else {
                unreachable!()
            };
            cx.platform().start(OperationId(3), request)?;
            let (_, answer) = cx.platform().finished().unwrap();
            finish(cx, answer)
        })
    };
    assert_eq!(wait("a"), Ok("a".into()));
    assert_eq!(wait("fail").unwrap_err().code(), Code::ExternFailed);
}

#[test]
fn what_belongs_to_a_type() {
    let mut b = Builder::new();
    let int = |ty| Ty::Int(ty);
    let types = [
        int(IntTy::I8),
        int(IntTy::U8),
        int(IntTy::U64),
        Ty::Float32,
        Ty::Float,
        Ty::Char,
        Ty::Dim(Dim::Bytes),
        Ty::Str,
    ];
    let [i8, u8, u64, f32, float, char, size, string] = types.map(|ty| b.ty(ty));
    let [bytes, small, optional, deep] =
        [b.list(u8), b.list(i8), b.optional(i8), b.optional(string)];
    let deep = b.optional(deep);
    let tuple = b.tuple(&[i8, string]);
    let suit = b.enumeration("Suit", &[], &[("hearts", &[]), ("other", &[string])]);
    let suit = b.enum_ty(suit);
    let map = b.ty(Ty::Map(string, i8));
    let set = b.ty(Ty::Set(i8));
    let void = b.ty(Ty::Void);
    let func = b.func("main", &[], void, |_| mosaic_ir::builder::steps(Vec::new()));
    let mut runtime = Runtime::bare(b.finish(), Memory::default());
    let mut cx = Cx {
        runtime: &mut runtime,
        outside: Outside::Nothing,
        scope: None,
        func,
        span: Span::default(),
    };
    let entry = |key: &str, value: i64| {
        let mut map = crate::Map::default();
        map.insert(key.into(), Value::Int(value));
        Value::from(map)
    };
    let list = |values: &[i64]| Value::list(values.iter().map(|v| Value::Int(*v)).collect());
    for (ty, value, belongs) in [
        (i8, Value::Int(-128), true),
        (i8, Value::Int(128), false),
        (i8, Value::Float(1.0), false),
        (u64, Value::UInt64(u64::MAX), true),
        (u64, Value::Int(1), false),
        (f32, Value::Float(0.5), true),
        (f32, Value::Float(0.1), false),
        (f32, Value::Float(f64::NAN), true),
        (float, Value::Float(0.1), true),
        (float, Value::Int(1), false),
        (char, 'a'.into(), true),
        (char, "a".into(), false),
        (size, Value::Int(5), true),
        (size, Value::Float(5.0), false),
        (void, Value::Void, true),
        (void, Value::None, false),
        (bytes, Value::bytes(vec![255]), true),
        (bytes, list(&[255]), true),
        (bytes, list(&[256]), false),
        (small, Value::from(List::from(vec![1_u8])), false),
        (small, list(&[127]), true),
        (small, list(&[]), true),
        (small, Value::bytes(Vec::new()), true),
        (small, list(&[1, 128]), false),
        (optional, Value::None, true),
        (optional, Value::Int(1), true),
        (optional, Value::Int(200), false),
        (deep, Value::some(Value::None), true),
        (deep, "a".into(), true),
        (tuple, Value::structure([Value::Int(1), "a".into()]), true),
        (tuple, Value::structure([Value::Int(1)]), false),
        (tuple, Value::structure(["a".into(), Value::Int(1)]), false),
        (suit, Value::Enum(0, Fields::default()), true),
        (suit, Value::Enum(1, vec!["a".into()].into()), true),
        (suit, Value::Enum(1, Fields::default()), false),
        (suit, Value::Enum(2, Fields::default()), false),
        (map, entry("a", 1), true),
        (map, entry("a", 1000), false),
        (
            set,
            [Value::Int(1)].into_iter().collect::<crate::Set>().into(),
            true,
        ),
        (
            set,
            [Value::Int(1000)]
                .into_iter()
                .collect::<crate::Set>()
                .into(),
            false,
        ),
    ] {
        assert_eq!(
            admits(&mut cx, ty, &value),
            Ok(belongs),
            "{value:?} as {}",
            print::ty(cx.program(), ty)
        );
    }
}
