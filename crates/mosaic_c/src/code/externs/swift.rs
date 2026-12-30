//! The Swift side of functions in Swift: a file for each library, which becomes a module with `runtime/swift/border.swift` and the file of the
//! library, if it is one.

use std::collections::BTreeSet;
use std::fmt::Write;

use mosaic_ir::{ExternId, IntTy, LocalId, StructId, Ty, TyId};

use super::Library;
use crate::context::Cx;
use crate::file::File;
use crate::types::layout::Repr;

impl Cx<'_> {
    /// How a type is written in Swift.
    fn swift_ty(&self, ty: TyId) -> String {
        let base = self.layouts.base(ty);
        if let Ty::Optional(of) = self.program.types.get(base) {
            return format!("{}?", self.swift_ty(*of));
        }
        match &self.layouts.get(base).repr {
            Repr::Bool => "Bool".into(),
            Repr::Int(int) => swift_int(*int).into(),
            Repr::F32 => "Float".into(),
            Repr::F64 => "Double".into(),
            Repr::Char => "Unicode.Scalar".into(),
            Repr::Color => "UInt32".into(),
            Repr::Str => "String".into(),
            Repr::List(of) => format!("[{}]", self.swift_ty(*of)),
            Repr::Tuple(parts) => {
                let parts: Vec<String> = parts.iter().map(|part| self.swift_ty(*part)).collect();
                format!("({})", parts.join(", "))
            }
            Repr::Struct(id) => self.program.structs[*id].name.to_string(),
            _ => "Void".into(),
        }
    }

    /// An expression that takes a value from `mosFrom`.
    fn swift_take(&self, ty: TyId) -> String {
        let base = self.layouts.base(ty);
        if let Ty::Optional(of) = self.program.types.get(base) {
            return format!("mosFrom.option {{ {} }}", self.swift_take(*of));
        }
        match &self.layouts.get(base).repr {
            Repr::Bool => "mosFrom.bool()".into(),
            Repr::Char => "mosFrom.char()".into(),
            Repr::Str => "mosFrom.text()".into(),
            Repr::List(of) if self.is_byte(*of) => "mosFrom.bytes()".into(),
            Repr::List(of) => format!("mosFrom.list {{ {} }}", self.swift_take(*of)),
            Repr::Tuple(parts) => {
                let parts: Vec<String> = parts.iter().map(|part| self.swift_take(*part)).collect();
                format!("({})", parts.join(", "))
            }
            Repr::Struct(id) => format!("mosTake{}(mosFrom)", id.0),
            _ => format!("mosFrom.number({}.self)", self.swift_ty(base)),
        }
    }

    /// A statement that gives a value to `mosTo`.
    fn swift_give(&self, ty: TyId, value: &str) -> String {
        let base = self.layouts.base(ty);
        if let Ty::Optional(of) = self.program.types.get(base) {
            let some = self.swift_give(*of, "$0");
            return format!("mosTo.option({value}) {{ {some} }}");
        }
        match &self.layouts.get(base).repr {
            Repr::Bool => format!("mosTo.bool({value})"),
            Repr::Char => format!("mosTo.char({value})"),
            Repr::Str => format!("mosTo.text({value})"),
            Repr::List(of) if self.is_byte(*of) => format!("mosTo.bytes({value})"),
            Repr::List(of) => {
                let item = self.swift_give(*of, "$0");
                format!("mosTo.list({value}) {{ {item} }}")
            }
            // With only one part it is this part.
            Repr::Tuple(parts) if parts.len() == 1 => self.swift_give(parts[0], value),
            Repr::Tuple(parts) => {
                let parts = parts.iter().enumerate();
                let parts = parts.map(|(i, part)| self.swift_give(*part, &format!("{value}.{i}")));
                parts.collect::<Vec<_>>().join("; ")
            }
            Repr::Struct(id) => format!("mosGive{}({value}, mosTo)", id.0),
            _ => format!("mosTo.number({value})"),
        }
    }

    fn is_byte(&self, ty: TyId) -> bool {
        matches!(
            self.layouts.get(self.layouts.base(ty)).repr,
            Repr::Int(IntTy::U8)
        )
    }

    /// Both functions for a struct, which has the same name and fields in the library.
    fn swift_struct(&self, out: &mut String, id: StructId) {
        let of = &self.program.structs[id];
        let (mut takes, mut gives) = (Vec::new(), String::new());
        for field in &of.fields {
            // It may be a word of Swift.
            let name = format!("`{}`", field.name);
            takes.push(format!("{name}: {}", self.swift_take(field.ty)));
            let give = self.swift_give(field.ty, &format!("mosValue.{name}"));
            _ = writeln!(gives, "    {give}");
        }
        _ = write!(
            out,
            "\nprivate func mosTake{n}(_ mosFrom: MosReader) -> {name} {{\n    {name}({})\n}}\n\
             private func mosGive{n}(_ mosValue: {name}, _ mosTo: MosWriter) {{\n{gives}}}\n",
            takes.join(", "),
            n = id.0,
            name = of.name,
        );
    }

    /// The file for a library.
    pub(super) fn swift_library(&self, id: ExternId, funcs: &BTreeSet<u32>) -> Library {
        let library = &self.program.externs[id];
        let mut text = format!(
            "// Made by the Mosaic compiler: calls of the functions of {:?}. Changes are lost.\n\n",
            library.source
        );
        if !library.source.ends_with(".swift") {
            _ = writeln!(text, "import {}", library.source);
        }
        let mut structs = Vec::new();
        for index in funcs {
            let f = &self.program.funcs[library.funcs[*index as usize].func];
            let params = (0..f.params).map(|p| f.locals[LocalId(f.captures + p)].ty);
            for ty in params.chain([self.of_result(f.ret).unwrap_or(f.ret)]) {
                self.structs_in(ty, &mut structs);
            }
        }
        structs
            .iter()
            .for_each(|id| self.swift_struct(&mut text, *id));
        for index in funcs {
            self.swift_function(&mut text, id, *index);
        }
        self.library_with(
            id,
            funcs,
            File {
                name: format!("mos_swift{}.swift", id.0),
                text,
            },
        )
    }

    fn swift_function(&self, out: &mut String, library: ExternId, index: u32) {
        let entry = &self.program.externs[library].funcs[index as usize];
        let f = &self.program.funcs[entry.func];
        let run = entry.foreign.as_deref().unwrap_or(f.name.as_str());
        let (mut takes, mut types, mut args) = (String::new(), Vec::new(), Vec::new());
        for p in 0..f.params {
            let ty = f.locals[LocalId(f.captures + p)].ty;
            _ = writeln!(takes, "    let mos{p} = {}", self.swift_take(ty));
            types.push(self.swift_ty(ty));
            args.push(format!("mos{p}"));
        }
        let given = self.of_result(f.ret).unwrap_or(f.ret);
        let has_value = self.result_name(given).is_some();
        // Each may throw: without a `Result`, that is a stop.
        let (how, wait) = if f.is_async {
            ("async throws ", "try await ")
        } else {
            ("throws ", "try ")
        };
        // Without a declared result, that of the function can be anything.
        let ret = if has_value {
            self.swift_ty(given)
        } else {
            "MosAny".to_owned()
        };
        let ty = format!("({}) {how}-> {ret}", types.join(", "));
        let (generic, take, give) = if has_value {
            let give = self.swift_give(given, "mosResult");
            ("", "let mosResult", format!("        {give}\n"))
        } else {
            ("<MosAny>", "_", String::new())
        };
        // What doesn't fit is said about the declaration, and not about this file.
        let place = self.line(f.span).zip(self.extern_file(library)).map_or(
            String::new(),
            |((_, line), path)| {
                let path = path.replace('\\', "\\\\").replace('"', "\\\"");
                format!("#sourceLocation(file: \"{path}\", line: {line})\n")
            },
        );
        let end = if place.is_empty() {
            ""
        } else {
            "#sourceLocation()\n"
        };
        let name = self.packed_name(library, entry.func);
        let answer = if f.is_async { "wait" } else { "give" };
        _ = write!(
            out,
            "\n@_cdecl(\"{name}\")\n\
             public func {name}(_ mosAt: UnsafePointer<UInt8>?, _ mosCount: Int, _ mosAnswer: UnsafeMutableRawPointer) {{\n    \
             let mosFrom = MosReader(mosAt)\n{takes}    \
             func mosTyped{generic}(_ run: @escaping {ty}) -> {ty} {{ run }}\n    \
             MosAnswer.{answer}(mosAnswer) {{ mosTo in\n\
             {place}        let mosRun = mosTyped({run})\n{end}        \
             {take} = {wait}mosRun({})\n{give}    }}\n}}\n",
            args.join(", ")
        );
    }
}

fn swift_int(int: IntTy) -> &'static str {
    match int {
        IntTy::I8 => "Int8",
        IntTy::I16 => "Int16",
        IntTy::I32 => "Int32",
        IntTy::I64 => "Int64",
        IntTy::U8 => "UInt8",
        IntTy::U16 => "UInt16",
        IntTy::U32 => "UInt32",
        IntTy::U64 => "UInt64",
    }
}
