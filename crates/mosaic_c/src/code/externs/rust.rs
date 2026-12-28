//! The Rust side of functions in Rust: a module for each library. The driver makes a crate of them, with `runtime/rust/border.rs`.

use std::collections::BTreeSet;
use std::fmt::Write;

use mosaic_ir::{ExternId, IntTy, LocalId, OpaqueId, StructId, Ty, TyId};

use super::Library;
use crate::context::Cx;
use crate::file::File;
use crate::types::layout::Repr;

/// How a type is written in Rust.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// What is taken from the block of arguments.
    Taken,
    /// The same with its lifetime, as a function gets it.
    Lent,
    /// Without lifetimes, in fields and as what a result has to be.
    Owned,
}

/// Words that a field needs `r#` for.
const WORDS: &[&str] = &[
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "do", "dyn",
    "else", "enum", "extern", "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop",
    "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return", "static",
    "struct", "trait", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where",
    "while", "yield",
];

impl Cx<'_> {
    fn rust_ty(&self, ty: TyId, form: Form) -> String {
        let base = self.layouts.base(ty);
        let life = if form == Form::Lent { "&'a " } else { "&" };
        match &self.layouts.get(base).repr {
            Repr::Bool | Repr::OptBool
                if !matches!(self.program.types.get(base), Ty::Optional(_)) =>
            {
                "bool".into()
            }
            Repr::Int(int) => match int {
                IntTy::I8 => "i8",
                IntTy::I16 => "i16",
                IntTy::I32 => "i32",
                IntTy::I64 => "i64",
                IntTy::U8 => "u8",
                IntTy::U16 => "u16",
                IntTy::U32 => "u32",
                IntTy::U64 => "u64",
            }
            .into(),
            Repr::F32 => "f32".into(),
            Repr::F64 => "f64".into(),
            Repr::Char => "char".into(),
            Repr::Color => "u32".into(),
            Repr::Str if form == Form::Owned => "String".into(),
            Repr::Str => format!("{life}str"),
            Repr::List(_) if form != Form::Owned && self.is_bytes(base) => format!("{life}[u8]"),
            Repr::List(of) => format!("Vec<{}>", self.rust_ty(*of, form)),
            Repr::Tuple(parts) => {
                let parts: Vec<String> =
                    parts.iter().map(|part| self.rust_ty(*part, form)).collect();
                format!(
                    "({}{})",
                    parts.join(", "),
                    if parts.len() == 1 { "," } else { "" }
                )
            }
            Repr::Struct(id) => self.program.structs[*id].name.as_str().to_owned(),
            Repr::Foreign(of) if form == Form::Owned => {
                format!("crate::border::Handle<{}>", self.rust_handle(*of))
            }
            Repr::Foreign(of) => format!("{life}{}", self.rust_handle(*of)),
            Repr::Fn { params, ret, .. } => {
                let params: Vec<String> = params.iter().map(|ty| self.rust_given(*ty)).collect();
                format!(
                    "Box<dyn Fn({}) -> {} + Send + Sync>",
                    params.join(", "),
                    self.rust_result(*ret)
                )
            }
            _ => match self.program.types.get(base) {
                Ty::Optional(of) => format!("Option<{}>", self.rust_ty(*of, form)),
                _ => "()".into(),
            },
        }
    }

    /// What a library gives to a function value.
    fn rust_given(&self, ty: TyId) -> String {
        if let Repr::Foreign(of) = self.layouts.get(self.layouts.base(ty)).repr {
            return self.rust_handle(of).to_owned();
        }
        match self.slice_of(ty) {
            Some((of, false)) => format!("&[{}]", self.rust_ty(of, Form::Taken)),
            Some((of, true)) => format!("Option<&[{}]>", self.rust_ty(of, Form::Taken)),
            None => self.rust_ty(ty, Form::Taken),
        }
    }

    /// What a function gives, without lifetimes.
    fn rust_result(&self, ty: TyId) -> String {
        if self.result_name(ty).is_none() {
            "()".to_owned()
        } else {
            self.rust_ty(ty, Form::Owned)
        }
    }

    /// The function that calls a function value of the program, which is parameter `p`.
    fn rust_callback(&self, params: &[TyId], ty: &str, p: u32, is_async: bool) -> String {
        let (mut heads, mut puts) = (Vec::new(), String::new());
        for (i, param) in params.iter().enumerate() {
            heads.push(format!("mos_a{i}: {}", self.rust_given(*param)));
            _ = writeln!(
                puts,
                "        crate::border::put::<{}, _>(mos_a{i}, &mut mos_to);",
                self.rust_ty(*param, Form::Owned)
            );
        }
        let take = if is_async { "take_far" } else { "take_here" };
        format!(
            "    let mos_{p} = crate::border::Function::{take}(&mut mos_from);\n    let mos_{p}: {ty} = Box::new(move |{}| {{\n        let mut mos_to = Vec::new();\n{puts}        mos_{p}.call(&mos_to)\n    }});\n",
            heads.join(", ")
        )
    }

    fn rust_handle(&self, of: OpaqueId) -> &str {
        let of = &self.program.opaques[of];
        of.foreign.as_deref().unwrap_or(of.name.as_str())
    }

    fn is_bytes(&self, ty: TyId) -> bool {
        matches!(self.layouts.get(self.layouts.base(ty)).repr, Repr::List(of) if matches!(self.layouts.get(of).repr, Repr::Int(IntTy::U8)))
    }

    /// The items of a list that is given as a slice of a `Vec`, and whether it is optional.
    fn slice_of(&self, ty: TyId) -> Option<(TyId, bool)> {
        let base = self.layouts.base(ty);
        let (list, optional) = match (&self.layouts.get(base).repr, self.program.types.get(base)) {
            (Repr::OptPointer(_), Ty::Optional(of)) => (self.layouts.base(*of), true),
            _ => (base, false),
        };
        match self.layouts.get(list).repr {
            Repr::List(of) if !self.is_bytes(list) => Some((of, optional)),
            _ => None,
        }
    }

    /// The structs in a type, those inside of others first.
    fn rust_structs(&self, ty: TyId, found: &mut Vec<StructId>) {
        match &self.layouts.get(self.layouts.base(ty)).repr {
            Repr::List(of) | Repr::OptPointer(of) | Repr::OptBox(of) | Repr::Opt(of) => {
                self.rust_structs(*of, found)
            }
            Repr::Tuple(parts) => parts
                .iter()
                .for_each(|part| self.rust_structs(*part, found)),
            Repr::Fn { params, ret, .. } => params
                .iter()
                .chain([ret])
                .for_each(|part| self.rust_structs(*part, found)),
            Repr::Struct(id) if !found.contains(id) => {
                found.push(*id);
                self.program.structs[*id]
                    .fields
                    .iter()
                    .for_each(|f| self.rust_structs(f.ty, found));
            }
            _ => {}
        }
    }

    fn rust_struct(&self, out: &mut String, id: StructId) {
        let of = &self.program.structs[id];
        let name = of.name.as_str();
        let fields = || {
            of.fields.iter().map(|f| {
                let name = f.name.as_str();
                (
                    format!("{}{name}", if WORDS.contains(&name) { "r#" } else { "" }),
                    self.rust_ty(f.ty, Form::Owned),
                )
            })
        };
        let takes: Vec<String> = fields()
            .map(|(field, ty)| format!("            {field}: mos_from.take::<{ty}>(),\n"))
            .collect();
        let gives: Vec<String> = fields()
            .map(|(field, ty)| {
                format!("        crate::border::put::<{ty}, _>(self.{field}, mos_to);\n")
            })
            .collect();
        _ = write!(
            out,
            "\nimpl<'a> crate::border::Take<'a> for {name} {{\n    fn take(mos_from: &mut crate::border::Reader<'a>) -> Self {{\n        Self {{\n{}        }}\n    }}\n}}\n\
             impl crate::border::Give<{name}> for {name} {{\n    fn give(self, mos_to: &mut Vec<u8>) {{\n{}    }}\n}}\n",
            takes.concat(),
            gives.concat()
        );
    }

    /// The module for a library.
    pub(super) fn rust_library(&self, id: ExternId, funcs: &BTreeSet<u32>) -> Library {
        let library = &self.program.externs[id];
        let n = id.0;
        let mut text = format!(
            "//! Made by the Mosaic compiler: calls of the functions of {:?}. Changes are lost.\n\
             #![allow(unused_imports, unused_mut, unused_variables, clippy::all)]\n\n",
            library.source
        );
        if library.source.ends_with(".rs") && library.source.starts_with("./") {
            _ = writeln!(text, "use crate::mos_file{n}::*;");
        } else if matches!(library.source.as_str(), "std" | "core" | "alloc") {
            _ = writeln!(text, "use ::{}::*;", library.source);
        } else {
            let name = library
                .source
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("")
                .replace('-', "_");
            _ = writeln!(
                text,
                "use ::mos_crate{n} as {name};\nuse ::mos_crate{n}::*;"
            );
        }
        let (mut structs, mut handles) = (Vec::new(), Vec::new());
        for index in funcs {
            let f = &self.program.funcs[library.funcs[*index as usize].func];
            let ret = self.of_result(f.ret).unwrap_or(f.ret);
            for ty in (0..f.params)
                .map(|p| f.locals[LocalId(f.captures + p)].ty)
                .chain([ret])
            {
                self.rust_structs(ty, &mut structs);
                handles.extend(self.handles(ty));
            }
        }
        structs
            .iter()
            .for_each(|id| self.rust_struct(&mut text, *id));
        for index in funcs {
            self.rust_function(&mut text, id, *index);
        }
        handles.sort_unstable();
        handles.dedup();
        for of in handles {
            let (name, ty) = (self.close_function(of), self.rust_handle(of));
            let close = self.program.opaques[of]
                .close
                .and_then(|func| library.funcs.iter().find(|entry| entry.func == func));
            let run = close.map_or("drop", |entry| {
                entry
                    .foreign
                    .as_deref()
                    .unwrap_or(self.program.funcs[entry.func].name.as_str())
            });
            _ = write!(
                text,
                "\n#[unsafe(no_mangle)]\nextern \"C\" fn {name}(mos_handle: *mut ::std::ffi::c_void) {{\n    // SAFETY: the program calls this once for each handle.\n    unsafe {{ crate::border::close::<{ty}, _>(mos_handle, {run}) }}\n}}\n"
            );
            if let Some((_, index, name)) = self.cancel_name(of) {
                let entry = &library.funcs[index as usize];
                let own = self.program.funcs[entry.func].name.as_str();
                let run = entry.foreign.as_deref().unwrap_or(own);
                _ = write!(
                    text,
                    "\n#[unsafe(no_mangle)]\nextern \"C\" fn {name}(mos_handle: *mut ::std::ffi::c_void) {{\n    // SAFETY: the program calls this while a call has the handle.\n    unsafe {{ crate::border::cancel::<{ty}, _>(mos_handle, {run}) }}\n}}\n"
                );
            }
        }
        self.library_with(
            id,
            File {
                name: format!("rust{n}.rs"),
                text,
            },
        )
    }

    fn rust_function(&self, out: &mut String, library: ExternId, index: u32) {
        let entry = &self.program.externs[library].funcs[index as usize];
        let f = &self.program.funcs[entry.func];
        let run = entry.foreign.as_deref().unwrap_or(f.name.as_str());
        let (mut takes, mut types, mut args) = (String::new(), Vec::new(), Vec::new());
        for p in 0..f.params {
            let ty = f.locals[LocalId(f.captures + p)].ty;
            let name = format!("mos_{p}");
            if let Some((params, _)) = self.function_parts(ty) {
                let ty = self.rust_ty(ty, Form::Lent);
                takes += &self.rust_callback(params, &ty, p, f.is_async);
                types.push(ty);
                args.push(name);
                continue;
            }
            match self.layouts.get(self.layouts.base(ty)).repr {
                Repr::Foreign(of) if self.program.opaques[of].close == Some(entry.func) => {
                    let ty = self.rust_handle(of);
                    _ = writeln!(takes, "    let {name} = mos_from.take::<Box<{ty}>>();");
                    types.push(ty.to_owned());
                    args.push(format!("*{name}"));
                    continue;
                }
                _ => {
                    _ = writeln!(
                        takes,
                        "    let {name} = mos_from.take::<{}>();",
                        self.rust_ty(ty, Form::Taken)
                    )
                }
            }
            match self.slice_of(ty) {
                Some((of, optional)) => {
                    let slice = format!("&'a [{}]", self.rust_ty(of, Form::Lent));
                    types.push(if optional {
                        format!("Option<{slice}>")
                    } else {
                        slice
                    });
                    args.push(if optional {
                        format!("{name}.as_deref()")
                    } else {
                        format!("&{name}")
                    });
                }
                None => {
                    types.push(self.rust_ty(ty, Form::Lent));
                    args.push(name);
                }
            }
        }
        let of_result = self.of_result(f.ret);
        let ret = self.rust_result(of_result.unwrap_or(f.ret));
        let answer = if of_result.is_some() {
            format!("answer_result::<{ret}, _, _>")
        } else {
            format!("answer::<{ret}, _>")
        };
        let from = self
            .line(f.span)
            .zip(self.extern_file(library))
            .map_or(String::new(), |((_, line), path)| {
                format!("// {path}:{line}\n")
            });
        if f.is_async {
            let types = (0..f.params)
                .map(|p| f.locals[LocalId(f.captures + p)].ty)
                .chain([f.ret]);
            let mut handles: Vec<_> = types.flat_map(|ty| self.handles(ty)).collect();
            handles.sort_unstable();
            handles.dedup();
            for of in handles {
                let ty = self.rust_handle(of);
                _ = writeln!(takes, "    crate::border::on_other_threads::<{ty}>();");
            }
        }
        _ = write!(
            out,
            "\n{from}#[unsafe(no_mangle)]\nextern \"C\" fn {}(mos_at: *const u8, mos_count: usize, mos_answer: &mut crate::border::Answer) {{\n    \
             // SAFETY: the program lends this block for the length of the call.\n    let mut mos_from = unsafe {{ crate::border::Reader::new(mos_at, mos_count) }};\n{takes}    \
             fn mos_typed<'a, R, F: FnOnce({}) -> R>(run: F) -> F {{\n        run\n    }}\n    \
             crate::border::{answer}(mos_answer, || mos_typed({run})({}));\n}}\n",
            self.packed_name(library, entry.func),
            types.join(", "),
            args.join(", ")
        );
    }
}
