//! Functions in JavaScript that wasn't generated, by chapter 18 of the specification: values are made for the call, and what comes back is checked
//! and copied.
//!
//! Each foreign function that is used gets a function at the top of the script, which `runtime/src/extern.js` does most of the work for.

use std::collections::HashSet;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{
    CompId, Dim, ExternId, FuncBody, FuncId, IntTy, OpaqueId, Program, Ty, TyId, TypeTable, print,
};

use super::make::new;
use super::{Gen, Helper};
use crate::js::tree::{Binary, Prop, StmtKind as Js};
use crate::js::walk::{VisitMut, write};
use crate::js::{self, Name, Stmt, Var, read};

fn nowhere() -> Span {
    Span::default()
}

fn call(f: js::Expr, args: Vec<js::Expr>) -> js::Expr {
    js::Expr::call(f, args, nowhere())
}

/// A property of an object that others see.
fn foreign_name(name: &str) -> Name {
    Name {
        text: Symbol::new(name),
        ours: false,
    }
}

/// The handles that can be closed, and those that need others, because the calls that give them are given some. All others are just the foreign value.
pub(super) fn held(program: &Program) -> HashSet<OpaqueId> {
    let opaques = program.opaques.iter_enumerated();
    let mut held: HashSet<OpaqueId> = (opaques.filter(|(_, of)| of.close.is_some()))
        .map(|(id, _)| id)
        .collect();
    let mut count = 0;
    while count < held.len() {
        count = held.len();
        let libraries = program.externs.iter().filter(|of| of.lang == "js");
        for func in libraries.flat_map(|of| &of.funcs) {
            let func = &program.funcs[func.func];
            let mut given = func.locals.iter().take(func.params as usize);
            if given.any(|param| !handles_of(program, param.ty).is_disjoint(&held)) {
                held.extend(handles_of(program, func.ret));
            }
        }
    }
    held
}

/// The types of the handles that values of a type can have in them.
fn handles_of(program: &Program, ty: TyId) -> HashSet<OpaqueId> {
    let (mut found, mut seen, mut todo) = (HashSet::new(), HashSet::new(), vec![ty]);
    while let Some(ty) = todo.pop() {
        if !seen.insert(ty) {
            continue;
        }
        match program.types.get(ty) {
            Ty::Opaque(id) => _ = found.insert(*id),
            Ty::Optional(of) | Ty::List(of) | Ty::Map(_, of) => todo.push(*of),
            Ty::Tuple(parts) => todo.extend(parts.iter().copied()),
            Ty::Struct(id, _) => todo.extend(program.structs[*id].fields.iter().map(|it| it.ty)),
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                todo.extend(cases.flat_map(|case| case.payload.iter().map(|part| part.1)));
            }
            _ => {}
        }
    }
    found
}

impl<'p> Gen<'p> {
    /// The function at the top of the script for a foreign one.
    pub(super) fn foreign_function(&mut self, id: FuncId) -> js::Func {
        let program = self.program;
        let func = &program.funcs[id];
        let FuncBody::Extern(library, i) = func.body else {
            unreachable!("a foreign function");
        };
        let of = &program.externs[library];
        let params: Vec<Var> = (func.locals.iter().take(func.params as usize))
            .map(|local| self.var(local.name.as_str()))
            .collect();
        let name = js::Expr::str(func.name.as_str());
        if of.lang.as_str() != "js" {
            let lang = match of.lang.as_str() {
                "c" => "C",
                "rust" => "Rust",
                "swift" => "Swift",
                "kotlin" => "Kotlin",
                "wasm" => "WebAssembly",
                other => other,
            };
            let message = format!(
                "`{}` is a {lang} function of {:?}, which can't run on the web",
                func.name, of.source
            );
            let args = vec![js::Expr::str("extern.failed"), js::Expr::str(&message)];
            let stop = self.call("stop", args, nowhere());
            return js::Func::giving(params, stop);
        }
        let callee = self.foreign_callee(library, i, func.span);
        let (inner, is_fallible) = match self.result_of(func.ret) {
            Some(inner) => (inner, true),
            None => (func.ret, false),
        };
        let is_closing = program
            .opaques
            .iter()
            .any(|opaque| opaque.close == Some(id));
        let lend = self.var("lend");
        let mut lends = false;
        let args: Vec<_> = (params.iter().zip(&func.locals))
            .map(|(var, local)| {
                if is_closing {
                    return self.call("endHandle", vec![(*var).into()], nowhere());
                }
                // `(() -> void)?` is a function too.
                let of = match self.types.get(local.ty) {
                    Ty::Optional(of) => self.types.get(*of),
                    ty => ty,
                };
                lends |= matches!(of, Ty::Func { .. });
                self.give(
                    js::Expr::from(*var),
                    local.ty,
                    Some((func.name.as_str(), lend)),
                )
            })
            .collect();
        let is_optional =
            |local: &mosaic_ir::Local| matches!(self.types.get(local.ty), Ty::Optional(_));
        let args = if func
            .locals
            .iter()
            .take(params.len())
            .next_back()
            .is_some_and(is_optional)
        {
            vec![js::Expr::Spread(Box::new(self.call(
                "withoutLastNone",
                args,
                nowhere(),
            )))]
        } else {
            args
        };
        // An expression of the program gives a function, for constants too.
        let linked = &of.funcs[i as usize];
        let run = if linked.is_const && linked.foreign.is_none() {
            callee
        } else {
            call(callee, args)
        };
        let run = js::Func::giving(if lends { vec![lend] } else { Vec::new() }, run).into();
        let ty = js::Expr::str(&print::ty(program, inner));
        let mut args = vec![name, ty, run];
        let is_ignored = matches!(self.types.get(inner), Ty::Void | Ty::Never);
        if is_ignored && is_fallible {
            args.push(js::Expr::Undefined);
        } else if !is_ignored {
            let mut take = self.taker(inner);
            let mut needed = Vec::new();
            if !is_closing && self.has_handles(inner) {
                for (var, local) in params.iter().zip(&func.locals) {
                    needed.extend(self.handles_in((*var).into(), local.ty));
                }
            }
            if !needed.is_empty() {
                take = self.call("needing", vec![js::Expr::Array(needed), take], nowhere());
            }
            args.push(take);
        }
        if is_fallible {
            args.push(js::Expr::Bool(true));
        }
        let runtime = if func.is_async {
            "foreignLater"
        } else {
            "foreign"
        };
        let mut result = self.call(runtime, args, nowhere());
        if func.is_async && self.options.entry == crate::Entry::Tests {
            result = self.call("counted", vec![result], nowhere());
        }
        js::Func::giving(params, result)
    }

    /// `T` of `Result<T, string>`.
    fn result_of(&self, ty: TyId) -> Option<TyId> {
        let Ty::Enum(id, _) = self.types.get(ty) else {
            return None;
        };
        let of = &self.program.enums[*id];
        let is_result = of.name.as_str().starts_with("Result<")
            || (self.program.lang.enums.iter())
                .any(|(name, known)| known == id && name.as_str().starts_with("Result"));
        match &*of.cases {
            [ok, error] if is_result => match &*error.payload {
                [(_, ty)] if *self.types.get(*ty) == Ty::Str => {
                    Some(ok.payload.first().map_or(TypeTable::VOID, |(_, ty)| *ty))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The exports of a package or file.
    fn package(&mut self, source: &str) -> Var {
        let source = Symbol::new(source);
        if let Some(var) = self.packages.get(&source) {
            return *var;
        }
        let var = self.var("package");
        self.packages.insert(source, var);
        self.script.imports.push((var, source));
        var
    }

    /// The class of a platform view.
    pub(super) fn foreign_class(&mut self, text: &str) -> js::Expr {
        let (source, name) = class_of(text);
        let name = name.unwrap_or("default");
        js::Expr::from(self.package(source)).named(foreign_name(name))
    }

    /// `d => { const p = {}; if (d & 1) p.center = …; return p }`: the properties of a platform view that the bits in `d` stand for, as others see them.
    pub(super) fn given_properties(&mut self, comp: CompId) -> js::Expr {
        let program = self.program;
        let [d, p] = ["d", "p"].map(|name| self.var(name));
        let mut body = vec![Stmt::constant(p, js::Expr::Object(Vec::new()))];
        for prop in &program.comps[comp].props {
            let cell = &program.comps[comp].cells[prop.cell];
            let bits = self.body.cells.bits(prop.cell).map_or(0, |(_, bits)| bits);
            let test = if bits == 0 {
                js::Expr::binary(Binary::Lt, d.into(), js::Expr::int(0))
            } else {
                js::Expr::binary(Binary::BitAnd, d.into(), js::Expr::int(bits.into()))
            };
            let value = self.give(self.body.cells.read(prop.cell), cell.ty, None);
            let place = js::Expr::from(p).named(foreign_name(cell.name.as_str()));
            let set = Stmt::expr(js::Expr::assign(place, value));
            body.push(Stmt::new(Js::If(test, vec![set], Vec::new())));
        }
        body.push(Stmt::new(Js::Return(Some(p.into()))));
        js::Func::arrow(vec![d], body).into()
    }

    /// `{ move: (center) => emit(o, move, admit(…)) }`: what a platform view can send.
    pub(super) fn foreign_events(&mut self, comp: CompId) -> js::Expr {
        let of = &self.program.comps[comp];
        let mut props = Vec::with_capacity(of.events.len());
        for (i, event) in of.events.iter().enumerate() {
            let name = format!("{}.{}", of.name, event.name);
            let mut params = Vec::with_capacity(event.params.len());
            let mut values = Vec::with_capacity(event.params.len());
            for (param, ty) in &event.params {
                let var = self.var(param.as_str());
                let ty_name = js::Expr::str(&print::ty(self.program, *ty));
                let args = vec![js::Expr::str(&name), ty_name, var.into(), self.taker(*ty)];
                params.push(var);
                values.push(self.call("admit", args, event.span));
            }
            let sent = self.emit(i as u32, values);
            let f = js::Func::giving(params, sent);
            props.push(Prop::Named(foreign_name(event.name.as_str()), f.into()));
        }
        js::Expr::Object(props)
    }

    /// What is called: an export of the package, or an expression in which all exports are known.
    fn foreign_callee(&mut self, library: ExternId, i: u32, at: Span) -> js::Expr {
        let program = self.program;
        let of = &program.externs[library];
        let package = self.package(&of.source);
        let func = &of.funcs[i as usize];
        let Some(text) = &func.foreign else {
            let name = program.funcs[func.func].name.as_str();
            return js::Expr::from(package).named(foreign_name(super::short_name(name)));
        };
        match read::expression(text, &mut self.script.vars) {
            Ok(mut callee) => {
                Exports(package).expr(&mut callee);
                callee
            }
            Err((_, problem)) => {
                self.at = at;
                self.missing(&format!("the JavaScript `{text}`: {problem}"))
            }
        }
    }

    /// A value of the program for others. `value` can stand in several places. `lend` is for functions, which are given to a foreign one.
    fn give(&mut self, value: js::Expr, ty: TyId, lend: Option<(&str, Var)>) -> js::Expr {
        let method = js::Expr::method;
        match self.types.get(ty) {
            Ty::Char => self.text_of(value, ty, false),
            Ty::Dim(Dim::Bytes) => call(js::Expr::global("Number"), vec![value]),
            Ty::Optional(inner) => {
                let inside = self.inside(value.clone(), ty);
                let given = self.give(inside, *inner, lend);
                if given == value {
                    return value;
                }
                let is_none = js::Expr::binary(Binary::Eq, value, js::Expr::Undefined);
                js::Expr::cond(is_none, js::Expr::Undefined, given)
            }
            Ty::List(item) if *self.types.get(*item) == Ty::Int(IntTy::U8) => {
                new("Uint8Array", vec![value])
            }
            Ty::List(item) => match self.giver(*item) {
                Some(give) => method(value, "map", vec![give]),
                None => method(value, "slice", Vec::new()),
            },
            Ty::Set(item) => {
                let items = if self.types.is_simple_key(*item) {
                    value
                } else {
                    method(value, "values", Vec::new())
                };
                let items = match self.giver(*item) {
                    Some(give) => {
                        let array = js::Expr::global("Array");
                        method(array, "from", vec![items, give])
                    }
                    None => items,
                };
                new("Set", vec![items])
            }
            Ty::Map(key, item) => {
                let entries = if self.types.is_simple_key(*key) {
                    value
                } else {
                    method(value, "values", Vec::new())
                };
                if self.giver(*key).is_none() && self.giver(*item).is_none() {
                    return new("Map", vec![entries]);
                }
                let entry = self.var("entry");
                let [k, v] = [0, 1].map(|i| js::Expr::from(entry).index(js::Expr::int(i)));
                let pair =
                    js::Expr::Array(vec![self.give(k, *key, None), self.give(v, *item, None)]);
                let give = js::Func::giving(vec![entry], pair).into();
                let array = js::Expr::global("Array");
                new("Map", vec![method(array, "from", vec![entries, give])])
            }
            Ty::Tuple(parts) => {
                let parts = (parts.iter().enumerate())
                    .map(|(i, part)| {
                        let value = value.clone().index(js::Expr::int(i as i64));
                        self.give(value, *part, None)
                    })
                    .collect();
                js::Expr::Array(parts)
            }
            Ty::Struct(..) => call(self.helper(Helper::Give, ty).into(), vec![value]),
            Ty::Enum(id, _) if self.types.is_plain(*id) => self.case_names(ty).index(value),
            Ty::Opaque(id) if self.facts.held.contains(id) => {
                self.call("giveHandle", vec![value], nowhere())
            }
            Ty::Func { params, ret, .. } => {
                let Some((name, lend)) = lend else {
                    return self.missing("a function inside of a value for a foreign function");
                };
                let vars: Vec<Var> = params.iter().map(|_| self.var("x")).collect();
                let mut args = Vec::with_capacity(vars.len());
                for (var, ty) in vars.iter().zip(params) {
                    let take = self.taker(*ty);
                    let text = js::Expr::str(&print::ty(self.program, *ty));
                    let admit = vec![js::Expr::str(name), text, (*var).into(), take];
                    args.push(self.call("admit", admit, nowhere()));
                }
                let result = call(value, args);
                let is_void = matches!(self.types.get(*ret), Ty::Void | Ty::Never);
                let result = match self.giver(*ret) {
                    Some(give) if !is_void => call(give, vec![result]),
                    _ => result,
                };
                let mut args = vec![js::Func::giving(vars, result).into()];
                if !is_void {
                    args.push(js::Expr::Bool(true));
                }
                call(lend.into(), args)
            }
            Ty::Enum(..) | Ty::View | Ty::Service(..) => {
                let what = print::ty(self.program, ty);
                self.missing(&format!("a `{what}` for a foreign function"))
            }
            _ => value,
        }
    }

    fn has_handles(&self, ty: TyId) -> bool {
        let held = &self.facts.held;
        !held.is_empty() && !handles_of(self.program, ty).is_disjoint(held)
    }

    /// The parts of a list with every handle in a value, which can stand in several places.
    fn handles_in(&mut self, value: js::Expr, ty: TyId) -> Vec<js::Expr> {
        if !self.has_handles(ty) {
            return Vec::new();
        }
        let method = js::Expr::method;
        let all = match self.types.get(ty) {
            Ty::Opaque(_) => return vec![value],
            Ty::Optional(inner) => {
                let inside = self.inside(value.clone(), ty);
                let there = js::Expr::Array(self.handles_in(inside, *inner));
                let is_none = js::Expr::binary(Binary::Eq, value, js::Expr::Undefined);
                js::Expr::cond(is_none, js::Expr::Array(Vec::new()), there)
            }
            Ty::List(item) => {
                let x = self.var("x");
                let inside = js::Expr::Array(self.handles_in(x.into(), *item));
                let each = js::Func::giving(vec![x], inside).into();
                method(value, "flatMap", vec![each])
            }
            // Keys can't have any, because handles have no `==`.
            Ty::Map(key, item) => {
                let is_simple = self.types.is_simple_key(*key);
                let values = method(value, "values", Vec::new());
                let x = self.var("x");
                let of = if is_simple {
                    x.into()
                } else {
                    js::Expr::from(x).index(js::Expr::int(1))
                };
                let inside = js::Expr::Array(self.handles_in(of, *item));
                let each = js::Func::giving(vec![x], inside).into();
                let lists = method(js::Expr::global("Array"), "from", vec![values, each]);
                method(lists, "flat", Vec::new())
            }
            Ty::Tuple(parts) => {
                let parts = parts.iter().enumerate();
                return parts
                    .flat_map(|(i, part)| {
                        let value = value.clone().index(js::Expr::int(i as i64));
                        self.handles_in(value, *part)
                    })
                    .collect();
            }
            Ty::Struct(..) => call(self.helper(Helper::Handles, ty).into(), vec![value]),
            _ => return Vec::new(),
        };
        vec![js::Expr::Spread(Box::new(all))]
    }

    /// `x => …`, which gives a list of the handles in a struct.
    pub(super) fn struct_handles(&mut self, ty: TyId) -> js::Func {
        let x = self.var("x");
        let Ty::Struct(id, _) = self.types.get(ty) else {
            unreachable!("a struct");
        };
        let mut all = Vec::new();
        for (i, field) in self.program.structs[*id].fields.iter().enumerate() {
            let value = self.part(x.into(), ty, i as u32);
            all.extend(self.handles_in(value, field.ty));
        }
        js::Func::giving(vec![x], js::Expr::Array(all))
    }

    /// The function `x => …` for [`Self::give`], or `None` if values stay what they are.
    fn giver(&mut self, ty: TyId) -> Option<js::Expr> {
        let x = self.var("x");
        let given = self.give(x.into(), ty, None);
        (given != js::Expr::Var(x)).then(|| js::Func::giving(vec![x], given).into())
    }

    /// `x => …`, which gives the object that others get for a struct.
    pub(super) fn struct_giver(&mut self, ty: TyId) -> js::Func {
        let x = self.var("x");
        let Ty::Struct(id, _) = self.types.get(ty) else {
            unreachable!("a struct");
        };
        let fields = &self.program.structs[*id].fields;
        let has_none = (fields.iter()).any(|it| matches!(self.types.get(it.ty), Ty::Optional(_)));
        let props = (fields.iter().enumerate())
            .map(|(i, field)| {
                let value = self.part(x.into(), ty, i as u32);
                let value = self.give(value, field.ty, None);
                Prop::Named(foreign_name(field.name.as_str()), value)
            })
            .collect();
        let object = js::Expr::Object(props);
        let object = if has_none {
            self.call("withoutNone", vec![object], nowhere())
        } else {
            object
        };
        js::Func::giving(vec![x], object)
    }

    /// `v => …`, which makes a value of the program from a foreign one, or refuses it.
    fn taker(&mut self, ty: TyId) -> js::Expr {
        let v = self.var("v");
        let taken = self.take_foreign(v.into(), ty);
        // `v => take(v)`
        if let js::Expr::Call(call) = &taken
            && call.args.len() == 1
            && call.args[0] == js::Expr::Var(v)
        {
            return call.callee.clone();
        }
        js::Func::giving(vec![v], taken).into()
    }

    /// A value of the program from a foreign one, which can stand in several places.
    fn take_foreign(&mut self, v: js::Expr, ty: TyId) -> js::Expr {
        let int = |n: i128| js::Expr::int(n as i64);
        if let Ty::Refined(id) = self.program.types.get(ty) {
            let refined = &self.program.refined[*id];
            let value = self.take_foreign(v, refined.base);
            let test = self.func_var(refined.condition).into();
            return self.call("takeIf", vec![value, test], nowhere());
        }
        let of = self.types.get(ty);
        let is_bytes = matches!(of, Ty::List(item) if *self.types.get(*item) == Ty::Int(IntTy::U8));
        let mut simple = |name, more: Vec<js::Expr>| {
            let mut args = vec![v.clone()];
            args.extend(more);
            self.call(name, args, nowhere())
        };
        match of {
            Ty::Void | Ty::Never => js::Expr::Undefined,
            Ty::Bool => simple("takeBool", Vec::new()),
            Ty::Dim(Dim::Bytes) => {
                let most = int((1 << 53) - 1);
                let least = int(1 - (1 << 53));
                let size = simple("takeInt", vec![least, most]);
                call(js::Expr::global("BigInt"), vec![size])
            }
            Ty::Int(ty) if ty.bits() == 64 => {
                let (least, greatest) = ty.range();
                let limits = [least, greatest].map(super::intrinsics::big);
                simple("takeBig", limits.to_vec())
            }
            Ty::Int(ty) => {
                let (least, greatest) = ty.range();
                simple("takeInt", vec![int(least), int(greatest)])
            }
            Ty::Color => simple("takeInt", vec![int(0), int(0xffff_ffff)]),
            Ty::Float | Ty::Dim(_) => simple("takeNumber", Vec::new()),
            Ty::Float32 => simple("takeNarrow", Vec::new()),
            Ty::Str => simple("takeText", Vec::new()),
            Ty::Char => simple("takeChar", Vec::new()),
            Ty::Optional(inner) => {
                let is = |to| js::Expr::binary(Binary::Eq, v.clone(), to);
                let is_none =
                    js::Expr::binary(Binary::Or, is(js::Expr::Undefined), is(js::Expr::Null));
                let taken = self.take_foreign(v.clone(), *inner);
                let some = self.some(taken, ty);
                js::Expr::cond(is_none, js::Expr::Undefined, some)
            }
            Ty::List(_) if is_bytes => simple("takeBytes", Vec::new()),
            Ty::List(item) => {
                let take = self.taker(*item);
                self.call("takeList", vec![v, take], nowhere())
            }
            Ty::Set(item) => {
                let take = self.taker(*item);
                let items = self.call("takeSet", vec![v, take], nowhere());
                self.set_of(items, *item)
            }
            Ty::Map(key, item) => {
                let takes = vec![v, self.taker(*key), self.taker(*item)];
                let pairs = self.call("takeMap", takes, nowhere());
                if self.types.is_simple_key(*key) {
                    new("Map", vec![pairs])
                } else {
                    let key = self.key(*key);
                    self.call("mapFrom", vec![pairs, key], nowhere())
                }
            }
            Ty::Tuple(parts) => {
                let count = js::Expr::int(parts.len() as i64);
                let test = simple("takeTuple", vec![count]);
                let parts = (parts.iter().enumerate())
                    .map(|(i, part)| {
                        let v = v.clone().index(js::Expr::int(i as i64));
                        self.take_foreign(v, *part)
                    })
                    .collect();
                js::Expr::Seq(vec![test, js::Expr::Array(parts)])
            }
            Ty::Struct(..) => call(self.helper(Helper::Take, ty).into(), vec![v]),
            Ty::Enum(id, _) if self.types.is_plain(*id) => {
                let names = self.case_names(ty);
                self.call("takeCase", vec![v, names], nowhere())
            }
            Ty::Opaque(id) => self.take_handle(v, *id),
            Ty::Func { params, ret, .. } => self.take_function(v, params, *ret),
            _ => {
                let what = print::ty(self.program, ty);
                self.missing(&format!("a `{what}` from a foreign function"))
            }
        }
    }

    fn take_handle(&mut self, v: js::Expr, id: OpaqueId) -> js::Expr {
        if !self.facts.held.contains(&id) {
            return self.call("takeThing", vec![v], nowhere());
        }
        let Some(close) = self.program.opaques[id].close else {
            return self.call("takeHandle", vec![v], nowhere());
        };
        let FuncBody::Extern(library, i) = self.program.funcs[close].body else {
            unreachable!("`close:` names a function of the same block");
        };
        let close = self.foreign_callee(library, i, self.program.funcs[close].span);
        let v2 = self.var("v");
        let close = js::Func::giving(vec![v2], call(close, vec![v2.into()]));
        self.call("takeHandle", vec![v, close.into()], nowhere())
    }

    /// A foreign function as a value of the program.
    fn take_function(&mut self, v: js::Expr, params: &'p [TyId], ret: TyId) -> js::Expr {
        let vars: Vec<Var> = params.iter().map(|_| self.var("x")).collect();
        let mut args = Vec::with_capacity(vars.len());
        for (var, ty) in vars.iter().zip(params) {
            args.push(self.give((*var).into(), *ty, None));
        }
        let run = js::Func::giving(Vec::new(), call(v.clone(), args)).into();
        let mut parts = vec![
            js::Expr::str("a function value"),
            js::Expr::str(&print::ty(self.program, ret)),
            run,
        ];
        if !matches!(self.types.get(ret), Ty::Void | Ty::Never) {
            parts.push(self.taker(ret));
        }
        let run = self.call("foreign", parts, nowhere());
        let test = self.call("takeFunction", vec![v], nowhere());
        js::Expr::Seq(vec![test, js::Func::giving(vars, run).into()])
    }

    /// `v => …`, which makes a struct from an object with the same names.
    pub(super) fn struct_taker(&mut self, ty: TyId) -> js::Func {
        let v = self.var("v");
        let Ty::Struct(id, _) = self.types.get(ty) else {
            unreachable!("a struct");
        };
        let mut values = Vec::new();
        for field in &self.program.structs[*id].fields {
            let part = js::Expr::from(v).named(foreign_name(field.name.as_str()));
            // It could be a getter, which gives something else each time.
            let taker = self.taker(field.ty);
            values.push(call(taker, vec![part]));
        }
        let made = self.struct_of(ty, values);
        let test = self.call("takeObject", vec![v.into()], nowhere());
        let body = vec![Stmt::expr(test), Stmt::new(Js::Return(Some(made)))];
        js::Func::arrow(vec![v], body)
    }

    /// Whether the condition of a refinement type is true for a value from outside. It isn't if it stops.
    pub(super) fn meets(&mut self, condition: FuncId, value: js::Expr, at: Span) -> js::Expr {
        if self.can_stop(condition) {
            let test = self.func_var(condition).into();
            return self.call("holds", vec![test, value], at);
        }
        self.call_with(condition, vec![value], TypeTable::BOOL, at)
    }

    /// Whether running a function could stop the program.
    fn can_stop(&self, id: FuncId) -> bool {
        use mosaic_ir::{BinaryOp as B, ExprKind as E};
        let FuncBody::Expr(body) = &self.program.funcs[id].body else {
            return true;
        };
        let mut can_stop = false;
        mosaic_ir::visit::each_expr(body, &mut |e| {
            can_stop |= match &e.kind {
                E::Const(_)
                | E::Local(_)
                | E::Global(_)
                | E::And(..)
                | E::Or(..)
                | E::Is(..)
                | E::If(..)
                | E::Match(..)
                | E::Field(..)
                | E::Convert(..)
                | E::None
                | E::Some(_) => false,
                E::Block(stmts, _) => !stmts.is_empty(),
                E::Binary(B::Eq | B::Ne | B::Lt | B::Le | B::Gt | B::Ge, ..) => false,
                E::Binary(_, a, _) | E::Unary(_, a) => {
                    self.types.int(a.ty).is_some() && !self.facts.is_safe(e)
                }
                E::Call(id, ..) => match &self.program.funcs[*id].body {
                    FuncBody::Intrinsic(name) => mosaic_ir::intrinsics::info(name.as_str()).stops,
                    _ => self.can_stop(*id),
                },
                _ => true,
            };
        });
        can_stop
    }
}

/// Names in an expression that aren't declared there are exports of a package, or else of the browser.
struct Exports(Var);

impl VisitMut for Exports {
    fn expr(&mut self, e: &mut js::Expr) {
        if let js::Expr::Global(name) = e {
            let name = *name;
            *e = if name.as_str() == "module" {
                self.0.into()
            } else {
                let package = js::Expr::from(self.0);
                let is_there = js::Expr::binary(Binary::In, js::Expr::Str(name), package.clone());
                let found = package.named(foreign_name(name.as_str()));
                js::Expr::cond(is_there, found, js::Expr::Global(name))
            };
            return;
        }
        write::expr(self, e);
    }
}

/// The package or file of a platform view, and its class: `"package"` and `"./file.js"` have it as their default export, and
/// `"package.Name"` under this name.
pub fn class_of(text: &str) -> (&str, Option<&str>) {
    let is_class = |name: &str| name.starts_with(|c: char| c.is_ascii_uppercase());
    match text.rsplit_once('.') {
        Some((source, name)) if is_class(name) && !source.is_empty() => (source, Some(name)),
        _ => (text, None),
    }
}
