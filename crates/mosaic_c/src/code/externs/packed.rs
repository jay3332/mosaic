//! Functions in Rust, Swift and JavaScript. The arguments are packed into a block of bytes, and so is the result. See the runtime's `foreign.h`.

use std::fmt::Write;

use mosaic_ir::{Dim, EnumId, ExternId, FuncId, IntTy, LocalId, OpaqueId, StructId, Ty, TyId};

use crate::code::quoted;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::Needs;
use crate::names::plain;
use crate::types::Places;
use crate::types::layout::Repr;

impl Cx<'_> {
    /// Whether its functions are linked, and an engine doesn't have to call them.
    pub(super) fn is_linked(&self, library: ExternId) -> bool {
        self.program.externs[library].lang.as_str() == "rust" || self.is_swift(library)
    }

    pub(super) fn is_swift(&self, library: ExternId) -> bool {
        self.program.externs[library].lang.as_str() == "swift"
    }

    /// `T` of a `Result<T, string>`, which only a result can be.
    pub(super) fn of_result(&self, ty: TyId) -> Option<TyId> {
        let Ty::Enum(id, _) = self.program.types.get(ty) else {
            return None;
        };
        let of = &self.program.enums[*id];
        let known = self
            .program
            .lang
            .enums
            .iter()
            .any(|(name, known)| known == id && name.as_str().starts_with("Result"));
        if !known && !of.name.as_str().starts_with("Result<") {
            return None;
        }
        match of.cases.as_slice() {
            [ok, error] if matches!(error.payload.as_slice(), [(_, ty)] if matches!(self.program.types.get(*ty), Ty::Str)) => {
                Some(ok.payload.first()?.1)
            }
            _ => None,
        }
    }

    /// Whether everything that a function takes and gives can go to its language and back.
    pub(super) fn fits_packed(&self, library: ExternId, index: u32) -> bool {
        let entry = &self.program.externs[library].funcs[index as usize];
        let func = &self.program.funcs[entry.func];
        let ret = self.of_result(func.ret).unwrap_or(func.ret);
        let is_none = self.is_unit(ret) || self.is_never(ret);
        !entry.outs.contains(&true)
            && (0..func.params).all(|p| {
                let ty = func.locals[LocalId(func.captures + p)].ty;
                self.function_parts(ty).map_or_else(
                    || self.fits(library, ty, &mut Vec::new()),
                    // Swift gets no functions and no handles yet.
                    |parts| !self.is_swift(library) && self.fits_callback(library, parts),
                )
            })
            && (is_none || self.fits(library, ret, &mut Vec::new()))
    }

    pub(super) fn fits(&self, library: ExternId, ty: TyId, inside: &mut Vec<StructId>) -> bool {
        let is_js = !self.is_linked(library);
        match &self.layouts.get(self.layouts.base(ty)).repr {
            Repr::Bool
            | Repr::Int(_)
            | Repr::F32
            | Repr::F64
            | Repr::Char
            | Repr::Color
            | Repr::Str => true,
            Repr::OptBool => true,
            Repr::Case { .. } | Repr::OptCase { .. } => is_js,
            // A struct of Rust has the value itself, which can't be lent.
            Repr::Foreign(of) => {
                (is_js || inside.is_empty())
                    && !self.is_swift(library)
                    && self.library_of(*of) == Some(library)
            }
            Repr::List(of) => self.fits(library, *of, inside),
            Repr::OptPointer(of) | Repr::OptBox(of) | Repr::Opt(of) => {
                self.fits(library, *of, inside)
            }
            Repr::Set(of) => is_js && self.fits(library, *of, inside),
            Repr::Map(k, v) => {
                is_js && self.fits(library, *k, inside) && self.fits(library, *v, inside)
            }
            Repr::Tuple(parts) => parts.iter().all(|part| self.fits(library, *part, inside)),
            Repr::Struct(id) => {
                if inside.contains(id) {
                    // Its signature would never end.
                    return !is_js;
                }
                inside.push(*id);
                let fits = self.program.structs[*id]
                    .fields
                    .iter()
                    .all(|f| self.fits(library, f.ty, inside));
                inside.pop();
                fits
            }
            _ => false,
        }
    }

    /// The library that a handle belongs to: the one that closes it, or one with a function that has it.
    pub(super) fn library_of(&self, of: OpaqueId) -> Option<ExternId> {
        if let Some(close) = self.program.opaques[of].close
            && let mosaic_ir::FuncBody::Extern(library, _) = self.program.funcs[close].body
        {
            return Some(library);
        }
        let mut found = None;
        for (id, library) in self.program.externs.iter_enumerated() {
            for entry in &library.funcs {
                let func = &self.program.funcs[entry.func];
                let types = (0..func.params)
                    .map(|p| func.locals[LocalId(func.captures + p)].ty)
                    .chain([func.ret]);
                if types.into_iter().any(|ty| self.handles(ty).contains(&of)) {
                    found = found.or(Some(id));
                }
            }
        }
        found
    }

    /// The handles in a type.
    pub(super) fn handles(&self, ty: TyId) -> Vec<OpaqueId> {
        let (mut seen, mut waiting, mut found) = (Vec::new(), vec![ty], Vec::new());
        while let Some(ty) = waiting.pop() {
            let ty = self.layouts.base(ty);
            if seen.contains(&ty) {
                continue;
            }
            seen.push(ty);
            waiting.extend(self.of_result(ty));
            match &self.layouts.get(ty).repr {
                Repr::Foreign(of) if !found.contains(of) => found.push(*of),
                Repr::List(of)
                | Repr::Set(of)
                | Repr::OptPointer(of)
                | Repr::OptBox(of)
                | Repr::Opt(of) => waiting.push(*of),
                Repr::Map(k, v) => waiting.extend([*k, *v]),
                Repr::Tuple(parts) => waiting.extend(parts),
                Repr::Struct(id) => {
                    waiting.extend(self.program.structs[*id].fields.iter().map(|f| f.ty))
                }
                Repr::Fn { params, .. } => waiting.extend(params),
                _ => {}
            }
        }
        found
    }

    /// Whether a handle belongs to a library in C.
    pub(crate) fn is_of_c(&self, of: OpaqueId) -> bool {
        let library = self.library_of(of);
        library.is_some_and(|id| self.program.externs[id].lang.as_str() == "c")
    }

    /// The function in Rust or Swift that C calls, or the constant that says what JavaScript has to call.
    pub(super) fn packed_name(&self, library: ExternId, func: FuncId) -> String {
        format!(
            "mos_{}{}_{}",
            self.program.externs[library].lang.as_str(),
            library.0,
            plain(self.program.funcs[func].name.as_str())
        )
    }

    /// The function that ends a handle.
    pub(crate) fn close_function(&self, of: OpaqueId) -> String {
        let library = self.library_of(of).unwrap_or(ExternId(0));
        format!(
            "mos_{}{}_close_{}",
            self.program.externs[library].lang.as_str(),
            library.0,
            plain(self.program.opaques[of].name.as_str())
        )
    }

    /// What has to be there before a function can be called.
    fn declare_packed(&self, library: ExternId, func: FuncId) -> String {
        let name = self.packed_name(library, func);
        if self.is_linked(library) {
            return format!(
                "void {name}(const uint8_t *args, size_t count, mos_answer *answer);\n"
            );
        }
        let of = &self.program.externs[library];
        let f = &self.program.funcs[func];
        let expression = of
            .funcs
            .iter()
            .find(|entry| entry.func == func)
            .and_then(|entry| entry.foreign.as_deref())
            .unwrap_or(f.name.as_str());
        let version = of
            .options
            .iter()
            .find(|(name, _)| name.as_str() == "version")
            .map_or("NULL".into(), |(_, version)| quoted(version));
        let mut signature = String::new();
        for p in 0..f.params {
            self.signature(&mut signature, f.locals[LocalId(f.captures + p)].ty);
        }
        signature.push('=');
        let ret = self.of_result(f.ret).unwrap_or(f.ret);
        if self.is_unit(ret) || self.is_never(ret) {
            signature.push('v');
        } else {
            self.signature(&mut signature, ret);
        }
        let package = self
            .local_path(library)
            .unwrap_or_else(|| of.source.clone());
        format!(
            "static const mos_js_function {name} = {{{}, {version}, {}, {}}};\n",
            quoted(&package),
            quoted(expression),
            quoted(&signature)
        )
    }

    /// Adds the letters that stand for a type.
    fn signature(&self, out: &mut String, ty: TyId) {
        let ty = self.layouts.base(ty);
        if matches!(self.program.types.get(ty), Ty::Dim(Dim::Bytes)) {
            return out.push('n');
        }
        match &self.layouts.get(ty).repr {
            Repr::Bool => out.push('b'),
            Repr::Int(int) => out.push(match int {
                IntTy::I8 => 'c',
                IntTy::U8 => 'C',
                IntTy::I16 => 's',
                IntTy::U16 => 'S',
                IntTy::I32 => 'i',
                IntTy::U32 => 'I',
                IntTy::I64 => 'l',
                IntTy::U64 => 'L',
            }),
            Repr::F32 => out.push('f'),
            Repr::F64 => out.push('d'),
            Repr::Char => out.push('h'),
            Repr::Color => out.push('k'),
            Repr::Str => out.push('t'),
            Repr::Foreign(_) => out.push('*'),
            Repr::Case { .. } => {
                if let Ty::Enum(id, _) = self.program.types.get(ty) {
                    self.names_of_cases(out, *id);
                }
            }
            Repr::List(of) => {
                out.push('[');
                self.signature(out, *of);
            }
            Repr::Set(of) => {
                out.push('#');
                self.signature(out, *of);
            }
            Repr::Map(k, v) => {
                out.push('%');
                self.signature(out, *k);
                self.signature(out, *v);
            }
            Repr::Tuple(parts) => {
                out.push('(');
                parts.iter().for_each(|part| self.signature(out, *part));
                out.push(')');
            }
            Repr::Fn { params, ret, .. } => {
                out.push_str("&(");
                params.iter().for_each(|param| self.signature(out, *param));
                out.push(')');
                if self.result_name(*ret).is_some() {
                    self.signature(out, *ret);
                } else {
                    out.push('v');
                }
            }
            Repr::Struct(id) => {
                out.push('{');
                for (i, field) in self.program.structs[*id].fields.iter().enumerate() {
                    _ = write!(out, "{}{}:", if i > 0 { "," } else { "" }, field.name);
                    self.signature(out, field.ty);
                }
                out.push('}');
            }
            _ => {
                if let Ty::Optional(of) = self.program.types.get(ty) {
                    out.push('?');
                    self.signature(out, *of);
                }
            }
        }
    }

    fn names_of_cases(&self, out: &mut String, id: EnumId) {
        let names: Vec<&str> = self.program.enums[id]
            .cases
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        _ = write!(out, "<{}>", names.join(","));
    }

    /// The function that the program calls: packs the arguments, calls, and unpacks the result.
    pub(super) fn define_packed(
        &self,
        out: &mut Pieces,
        func: FuncId,
        library: ExternId,
        index: u32,
    ) {
        let f = &self.program.funcs[func];
        let is_linked = self.is_linked(library);
        let mut needs = Needs::default();
        let ret = self.result_ty(&mut needs, f.ret);
        let name = self.packed_name(library, func);
        let mut params = Vec::new();
        let (mut body, mut after) = (String::new(), String::new());
        for p in 0..f.params {
            let local = &f.locals[LocalId(f.captures + p)];
            let param = format!("{}_{p}", plain(local.name.as_str()));
            params.push(format!("{}{param}", self.param_ty(&mut needs, local.ty)));
            let value = if self.layouts.get(local.ty).by_pointer() {
                format!("(*{param})")
            } else {
                param
            };
            match self.layouts.get(local.ty).repr {
                Repr::Foreign(of) if self.program.opaques[of].close == Some(func) => {
                    _ = writeln!(
                        body,
                        "  void *closed = mos_foreign_take({value}, at);\n  mos_pack_handle(p, closed);"
                    );
                    if !is_linked {
                        after.push_str("  mos_js_release(closed);\n");
                    }
                }
                Repr::Fn { .. } => {
                    body += &self.pack_callback(&mut needs, func, local.ty, &value, p);
                    _ = writeln!(after, "  mos_callback_left(callback_{p});");
                }
                _ => _ = writeln!(body, "  {};", self.pack_place(&mut needs, local.ty, &value)),
            }
        }
        params.push("mos_at at".into());
        let call = if is_linked {
            format!("{name}(")
        } else {
            format!("mos_js_call(&{name}, ")
        };
        // A mistake there would end the program without a word.
        let (watch, unwatch) = if self.is_swift(library) {
            let name = quoted(f.name.as_str());
            (
                format!("  mos_swift_calls({name}, at);\n"),
                "  mos_swift_calls(NULL, 0);\n",
            )
        } else {
            (String::new(), "")
        };
        let (mut start, mut end) = ("", "");
        let above = self.keeps_others(func).then_some("&above");
        if above.is_some() {
            start = "  mos_pack above;\n  mos_pack_start(&above);\n  p->above = &above;\n";
            end = "  mos_pack_end(&above);\n";
        }
        let taken = self.take_answer(&mut needs, func, above, None);
        let ret_text = if self.result_name(f.ret).is_some() {
            "  return result;\n"
        } else {
            ""
        };
        let text = format!(
            "static {ret}{}({}) {{\n  MOS_UNUSED(at);\n  mos_pack args, *p = &args;\n  mos_pack_start(p);\n{start}{body}  mos_answer answer = {{0}};\n{watch}  {call}args.at, args.count, &answer);\n{unwatch}  mos_pack_end(p);\n{after}{taken}{end}  mos_answer_end(&answer);\n{ret_text}}}\n",
            self.funcs[func],
            params.join(", ")
        );
        out.need_all(self, &needs);
        self.declare_once(out, library, func);
        out.push_function(&text);
        out.use_foreign(library, index);
    }

    /// The type of `result`, when a function gives something.
    pub(super) fn result_name(&self, ret: TyId) -> Option<&str> {
        (!self.is_unit(ret) && !self.is_never(ret)).then(|| self.layouts.name(ret))
    }

    /// Statements that turn `answer` into `result`, or stop. With `is_later`, a value that is wrong stops only if somebody still waits for it:
    /// if `op` isn't null.
    /// `above` is the pack with the handles that those in the result keep open. For an async function, `end` has the statements that end the
    /// block of the call.
    pub(super) fn take_answer(
        &self,
        needs: &mut Needs,
        func: FuncId,
        above: Option<&str>,
        end: Option<&str>,
    ) -> String {
        let f = &self.program.funcs[func];
        let of_result = self.of_result(f.ret);
        let given = of_result.unwrap_or(f.ret);
        let has_value = self.result_name(given).is_some();
        let own_name = quoted(f.name.as_str());
        let shown = quoted(&mosaic_ir::print::ty(self.program, given).to_string());
        let take = |needs: &mut Needs, place: &str, indent: &str| {
            let answer = format!("mos_answer_given(&answer, {own_name}, {shown}, at)");
            if !has_value {
                return format!("{indent}(void){answer};\n");
            }
            let get = self.unpack_place(needs, given, place);
            let stop = format!("mos_stop_result({own_name}, \"a value\", {shown}, at);");
            let otherwise = end.map_or(stop.clone(), |end| {
                let end: String = end.lines().map(|l| format!("{indent}{l}\n")).collect();
                format!("{{\n{indent}  if (op) {stop}\n{end}{indent}  return;\n{indent}}}")
            });
            let above = above.map_or(String::new(), |above| {
                format!("{indent}given.above = {above};\n")
            });
            format!(
                "{indent}mos_unpack given = {answer}, *u = &given;\n{above}{indent}if (!{get}) {otherwise}\n"
            )
        };
        let mut text = String::new();
        if let Some(name) = self.result_name(f.ret) {
            _ = writeln!(text, "  {name} result;");
        }
        if of_result.is_some()
            && let Places::Cases(cases) = self.places(f.ret)
        {
            let place = |case: usize| {
                cases[case]
                    .1
                    .first()
                    .map(|part| part.place.replace("x->", "result."))
            };
            let ok = take(needs, &place(0).unwrap_or_default(), "    ");
            _ = write!(
                text,
                "  if (answer.state == MOS_FAILED) {{\n    result.tag = {};\n    {} = mos_answer_message(&answer);\n  }} else {{\n    result.tag = {};\n{ok}  }}\n",
                cases[1].0,
                place(1).unwrap_or_default(),
                cases[0].0
            );
        } else {
            text.push_str(&take(needs, "result", "  "));
        }
        text
    }

    /// Whether a call gives handles that keep others open, which it gets. The function that closes one doesn't count.
    pub(super) fn keeps_others(&self, func: FuncId) -> bool {
        let f = &self.program.funcs[func];
        let gets = (0..f.params).any(|p| {
            let of = self.handles(f.locals[LocalId(f.captures + p)].ty);
            of.iter()
                .any(|of| self.program.opaques[*of].close != Some(func))
        });
        gets && !self.handles(f.ret).is_empty()
    }

    pub(super) fn declare_once(&self, out: &mut Pieces, library: ExternId, func: FuncId) {
        if out.declare_foreign(&self.packed_name(library, func)) {
            out.push(&self.declare_packed(library, func));
        }
    }

    /// The function that ends a handle, for `mos_foreign_new`, and the one that ends its calls.
    pub(crate) fn define_close(&self, out: &mut Pieces, of: OpaqueId) {
        if self.is_of_c(of) {
            for (library, index, name) in self.handle_names(of) {
                if out.declare_foreign(&name) {
                    out.push(&format!("void {name}(void *handle);\n"));
                }
                out.use_foreign(library, index);
            }
            return;
        }
        if let Some((_, _, cancel)) = self.cancel_name(of) {
            out.push(&format!("void {cancel}(void *handle);\n"));
        }
        let name = self.close_function(of);
        let Some(library) = self.library_of(of) else {
            return;
        };
        let close = self.program.opaques[of].close;
        if self.is_linked(library) {
            return out.push(&format!("void {name}(void *handle);\n"));
        }
        let mut text = format!("static void {name}(void *handle) {{\n");
        if let Some(func) = close {
            self.declare_once(out, library, func);
            _ = write!(
                text,
                "  mos_answer answer = {{0}};\n  mos_js_call(&{}, (const uint8_t *)&handle, sizeof handle, &answer);\n  mos_answer_end(&answer);\n",
                self.packed_name(library, func)
            );
        }
        text.push_str("  mos_js_release(handle);\n}\n");
        out.push_function(&text);
    }
}
