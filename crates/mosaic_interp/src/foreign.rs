//! Calls of functions in foreign libraries, with the checks of chapter 18 of the specification.
//!
//! The interpreter can't load libraries. The [`Platform`](crate::platform::Platform) runs the functions, most easily with a [`Table`] of
//! functions in Rust.

use std::collections::HashMap;
use std::fmt;

use mosaic_ir::{Dim, ExternId, FuncBody, FuncId, IntTy, Program, Ty, TyId, print};

use crate::intrinsics::Wait;
use crate::platform::{Answer, Request};
use crate::value::{Callee, Handle};
use crate::{Closure, Code, Cx, Fields, Trap, Value};

/// A function of the host in the place of a foreign one. It gets the arguments, and gives the result with the `out` parameters: a tuple if
/// there is more than one part. A stop with [`Code::ExternFailed`] is what an exception is for other languages.
pub type Function = Box<dyn FnMut(&[Value]) -> Result<Value, Trap>>;

/// Functions of the host that stand in for foreign ones.
#[derive(Default)]
pub struct Table {
    functions: HashMap<(String, String), Function>,
}

impl Table {
    /// Makes a function known. `source` is what stands after the language in the `extern` block, and `name` the name in Mosaic.
    pub fn insert(
        &mut self,
        source: &str,
        name: &str,
        function: impl FnMut(&[Value]) -> Result<Value, Trap> + 'static,
    ) {
        self.functions
            .insert((source.to_owned(), name.to_owned()), Box::new(function));
    }

    /// Calls a function, or gives the stop with this code when the table doesn't have it.
    pub fn call(&mut self, missing: Code, name: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        match self
            .functions
            .get_mut(&(name.source.clone(), name.name.to_owned()))
        {
            Some(function) => function(arguments),
            None => Err(name.missing(missing)),
        }
    }
}

impl fmt::Debug for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names: Vec<_> = self.functions.keys().collect();
        names.sort();
        f.debug_list().entries(names).finish()
    }
}

/// Which foreign function.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Name {
    /// `c`, `js`, `rust`, …
    pub lang: &'static str,
    /// What stands after the language in the `extern` block.
    pub source: String,
    /// Its name in Mosaic.
    pub name: &'static str,
    /// Its name in the library.
    pub foreign: String,
}

impl Name {
    /// The name of a function in a program.
    pub fn new(program: &Program, library: ExternId, function: u32) -> Self {
        let library = &program.externs[library];
        let function = &library.funcs[function as usize];
        let name = program.funcs[function.func].name.as_str();
        Self {
            lang: library.lang.as_str(),
            source: library.source.clone(),
            name,
            foreign: function.foreign.clone().unwrap_or_else(|| name.to_owned()),
        }
    }

    /// The stop of a program that calls this function when nobody provides it.
    pub fn missing(&self, code: Code) -> Trap {
        let lang = match self.lang {
            "c" => "C",
            "rust" => "Rust",
            "js" => "JavaScript",
            "swift" => "Swift",
            "kotlin" => "Kotlin",
            "wasm" => "WebAssembly",
            other => other,
        };
        let (name, source) = (self.name, &self.source);
        Trap::new(
            code,
            format!(
                "`{name}` is a {lang} function of {source:?}, which can't run here. Build the program to use it, or replace what calls it"
            ),
        )
    }
}

fn place(program: &Program, func: FuncId) -> (ExternId, u32) {
    match program.funcs[func].body {
        FuncBody::Extern(library, function) => (library, function),
        _ => panic!("a function that isn't foreign"),
    }
}

/// Calls a foreign function that isn't `async`.
pub(crate) fn call(cx: &mut Cx<'_>, func: FuncId, args: &[Value]) -> Result<Value, Trap> {
    let (library, function) = check_arguments(cx, func, args)?;
    let result = cx.runtime.foreign(library, function, args);
    finish(cx, func, args, result)
}

/// Starts a foreign function that is `async`.
pub(crate) fn start(cx: &mut Cx<'_>, func: FuncId, args: &[Value]) -> Result<Wait, Trap> {
    let (library, function) = check_arguments(cx, func, args)?;
    let function = Name::new(cx.program(), library, function);
    let request = Request::Foreign {
        function,
        arguments: args.to_vec(),
    };
    Ok(Wait::Operation(request, |cx, answer| match answer {
        Answer::Foreign(result) => {
            let func = cx.func;
            finish(cx, func, &[], result)
        }
        other => panic!("the platform gave {other:?} for a foreign function"),
    }))
}

fn check_arguments(cx: &Cx<'_>, func: FuncId, args: &[Value]) -> Result<(ExternId, u32), Trap> {
    let program = cx.program();
    let (library, function) = place(program, func);
    let is_c = program.externs[library].lang.as_str() == "c";
    for arg in args {
        check_argument(arg, is_c)?;
    }
    Ok((library, function))
}

fn check_argument(arg: &Value, is_c: bool) -> Result<(), Trap> {
    let all = |parts: &[Value]| parts.iter().try_for_each(|part| check_argument(part, is_c));
    match arg {
        Value::Handle(handle) => match &**handle {
            Handle::Extern { open, .. } if !open.get() => Err(Trap::new(
                Code::ExternClosed,
                "a closed handle was given to a foreign function",
            )),
            _ => Ok(()),
        },
        Value::Str(text) if is_c && text.contains('\0') => Err(Trap::new(
            Code::ExternArgument,
            "a text with the character U+0000 can't be given to C",
        )),
        Value::Struct(parts) | Value::Enum(_, parts) => all(parts),
        Value::List(list) => list.as_values().map_or(Ok(()), all),
        Value::Some(inner) => check_argument(inner, is_c),
        _ => Ok(()),
    }
}

fn finish(
    cx: &mut Cx<'_>,
    func: FuncId,
    args: &[Value],
    result: Result<Value, Trap>,
) -> Result<Value, Trap> {
    let ty = cx.program().funcs[func].ret;
    match result {
        Ok(value) => {
            if !admits(cx, ty, &value)? {
                let program = cx.program();
                let name = program.funcs[func].name.as_str();
                let ty = print::ty(program, ty);
                return Err(Trap::new(
                    Code::ExternResult,
                    format!("the foreign function `{name}` gave {value:?}, which isn't a `{ty}`"),
                ));
            }
            // A handle is closed by the function after `close:`.
            if let [Value::Handle(handle)] = args
                && let Handle::Extern { open, .. } = &**handle
                && cx
                    .program()
                    .opaques
                    .iter()
                    .any(|opaque| opaque.close == Some(func))
            {
                open.set(false);
            }
            Ok(value)
        }
        Err(trap) if trap.code() == Code::ExternFailed && gives_errors(cx.program(), ty) => {
            Ok(Value::error(trap.message().into()))
        }
        Err(trap) => Err(trap),
    }
}

/// Whether a type is a `Result<T, string>`.
fn gives_errors(program: &Program, ty: TyId) -> bool {
    let Ty::Enum(id, _) = program.types.get(ty) else {
        return false;
    };
    let is_result = program
        .lang
        .enums
        .iter()
        .any(|(name, known)| known == id && name.as_str().starts_with("Result"))
        || program.enums[*id].name.as_str().starts_with("Result<");
    is_result
        && matches!(&*program.enums[*id].cases, [_, error]
            if matches!(&*error.payload, [(_, ty)] if matches!(program.types.get(*ty), Ty::Str)))
}

/// Whether something from outside is a value of a type. Runs the conditions of refinement types.
pub fn admits(cx: &mut Cx<'_>, ty: TyId, value: &Value) -> Result<bool, Trap> {
    let all = |cx: &mut Cx<'_>, types: &[TyId], values: &[Value]| -> Result<bool, Trap> {
        if types.len() != values.len() {
            return Ok(false);
        }
        for (ty, value) in types.iter().zip(values) {
            if !admits(cx, *ty, value)? {
                return Ok(false);
            }
        }
        Ok(true)
    };
    Ok(match (cx.ty(ty).clone(), value) {
        (Ty::Void, Value::Void)
        | (Ty::Bool, Value::Bool(_))
        | (Ty::Char, Value::Char(_))
        | (Ty::Str, Value::Str(_))
        | (Ty::Color, Value::Color(_))
        | (Ty::Dim(Dim::Bytes), Value::Int(_))
        | (Ty::Int(IntTy::U64), Value::UInt64(_)) => true,
        (Ty::Dim(Dim::Bytes) | Ty::Int(IntTy::U64), _) => false,
        (Ty::Int(ty), Value::Int(value)) => {
            let (least, greatest) = ty.range();
            (least..=greatest).contains(&i128::from(*value))
        }
        (Ty::Float | Ty::Dim(_), Value::Float(_)) => true,
        (Ty::Float32, Value::Float(value)) => value.is_nan() || f64::from(*value as f32) == *value,
        (Ty::Optional(_), Value::None) => true,
        (Ty::Optional(inner), Value::Some(value)) => admits(cx, inner, value)?,
        (Ty::Optional(inner), value) => admits(cx, inner, value)?,
        (Ty::Opaque(_), Value::Handle(handle)) => matches!(&**handle, Handle::Extern { .. }),
        // One from the world of the prover, which gives the cells of services like this.
        (Ty::Opaque(id), Value::Image(_)) => cx.program().opaques[id].name.as_str() == "image",
        (Ty::Tuple(types), Value::Struct(parts)) => all(cx, &types, parts)?,
        (Ty::Struct(id, _), Value::Struct(parts)) => {
            let types: Vec<TyId> = cx.program().structs[id]
                .fields
                .iter()
                .map(|field| field.ty)
                .collect();
            all(cx, &types, parts)?
        }
        (Ty::Enum(id, _), Value::Enum(case, payload)) => {
            let case = cx.program().enums[id].cases.get(*case as usize);
            let types = case.map(|case| case.payload.iter().map(|(_, ty)| *ty).collect::<Vec<_>>());
            match types {
                Some(types) => all(cx, &types, payload)?,
                None => false,
            }
        }
        (Ty::List(item), Value::List(list)) => {
            if list.is_empty() {
                true
            } else if list.as_bytes().is_some() {
                matches!(cx.ty(item), Ty::Int(IntTy::U8))
            } else {
                for value in list.iter() {
                    if !admits(cx, item, &value)? {
                        return Ok(false);
                    }
                }
                true
            }
        }
        (Ty::Set(item), Value::Set(set)) => {
            for value in set.iter() {
                if !admits(cx, item, value)? {
                    return Ok(false);
                }
            }
            true
        }
        (Ty::Map(key, item), Value::Map(map)) => {
            for (name, value) in map.iter() {
                if !admits(cx, key, name)? || !admits(cx, item, value)? {
                    return Ok(false);
                }
            }
            true
        }
        (Ty::Func { .. }, Value::Func(_)) => true,
        (Ty::Refined(id), value) => {
            let refined = &cx.program().refined[id];
            let (base, condition) = (refined.base, refined.condition);
            admits(cx, base, value)? && holds(cx, condition, value)?
        }
        _ => false,
    })
}

/// Whether the condition of a refinement type holds for a value of its base. It doesn't if it stops.
pub(crate) fn holds(cx: &mut Cx<'_>, condition: FuncId, value: &Value) -> Result<bool, Trap> {
    let condition = Closure {
        callee: Callee::Func(condition),
        captures: Fields::default(),
        scope: None,
    };
    match cx.call(&condition, &mut [value.clone()]) {
        Ok(value) => Ok(value.as_bool()),
        Err(trap) if matches!(trap.code(), Code::Interrupted | Code::Unsupported) => Err(trap),
        Err(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests;
