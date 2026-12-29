//! The heads of functions: type parameters, parameters, result, `needs` and the words before `func`.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{FuncBody, FuncId, GenericParam, Local, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident};

use crate::checker::Checker;
use crate::decl::{Def, ModuleId, Need, Needed, Owner, ParamSig, Sig};
use crate::syms::sym;
use crate::types::{TypeScope, Wanted};

impl<'a> Checker<'a> {
    /// Resolves the head of a function. `outer` are the type parameters that it gets from its type, trait or service, and
    /// `this` is the type of `self`.
    pub(super) fn function(
        &mut self,
        id: FuncId,
        scope: &TypeScope,
        outer: &[GenericParam],
        this: Option<TyId>,
    ) {
        let info = &self.funcs[id];
        let ast = info.source.func().expect("written as a function");
        self.modifiers(id, ast);
        self.lending(id, ast);
        let from = self.obligations.len();
        let (own, names) = self.generics(&ast.generics, scope);
        let mut generics = outer.to_vec();
        generics.extend(own);
        let scope = TypeScope {
            module: scope.module,
            names: names.clone(),
            this: scope.this,
            of: scope.of,
        };
        self.bounds(&ast.generics, &mut generics, &scope);

        let func = &mut self.program.funcs[id];
        if let Some(this) = this {
            func.locals.push(Local {
                name: sym().self_,
                ty: this,
                mutable: ast.is_mutating,
                span: ast.name.span,
            });
            func.inout_self = ast.is_mutating;
        }
        let mut params = Vec::with_capacity(ast.params.len());
        for (i, param) in ast.params.iter().enumerate() {
            self.behind_at = self.may_be_behind(id, ast, param);
            let sig = self.param(&ast.params[..i], &ast.generics, param, &scope);
            self.behind_at = None;
            if param.is_out {
                self.no_out(param);
            }
            if param.is_kept {
                self.no_keep(param);
            }
            self.program.funcs[id].locals.push(Local {
                name: param.name.name,
                ty: sig.ty,
                mutable: param.is_mutating,
                span: param.name.span,
            });
            params.push(sig);
        }
        let own = usize::from(this.is_some());
        self.takes_views_of(id, &ast.params, &params, own, scope.module);
        let ret = match &ast.ret {
            Some(ty) => self.written(ty, &scope),
            None => TypeTable::VOID,
        };
        self.settle(from, &mut generics);
        let needs = ast
            .needs_span
            .is_some()
            .then(|| self.needs(&ast.needs, scope.module));

        let full_name = self.program.funcs[id].name;
        let func = &mut self.program.funcs[id];
        func.params = func.locals.len() as u32;
        func.defaults = vec![None; func.locals.len()];
        func.generics = generics.clone();
        func.ret = ret;
        func.is_async = ast.is_async;
        if ast.is_intrinsic {
            func.body = FuncBody::Intrinsic(intrinsic_name(full_name));
        }
        let info = &mut self.funcs[id];
        info.needs = needs;
        // The intermediate representation has no contexts outside of components, so their values are arguments.
        for context in info.contexts() {
            let of = &self.program.contexts[context];
            let (name, ty) = (of.name, of.ty);
            let func = &mut self.program.funcs[id];
            func.locals.push(Local {
                name,
                ty,
                mutable: false,
                span: ast.name.span,
            });
            func.params += 1;
            func.defaults.push(None);
        }
        let info = &mut self.funcs[id];
        info.names = names;
        info.sig = Some(Arc::new(Sig {
            name: ast.name.name,
            generics,
            params,
            this,
            ret,
            is_async: ast.is_async,
        }));
    }

    /// Reports `out` outside of an `extern` block.
    fn no_out(&mut self, param: &'a ast::Param) {
        let word = self.out_word(param);
        let whole = Span::new(word.file, word.start, param.name.span.start);
        self.report(
            Diagnostic::error(
                "extern.out",
                word,
                "`out` is for functions of C that write to a place, in an `extern c` block",
            )
            .note("a function gives what it finds out as its result; several values are a tuple")
            .fix(FixStatus::Likely, "remove `out`", whole, ""),
        );
    }

    /// Resolves a parameter. `before` are those before it.
    pub(super) fn param(
        &mut self,
        before: &'a [ast::Param],
        generics: &[ast::Generic],
        param: &'a ast::Param,
        scope: &TypeScope,
    ) -> ParamSig {
        self.param_name(before, generics, param.name);
        let before = std::mem::replace(&mut self.allows_views, true);
        let mut ty = match &param.ty {
            Some(ty) => self.written(ty, scope),
            None => TypeTable::ERROR,
        };
        self.allows_views = before;
        if matches!(ty, TypeTable::VOID | TypeTable::NEVER) {
            self.no_value(param.name.span, ty, "a parameter");
            ty = TypeTable::ERROR;
        }
        ParamSig {
            name: if param.name.name == sym().underscore {
                Symbol::EMPTY
            } else {
                param.name.name
            },
            ty,
            is_mutating: param.is_mutating,
            has_default: param.default.is_some(),
            span: param.name.span,
        }
    }

    fn param_name(&mut self, before: &[ast::Param], generics: &[ast::Generic], name: Ident) {
        if name.name == sym().underscore || name.name == Symbol::EMPTY {
            return;
        }
        self.check_reserved(name);
        let params = before.iter().map(|p| p.name);
        let first = params
            .chain(generics.iter().map(|g| g.name))
            .find(|other| other.name == name.name);
        if let Some(first) = first {
            self.report(
                Diagnostic::error(
                    "function.duplicate_parameter",
                    name.span,
                    format!("there are two parameters with the name `{}`", name.name),
                )
                .label(first.span, "the first one is here"),
            );
        }
    }

    /// The services and contexts in `needs { … }`.
    pub fn needs(&mut self, names: &[Ident], module: ModuleId) -> Vec<Need> {
        let mut needs: Vec<Need> = Vec::with_capacity(names.len());
        for name in names {
            if let Some(first) = needs.iter().find(|n| n.name.name == name.name) {
                let first = first.name.span;
                self.report(
                    Diagnostic::error(
                        "name.duplicate",
                        name.span,
                        format!("`{}` is needed twice", name.name),
                    )
                    .label(first, "the first time here"),
                );
                continue;
            }
            self.names_here(name.span, module, Wanted::Need);
            let what = match self.need(module, name.name) {
                None => {
                    self.unknown_name(*name, module, Wanted::Need, &[], None);
                    Needed::Error
                }
                Some(entry) => {
                    if let Some(def) = self.definition_of(entry.def) {
                        self.index.refer(name.span, def);
                    }
                    match entry.def {
                        Def::Service(id) => Needed::Service(id),
                        Def::Context(id) => Needed::Context(id),
                        Def::Error => Needed::Error,
                        other => {
                            let what = self.what(other);
                            let mut diagnostic = Diagnostic::error(
                                "name.unknown",
                                name.span,
                                format!("`{}` is {what}, not a service or context", name.name),
                            );
                            // Types that are built in are declared nowhere.
                            if !entry.span.is_empty() {
                                diagnostic = diagnostic.label(entry.span, "declared here");
                            }
                            self.report(diagnostic);
                            Needed::Error
                        }
                    }
                }
            };
            needs.push(Need {
                name: *name,
                what,
                used: what == Needed::Error,
            });
        }
        needs
    }

    pub(crate) fn modifiers(&mut self, id: FuncId, ast: &'a ast::Func) {
        let info = &self.funcs[id];
        let of_type = matches!(info.owner, Owner::Extend(_) | Owner::Trait(_));
        let is_std = self.modules[info.module].is_std;
        let word = |word: &str| self.modifier_span(ast, word);
        let mut wrong: Vec<(Span, String)> = Vec::new();
        let place = match info.owner {
            Owner::Service(_) => "a function of a service",
            Owner::Component(comp) => match self.comp_word(comp) {
                "service" => "a function of a service",
                _ => "a function of a component",
            },
            Owner::Extern(_) => "a function of a library",
            _ => "a function of a module",
        };
        if ast.is_static && !of_type {
            wrong.push((
                word("static"),
                format!("`static` is for functions of a type, and this is {place}"),
            ));
        }
        if ast.is_mutating && !of_type {
            wrong.push((
                word("mutating"),
                format!("`mutating` is for functions of a type, and this is {place}"),
            ));
        }
        if ast.is_mutating && of_type {
            if ast.is_static {
                wrong.push((
                    word("static"),
                    "a `static` function has no `self` that it could change".into(),
                ));
            }
            if ast.is_async {
                wrong.push((
                    word("async"),
                    "a `mutating` function can't wait, because its value could be changed by others meanwhile".into(),
                ));
            }
            if let Some(needs) = ast.needs_span {
                wrong.push((
                    needs,
                    "a `mutating` function only changes its value, so it can't have `needs`".into(),
                ));
            }
        }
        if ast.is_const {
            let why = match info.owner {
                Owner::Trait(_) => Some("each type decides itself what a function of a trait does"),
                Owner::Service(_) | Owner::Component(_) => {
                    Some("a `const` function is computed before there is an instance")
                }
                Owner::Extern(_) => Some("a library is only there when the program runs"),
                _ if ast.is_async => Some("nothing can wait while the program is checked"),
                _ if ast.is_mutating => Some("a constant has no variable that could change"),
                _ => None,
            };
            if let Some(why) = why {
                let of = match info.owner {
                    Owner::Trait(_) => "a function of a trait",
                    _ if of_type && ast.is_async => "an `async` function",
                    _ if ast.is_mutating && of_type => "a `mutating` function",
                    Owner::Module | Owner::Theme(_) => "an `async` function",
                    _ => place,
                };
                wrong.push((word("const"), format!("{of} can't be `const`: {why}")));
            }
        }
        if ast.is_pure && !matches!(info.owner, Owner::Extern(_)) {
            wrong.push((
                word("pure"),
                "`pure` is for functions of an `extern` block; every other function without `needs` is pure anyway".into(),
            ));
        }
        if ast.is_intrinsic && !is_std {
            self.is_reserved(ast.name.span);
        }
        for (span, message) in wrong {
            let text = &self.project.sources.file(span.file).text;
            let after = &text[span.end as usize..];
            let space = after.len() - after.trim_start_matches(' ').len();
            let whole = Span::new(span.file, span.start, span.end + space as u32);
            let shown = self.text(span).split(' ').next().unwrap_or("").to_string();
            let diagnostic = Diagnostic::error("function.modifier", span, message);
            self.report(diagnostic.fix(FixStatus::Likely, format!("remove `{shown}`"), whole, ""));
        }
    }

    /// `intrinsic` in a program, before the name of what is declared.
    pub fn is_reserved(&mut self, name: Span) {
        let before = &self.project.sources.file(name.file).text[..name.start as usize];
        let word = before.rfind("intrinsic").map_or(name, |start| {
            let end = start + "intrinsic".len();
            Span::new(name.file, start as u32, end as u32)
        });
        self.report(Diagnostic::error(
            "syntax.reserved",
            word,
            "what is `intrinsic` is part of the compiler, so only the standard library has it",
        ));
    }

    /// Where a modifier of a function stands.
    pub fn modifier_span(&self, ast: &ast::Func, word: &str) -> Span {
        let head = Span::new(ast.span.file, ast.span.start, ast.name.span.start);
        let text = self.text(head);
        let mut from = 0;
        while let Some(at) = text[from..].find(word) {
            let start = from + at;
            let end = start + word.len();
            let separate = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '_');
            if separate(text[..start].chars().next_back()) && separate(text[end..].chars().next()) {
                return Span::new(
                    head.file,
                    head.start + start as u32,
                    head.start + end as u32,
                );
            }
            from = end;
        }
        ast.name.span
    }
}

/// `list.push` for `List.push`
pub(crate) fn intrinsic_name(full: Symbol) -> Symbol {
    Symbol::new(&full.as_str().to_ascii_lowercase())
}
