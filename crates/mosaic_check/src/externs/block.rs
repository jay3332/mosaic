//! The declarations in an `extern` block.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Enum, EnumId, Extern, ExternFunc, ExternId, ForeignEnum, FuncBody, FuncId, Local, OpaqueId,
    Struct, StructId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, ExternItem, Ident, Item, StrLit};

use super::border::{At, Refused};
use super::{Declared, ExternInfo, Head, Lang, word_at};
use crate::checker::Checker;
use crate::decl::{Def, FuncInfo, ModuleId, OpaqueDecl, OpaqueDeclId, Owner, Place, Sig, TypeDef};
use crate::index::{DefinitionKind, Meaning};
use crate::shared::added;
use crate::text::similar;
use crate::types::TypeScope;

/// What a function does for a type of handles.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Close,
    Cancel,
}

impl<'a> Checker<'a> {
    /// Gives everything in a block its name in the module.
    pub fn extern_names(&mut self, module: ModuleId, item: &'a Item, ast: &'a ast::Extern) {
        let id = self.program.externs.push(Extern {
            lang: ast.lang.name,
            source: ast.source.value.clone(),
            options: Vec::new(),
            funcs: Vec::new(),
            span: ast.lang.span.to(ast.source.span),
        });
        let lang = self.language(ast.lang);
        let mut info = ExternInfo {
            ast,
            module,
            lang,
            types: Vec::new(),
            structs: Vec::new(),
            enums: Vec::new(),
            funcs: Vec::new(),
            heads: Vec::new(),
        };
        for inner in &ast.items {
            let mut define = |name: Ident, kind, docs: &Option<String>| {
                self.index
                    .define(name.name, kind, name.span, docs.as_deref(), None)
            };
            let (name, def) = match inner {
                ExternItem::Type {
                    docs,
                    name,
                    foreign,
                    close,
                    cancel,
                } => {
                    let def = define(*name, DefinitionKind::Opaque, docs);
                    let decl = self.opaque_decls.push(OpaqueDecl {
                        name: name.name,
                        module,
                        generics: Vec::new(),
                        item: None,
                        def,
                        library: Some(id),
                        foreign: foreign.as_ref().map(|text| text.value.clone()),
                    });
                    info.types.push((decl, [*close, *cancel]));
                    (*name, Def::Type(TypeDef::Opaque(decl)))
                }
                ExternItem::Struct(docs, ast) => {
                    let def = define(ast.name, DefinitionKind::Struct, docs);
                    let of = self.structs.push(Place {
                        ast,
                        module,
                        exported: item.exported,
                        def,
                    });
                    self.program.structs.push(Struct {
                        name: ast.name.name,
                        generics: Vec::new(),
                        fields: Vec::new(),
                        span: ast.name.span,
                    });
                    info.structs.push(of);
                    (ast.name, Def::Type(TypeDef::Struct(of)))
                }
                ExternItem::Enum(docs, ast) => {
                    let def = define(ast.name, DefinitionKind::Enum, docs);
                    let of = self.enums.push(Place {
                        ast: Some(ast),
                        module,
                        exported: item.exported,
                        def,
                    });
                    let foreign = |given: &Option<StrLit>, name: Ident| match given {
                        Some(text) => text.value.clone(),
                        None => name.name.to_string(),
                    };
                    let names = ast.cases.iter();
                    self.program.enums.push(Enum {
                        name: ast.name.name,
                        generics: Vec::new(),
                        cases: Vec::new(),
                        numbers: None,
                        foreign: Some(ForeignEnum {
                            ty: foreign(&ast.foreign, ast.name),
                            names: names.map(|c| foreign(&c.foreign, c.name)).collect(),
                        }),
                        span: ast.name.span,
                    });
                    info.enums.push(of);
                    (ast.name, Def::Type(TypeDef::Enum(of)))
                }
                ExternItem::Const(docs, name, ty) => {
                    let def = define(*name, DefinitionKind::Const, docs);
                    let of = FuncInfo {
                        def: Some(def),
                        exported: item.exported,
                        ..FuncInfo::made(module, Owner::Extern(id), Arc::from([]))
                    };
                    let func = self.new_func(name.name, name.span, of);
                    info.funcs.push((func, Declared::Const(*name, ty)));
                    (*name, Def::Func(func))
                }
                ExternItem::Func(ast, foreign) => {
                    let def = define(ast.name, DefinitionKind::Func, &ast.docs);
                    let owner = Owner::Extern(id);
                    let of = FuncInfo::written(ast, module, owner, def, item.exported);
                    let func = self.new_func(ast.name.name, ast.name.span, of);
                    self.index.definitions[def].meaning = Meaning::Func(func);
                    let declared = Declared::Func(ast, foreign.as_ref());
                    info.funcs.push((func, declared));
                    (ast.name, Def::Func(func))
                }
            };
            self.add_name(module, name, def, item.exported);
        }
        self.externs.push(info);
    }

    /// Resolves the heads of all foreign functions, and checks what only blocks have.
    pub fn extern_signatures(&mut self) {
        for id in added!(self.externs) {
            let funcs = self.externs[id].funcs.clone();
            for (func, declared) in funcs {
                let linked = match declared {
                    Declared::Func(ast, foreign) => self.foreign_function(id, func, ast, foreign),
                    Declared::Const(name, ty) => self.foreign_const(id, func, name, ty),
                };
                let index = self.program.externs[id].funcs.len() as u32;
                self.program.externs[id].funcs.push(linked);
                self.program.funcs[func].body = FuncBody::Extern(id, index);
            }
            self.foreign_memory(id);
            for of in self.externs[id].structs.clone() {
                self.foreign_struct(id, of);
            }
            for of in self.externs[id].enums.clone() {
                self.foreign_enum(id, of);
            }
            for (decl, funcs) in self.externs[id].types.clone() {
                let ty = self.opaque(decl, Vec::new());
                let Ty::Opaque(opaque) = *self.kind(ty) else {
                    continue;
                };
                for (name, purpose) in funcs.into_iter().zip([Purpose::Close, Purpose::Cancel]) {
                    if let Some(name) = name {
                        self.handle_function(id, decl, opaque, name, purpose);
                    }
                }
            }
            self.extern_options(id);
        }
    }

    fn foreign_function(
        &mut self,
        library: ExternId,
        id: FuncId,
        ast: &'a ast::Func,
        foreign: Option<&'a ast::StrLit>,
    ) -> ExternFunc {
        let module = self.externs[library].module;
        self.modifiers(id, ast);
        let (_, names) = self.generics(&ast.generics, &TypeScope::module(module));
        let is_generic = !ast.generics.is_empty();
        if let (Some(first), Some(last)) = (ast.generics.first(), ast.generics.last()) {
            self.report(
                Diagnostic::error(
                    "extern.type",
                    first.name.span.to(last.name.span),
                    "a foreign function has no type parameters",
                )
                .note(
                    "the other language needs to know the types; declare it once for each of them",
                ),
            );
        }
        let scope = TypeScope {
            names,
            ..TypeScope::module(module)
        };
        let mut params = Vec::new();
        let (mut outs, mut out_types) = (Vec::new(), Vec::new());
        let mut head = Head {
            ast,
            index: self.program.externs[library].funcs.len() as u32,
            params: Vec::new(),
            gives: Vec::new(),
        };
        for (i, param) in ast.params.iter().enumerate() {
            self.no_lending(param, "a function of a library");
            let sig = self.param(&ast.params[..i], &ast.generics, param, &scope);
            outs.push(param.is_out);
            head.params.push(sig.ty);
            let at = param.ty.as_ref().map_or(param.name.span, |ty| ty.span);
            if param.is_out {
                head.gives.push((sig.ty, at, param.given.as_deref()));
                self.out_param(library, param, sig.ty, at);
                out_types.push(sig.ty);
                continue;
            }
            if !is_generic {
                self.border(library, sig.ty, At::Argument, at);
            }
            self.program.funcs[id].locals.push(Local {
                name: param.name.name,
                ty: sig.ty,
                mutable: false,
                span: param.name.span,
            });
            params.push(sig);
        }
        let ret = match &ast.ret {
            Some(ty) => {
                let ret = self.written(ty, &scope);
                let lang = self.externs[library].lang;
                let is_copied = lang.is_some_and(|lang| self.kept(lang, ret).is_some());
                if !is_generic && !is_copied {
                    match self.given_function(library, ret) {
                        Some(given) => self.border_of_given(library, ret, given, ast, ty.span),
                        None => self.border(library, ret, At::Result, ty.span),
                    }
                }
                if ret != TypeTable::VOID {
                    head.gives.insert(0, (ret, ty.span, ast.given.as_deref()));
                }
                ret
            }
            None => TypeTable::VOID,
        };
        let mut keeps = Vec::new();
        if !is_generic {
            self.functions_for_c(library, &head);
            keeps = self.kept_params(library, &head);
            self.externs[library].heads.push(head);
        }
        let own = (ret != TypeTable::VOID).then_some(ret);
        let parts: Vec<TyId> = own.into_iter().chain(out_types).collect();
        let ret = match parts[..] {
            [] => TypeTable::VOID,
            [one] => one,
            _ => self.ty(Ty::Tuple(parts)),
        };
        let needs = ast
            .needs_span
            .is_some()
            .then(|| self.needs(&ast.needs, module));
        let func = &mut self.program.funcs[id];
        func.params = params.len() as u32;
        func.defaults = vec![None; params.len()];
        func.ret = ret;
        func.is_async = ast.is_async;
        let info = &mut self.funcs[id];
        info.needs = needs;
        info.sig = Some(Arc::new(Sig {
            name: ast.name.name,
            generics: Vec::new(),
            params,
            this: None,
            ret,
            is_async: ast.is_async,
        }));
        ExternFunc {
            func: id,
            foreign: foreign.map(|text| text.value.clone()),
            outs,
            memory: Vec::new(),
            keeps,
            is_const: false,
        }
    }

    /// A constant is a function that reads it, which every mention calls.
    fn foreign_const(
        &mut self,
        library: ExternId,
        id: FuncId,
        name: Ident,
        ast: &'a ast::Type,
    ) -> ExternFunc {
        let module = self.externs[library].module;
        let mut ty = self.written(ast, &TypeScope::module(module));
        if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
            self.no_value(ast.span, ty, "a constant");
            ty = TypeTable::ERROR;
        }
        self.border(library, ty, At::Result, ast.span);
        self.program.funcs[id].ret = ty;
        if let Some(def) = self.funcs[id].def {
            self.index.definitions[def].meaning = Meaning::Type(ty);
        }
        self.funcs[id].sig = Some(Arc::new(Sig {
            name: name.name,
            generics: Vec::new(),
            params: Vec::new(),
            this: None,
            ret: ty,
            is_async: false,
        }));
        // These languages take an expression that gives the function.
        let foreign = match self.externs[library].lang {
            Some(Lang::Js) => Some(format!("() => module.{}", name.name)),
            Some(Lang::Rust) => Some(format!("|| {}", name.name)),
            _ => None,
        };
        ExternFunc {
            func: id,
            foreign,
            outs: Vec::new(),
            memory: Vec::new(),
            keeps: Vec::new(),
            is_const: true,
        }
    }

    fn foreign_struct(&mut self, library: ExternId, id: StructId) {
        let ast = self.structs[id].ast;
        if let (Some(first), Some(last)) = (ast.generics.first(), ast.generics.last()) {
            self.report(Diagnostic::error(
                "extern.type",
                first.name.span.to(last.name.span),
                "a struct of a library has no type parameters",
            ));
            return;
        }
        for (i, field) in ast.fields.iter().enumerate() {
            let Some(ty) = self.program.structs[id].fields.get(i).map(|f| f.ty) else {
                continue;
            };
            let at = field.ty.span;
            self.border(library, ty, At::Field, at);
        }
    }

    /// The cases of an enum of C are names of the header, and nothing else is in it.
    fn foreign_enum(&mut self, library: ExternId, id: EnumId) {
        let Some(ast) = self.enums[id].ast else {
            return;
        };
        let lang = self.externs[library].lang;
        if let Some(lang) = lang.filter(|lang| *lang != Lang::C) {
            let message = format!(
                "only a block of C can have an enum, and this one is for {}",
                lang.name()
            );
            self.report(
                Diagnostic::error("extern.type", ast.name.span, message)
                    .note("declare the enum outside of the block"),
            );
            return;
        }
        if let (Some(first), Some(last)) = (ast.generics.first(), ast.generics.last()) {
            let span = first.name.span.to(last.name.span);
            let message = "an enum of a library has no type parameters";
            self.report(Diagnostic::error("extern.type", span, message));
        }
        if ast.cases.is_empty() {
            let message = format!("`{}` has no cases", ast.name.name);
            self.report(Diagnostic::error("extern.type", ast.name.span, message));
        }
        for case in &ast.cases {
            if let (Some(first), Some(last)) = (case.payload.first(), case.payload.last()) {
                let span = first.ty.span.to(last.ty.span);
                let message = "a case of C is a number, so it holds nothing";
                self.report(Diagnostic::error("extern.type", span, message));
            }
        }
        let number = ast.cases.iter().find_map(|case| case.number.as_ref());
        let written = ast.number_type.as_ref().map(|ty| ty.span);
        if let Some(span) = written.or(number.map(|number| number.span)) {
            let message = "the numbers of this enum come from the header";
            self.report(Diagnostic::error("extern.type", span, message).note(
                "a case has the name that it has there, or that name in quotes: `case ok = \"SQLITE_OK\"`",
            ));
        }
        if let Some(member) = ast.members.first() {
            let span = member.name().span;
            let message = "an enum of a library only has cases";
            let note = format!(
                "add it outside of the block, with `extend {} {{ … }}`",
                ast.name.name
            );
            self.report(Diagnostic::error("extern.type", span, message).note(note));
        }
    }

    /// Reports a type that can't cross the border to the language of a library.
    fn border(&mut self, library: ExternId, ty: TyId, at: At, span: Span) {
        let info = &self.externs[library];
        let Some(lang) = info.lang else {
            return;
        };
        if let Err(refused) = self.crosses(lang, ty, at, Some(info.known())) {
            self.refuse(lang, ty, at, span, refused);
        }
    }

    fn refuse(&mut self, lang: Lang, ty: TyId, at: At, span: Span, refused: Refused) {
        let shown = self.show(ty);
        let name = lang.name();
        let mut message = match at {
            At::Result => format!("{name} can't give a `{shown}` to a program"),
            At::Field => format!("a struct of {name} can't hold a `{shown}`"),
            _ => format!("{name} can't be given a `{shown}`"),
        };
        if refused.part != self.underlying(ty) {
            let part = self.show(refused.part);
            message = format!("{message}, because of the `{part}` in it");
        }
        self.report(Diagnostic::error("extern.type", span, message).note(refused.why));
    }

    /// The type of functions that a function of JavaScript gives, also one that can be missing or fail.
    fn given_function(&self, library: ExternId, ret: TyId) -> Option<TyId> {
        if self.externs[library].lang != Some(Lang::Js) {
            return None;
        }
        let inner = match self.kind(self.underlying(ret)) {
            Ty::Enum(id, args) if self.lang.result == Some(*id) => match args[..] {
                [ok, error] if *self.kind(self.underlying(error)) == Ty::Str => ok,
                _ => ret,
            },
            _ => ret,
        };
        let inner = self.below_optionals(inner);
        matches!(self.kind(inner), Ty::Func { .. }).then_some(inner)
    }

    /// A function from JavaScript is a value like others: its garbage collector looks after it. But whoever calls a function value with a
    /// result counts on it having no effects, so somebody has to promise this.
    fn border_of_given(
        &mut self,
        library: ExternId,
        ret: TyId,
        given: TyId,
        ast: &'a ast::Func,
        span: Span,
    ) {
        let lang = Lang::Js;
        let structs = Some(self.externs[library].known());
        // What it gets and gives crosses as it does for a function that is an argument.
        if let Err(refused) = self.crosses(lang, given, At::Argument, structs) {
            return self.refuse(lang, ret, At::Result, span, refused);
        }
        let Ty::Func { is_async, .. } = *self.kind(given) else {
            return;
        };
        if !is_async && (ast.is_pure || self.is_action(given)) {
            return;
        }
        let shown = self.show(given);
        let (message, note) = if is_async {
            (
                format!("JavaScript can't give an `{shown}` to a program"),
                "make the function a handle, and declare an `async func` that calls it".to_string(),
            )
        } else {
            (
                format!("nothing promises that this `{shown}` has no effects"),
                format!(
                    "calling a function value with a result never counts as an effect. If `{0}` and what it gives do nothing else, write `pure func {0}`. If not, make the function a handle, and declare another one that calls it",
                    ast.name.name
                ),
            )
        };
        self.report(Diagnostic::error("extern.type", span, message).note(note));
    }

    /// `out db: Database?`
    fn out_param(&mut self, library: ExternId, param: &'a ast::Param, ty: TyId, at: Span) {
        if let Some(default) = &param.default {
            self.report(Diagnostic::error(
                "extern.out",
                default.span,
                "nobody passes an `out` parameter, so it has no default",
            ));
        }
        let word = self.out_word(param);
        let info = &self.externs[library];
        let Some(lang) = info.lang else {
            return;
        };
        if lang != Lang::C {
            self.report(
                Diagnostic::error(
                    "extern.out",
                    word,
                    format!(
                        "`out` is for functions of C, and this one is written in {}",
                        lang.name()
                    ),
                )
                .note(
                    "what a function gives is its result; several values are a tuple or a struct",
                ),
            );
            return;
        }
        let base = self.underlying(ty);
        let is_handle = |ty: TyId| {
            matches!(self.kind(ty), Ty::Opaque(_))
                && self
                    .crosses(lang, ty, At::Result, Some(info.known()))
                    .is_ok()
        };
        let fits = match self.kind(base) {
            Ty::Error | Ty::Bool | Ty::Char | Ty::Int(_) | Ty::Float | Ty::Float32 => true,
            Ty::Dim(_) | Ty::Color => true,
            Ty::Enum(id, _) => info.enums.contains(id),
            Ty::Optional(inner) => match self.kind(self.underlying(*inner)) {
                Ty::Enum(id, _) => info.enums.contains(id),
                _ => is_handle(self.underlying(*inner)),
            },
            Ty::Opaque(_) => is_handle(base),
            Ty::Struct(id, _) => info.structs.contains(id),
            _ => false,
        };
        let fits = fits || self.kept(lang, ty).is_some();
        if !fits {
            let shown = self.show(ty);
            self.report(
                Diagnostic::error(
                    "extern.out",
                    at,
                    format!("a function of C can't write a `{shown}` to a place that it is given"),
                )
                .note(
                    "`out` is for a number, a `bool`, a `char`, a `string`, a list of numbers, a handle, or a struct or an enum of this block",
                ),
            );
        }
    }

    /// `out` before a parameter.
    pub fn out_word(&self, param: &ast::Param) -> Span {
        let name = param.name.span;
        let text = &self.project.sources.file(name.file).text;
        let before = text[..name.start as usize].trim_end();
        let start = before.len().saturating_sub(3);
        word_at(Span::new(name.file, start as u32, name.end), "out")
    }

    /// `close: sqlite3_close` or `cancel: sqlite3_interrupt`
    fn handle_function(
        &mut self,
        library: ExternId,
        decl: OpaqueDeclId,
        opaque: OpaqueId,
        name: Ident,
        purpose: Purpose,
    ) {
        if name.name == Symbol::EMPTY {
            return;
        }
        let code = match purpose {
            Purpose::Close => "extern.close",
            Purpose::Cancel => "extern.cancel",
        };
        let lang = self.externs[library].lang;
        if purpose == Purpose::Cancel
            && let Some(lang) = lang.filter(|lang| !matches!(lang, Lang::C | Lang::Rust))
        {
            let message = format!(
                "only calls of C and Rust run beside the program, and this block is for {}",
                lang.name()
            );
            self.report(Diagnostic::error(code, name.span, message));
            return;
        }
        let handle = self.opaque_decls[decl].name;
        let info = &self.externs[library];
        let is_const = info.funcs.iter().any(
            |(_, declared)| matches!(declared, Declared::Const(of, _) if of.name == name.name),
        );
        let of_block = info
            .funcs
            .iter()
            .filter_map(|(id, declared)| match declared {
                Declared::Func(ast, _) => Some((*id, *ast)),
                Declared::Const(..) => None,
            });
        let of_block: Vec<(FuncId, &ast::Func)> = of_block.collect();
        let ty = self.opaque(decl, Vec::new());
        let closes = |c: &Self, id: FuncId, ast: &ast::Func| {
            let of = &c.program.funcs[id];
            ast.params.len() == 1
                && of.params == 1
                && !of.is_async
                && of.locals.raw[0].ty == ty
                && (purpose == Purpose::Close || of.ret == TypeTable::VOID)
        };
        let found = of_block.iter().find(|(_, ast)| ast.name.name == name.name);
        let Some((id, ast)) = found.copied() else {
            let mut diagnostic = Diagnostic::error(
                code,
                name.span,
                match (is_const, purpose) {
                    (true, Purpose::Close) => format!(
                        "`{}` is a constant, and a handle is closed by a function",
                        name.name
                    ),
                    (true, Purpose::Cancel) => {
                        format!("`{}` is a constant, and a function ends calls", name.name)
                    }
                    _ => format!("this block has no function `{}`", name.name),
                },
            );
            let fitting = of_block.iter().filter(|(id, ast)| closes(self, *id, ast));
            let fitting: Vec<&str> = fitting.map(|(_, ast)| ast.name.name.as_str()).collect();
            let better = similar(name.name.as_str(), fitting.iter().copied());
            let only = match fitting[..] {
                [one] => Some(one),
                _ => None,
            };
            match better.or(only) {
                Some(better) => {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("use `{better}`"),
                        name.span,
                        better,
                    );
                }
                None if is_const => {}
                None => {
                    diagnostic = diagnostic.note(format!(
                        "declare it next to the type: `func {}(value: {handle})`",
                        name.name
                    ));
                }
            }
            self.report(diagnostic);
            return;
        };
        if let Some(def) = self.funcs[id].def {
            self.index.refer(name.span, def);
        }
        if closes(self, id, ast) {
            let of = &mut self.program.opaques[opaque];
            match purpose {
                Purpose::Close => of.close = Some(id),
                Purpose::Cancel if of.close == Some(id) => {
                    let message = format!(
                        "`{}` closes the handle, and the call that it should end still has it",
                        name.name
                    );
                    self.report(Diagnostic::error(code, name.span, message));
                }
                Purpose::Cancel => of.cancel = Some(id),
            }
            return;
        }
        if purpose == Purpose::Cancel {
            let message = format!(
                "`{}` can't end calls with a `{handle}`: it must have this handle as its only parameter, and give nothing",
                name.name
            );
            self.report(
                Diagnostic::error(code, name.span, message)
                    .label(ast.name.span, "declared here")
                    .note("it is called from another thread, while a call with the handle runs whose result nobody wants any more"),
            );
            return;
        }
        let of = &self.program.funcs[id];
        let message = if of.is_async {
            format!(
                "`{}` is `async`, and nothing waits when a handle is closed",
                name.name
            )
        } else {
            format!("`{}` can't close a `{handle}`", name.name)
        };
        self.report(
            Diagnostic::error("extern.close", name.span, message)
                .label(ast.name.span, "declared here")
                .note(format!(
                    "the function takes one `{handle}` and nothing else; it is called when nobody has the handle any more"
                )),
        );
    }

    /// Whether a function only reads a constant of a library.
    pub fn is_foreign_const(&self, func: FuncId) -> bool {
        match self.program.funcs[func].body {
            FuncBody::Extern(library, index) => {
                self.program.externs[library].funcs[index as usize].is_const
            }
            _ => false,
        }
    }
}
