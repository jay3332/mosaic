//! Kernels, chapter 17 of the specification: a function with a simple definition, and faster versions that give the same.
//!
//! A kernel becomes a [`Kernel`] and several functions: the one that callers see, whose body is the kernel, and one for its
//! `reference`, each `impl`, and the condition after `keep if`. Those are checked like all other functions.

use std::sync::Arc;

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::opt::evaluate::{Evaluator, Outcome};
use mosaic_ir::{
    Code, Const, ExprKind, FuncBody, FuncId, GlobalId, IntTy, Kernel, KernelId, Local, OnCard, Ty,
    TyId, TypeTable, Verify,
};
use mosaic_syntax::ast::{self, Ident};

use crate::checker::{Checker, Mention};
use crate::consts::STEPS;
use crate::decl::{FuncInfo, ModuleId, Owner, ParamSig, Sig, Source, TypeDef};
use crate::effects::{Effect, EffectKind};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, Meaning};
use crate::members::Env;
use crate::syms::sym;
use crate::text::similar;
use crate::types::TypeScope;

/// The names that can stand after `impl`. All but the first work on lanes.
const TARGETS: [&str; 6] = ["portable", "simd", "avx2", "sse4", "neon", "wasm_simd"];

/// What the text of a program says about a kernel, next to [`Kernel`].
#[derive(Clone)]
pub(crate) struct KernelInfo<'a> {
    pub ast: &'a ast::Kernel,
    pub module: ModuleId,
    pub def: DefinitionId,
    /// The definitions of its parameters, which all versions share.
    pub params: Vec<DefinitionId>,
    /// The number after `sampled`, with its place. It is known when all constants are.
    samples: Option<(Code, Span)>,
}

/// The kernels of a program.
#[derive(Clone, Default)]
pub(crate) struct Kernels<'a> {
    pub all: IndexVec<KernelId, KernelInfo<'a>>,
    /// The functions behind `f.over(…)`: for a kernel, and which of its parameters get a list.
    pub overs: Map<(KernelId, Vec<bool>), FuncId>,
}

impl<'a> Checker<'a> {
    /// Makes room for a kernel and its functions. Gives the function that callers see.
    pub fn new_kernel(
        &mut self,
        ast: &'a ast::Kernel,
        module: ModuleId,
        def: DefinitionId,
        exported: bool,
    ) -> FuncId {
        let id = self.program.kernels.next_id();
        let info = FuncInfo {
            source: Source::Kernel(ast),
            def: Some(def),
            exported,
            ..FuncInfo::made(module, Owner::Module, Arc::from([]))
        };
        let func = self.new_func(ast.name.name, ast.name.span, info);
        self.program.funcs[func].body = FuncBody::Kernel(id);
        self.index.definitions[def].meaning = Meaning::Func(func);
        let mut version = |name: &str, span: Span, source: Source<'a>| {
            let info = FuncInfo {
                source,
                ..FuncInfo::made(module, Owner::Module, Arc::from([]))
            };
            let name = format!("{}.{name}", ast.name.name);
            self.new_func(Symbol::new(&name), span, info)
        };
        let source = match &ast.reference {
            Some(code) => Source::Version(id, code),
            // Reported by the parser.
            None => Source::None,
        };
        let reference = version("reference", ast.name.span, source);
        let impls = ast.impls.iter().map(|(name, code)| {
            let func = version(name.name.as_str(), name.span, Source::Version(id, code));
            (name.name, func)
        });
        let impls = impls.collect();
        let keep = ast
            .keep
            .as_ref()
            .map(|keep| version("keep", keep.span, Source::Keep(keep)));
        // What it does is what its reference does.
        let span = ast.name.span;
        let info = &mut self.funcs[func];
        info.uses.push((Mention::Func(reference), span));
        info.effects.push(Effect {
            kind: EffectKind::Call(reference),
            span,
        });
        self.program.kernels.push(Kernel {
            func,
            reference,
            impls,
            card: ast.gpu.map(|gpu| OnCard {
                span: gpu.span,
                within: None,
            }),
            verify: Verify::Exhaustive,
            keep,
        });
        self.kernels.all.push(KernelInfo {
            ast,
            module,
            def,
            params: Vec::new(),
            samples: None,
        });
        func
    }

    /// Resolves the heads of all kernels, and gives them to their versions.
    pub fn kernel_signatures(&mut self) {
        for id in self.kernels.all.indices_from(self.known.kernels) {
            self.kernel_signature(id);
        }
    }

    fn kernel_signature(&mut self, id: KernelId) {
        let KernelInfo {
            ast, module, def, ..
        } = self.kernels.all[id];
        let scope = TypeScope::module(module);
        let mut params = Vec::with_capacity(ast.params.len());
        for (i, param) in ast.params.iter().enumerate() {
            self.no_lending(param, "a kernel");
            let mut sig = self.param(&ast.params[..i], &[], param, &scope);
            if let Some(written) = &param.ty {
                sig.ty = self.kernel_type(sig.ty, written, "a parameter");
            }
            let def = self
                .index
                .define_param(param.name.name, param.name.span, sig.ty, Some(def));
            self.kernels.all[id].params.push(def);
            params.push(sig);
        }
        let ret = self.written(&ast.ret, &scope);
        let ret = if matches!(ret, TypeTable::VOID | TypeTable::NEVER) {
            self.no_value(ast.ret.span, ret, "the result of a kernel");
            TypeTable::ERROR
        } else {
            self.kernel_type(ret, &ast.ret, "the result")
        };

        let Kernel {
            func,
            reference,
            ref impls,
            keep,
            ..
        } = self.program.kernels[id];
        let impls: Vec<FuncId> = impls.iter().map(|(_, f)| *f).collect();
        self.set_head(func, &params, ret);
        self.set_head(reference, &params, ret);
        self.kernel_impls(ast, &impls, &params, ret);
        if let Some(keep) = keep {
            let span = self.program.funcs[keep].span;
            let func = &mut self.program.funcs[keep];
            func.locals.push(Local {
                name: sym().self_,
                ty: TypeTable::RATIO,
                mutable: false,
                span,
            });
            (func.params, func.defaults) = (1, vec![None]);
            func.ret = TypeTable::BOOL;
        }
        self.kernel_is_verified(id, &params);
    }

    /// Gives a function parameters and a result.
    fn set_head(&mut self, id: FuncId, params: &[ParamSig], ret: TyId) {
        let func = &mut self.program.funcs[id];
        func.locals = params
            .iter()
            .map(|p| Local {
                name: p.name,
                ty: p.ty,
                mutable: false,
                span: p.span,
            })
            .collect();
        func.params = params.len() as u32;
        func.defaults = vec![None; params.len()];
        func.ret = ret;
        let name = func.name;
        self.funcs[id].sig = Some(Arc::new(Sig {
            name,
            generics: Vec::new(),
            params: params.to_vec(),
            this: None,
            ret,
            is_async: false,
        }));
    }

    /// The type, unless a kernel can't have it.
    fn kernel_type(&mut self, ty: TyId, written: &ast::Type, what: &str) -> TyId {
        if self.has_error(ty) {
            return ty;
        }
        let Some(bad) = self.not_comparable(ty, &mut Vec::new()) else {
            return ty;
        };
        let why = match self.kind(bad) {
            Ty::View | Ty::ScenePart | Ty::ViewRef => "a view",
            Ty::Opaque(_) => "a handle",
            _ => "a function",
        };
        let shown = self.show(ty);
        let holds = if bad == ty { "is" } else { "contains" };
        self.report(
            Diagnostic::error(
                "kernel.type",
                written.span,
                format!("{what} of a kernel can't be a `{shown}`, which {holds} {why}"),
            )
            .note("the versions of a kernel are compared by their results, so it takes and gives only plain values"),
        );
        TypeTable::ERROR
    }

    /// The part of a type that has no value to compare: a function, a view or something that only foreign code knows.
    fn not_comparable(&mut self, ty: TyId, seen: &mut Vec<TyId>) -> Option<TyId> {
        if seen.contains(&ty) {
            return None;
        }
        seen.push(ty);
        let kind = self.kind(ty);
        if kind.is_view()
            || matches!(
                kind,
                Ty::Func { .. } | Ty::ViewRef | Ty::Task(_) | Ty::Opaque(_)
            )
        {
            return Some(ty);
        }
        let parts = self.parts_of(ty);
        parts.into_iter().find_map(|p| self.not_comparable(p, seen))
    }

    /// The heads of the versions after `impl`.
    fn kernel_impls(
        &mut self,
        ast: &'a ast::Kernel,
        impls: &[FuncId],
        params: &[ParamSig],
        ret: TyId,
    ) {
        let written = ast.params.iter().map(|p| p.ty.as_ref());
        let written: Vec<Option<Span>> = written
            .chain([Some(&ast.ret)])
            .map(|ty| ty.map(|ty| ty.span))
            .collect();
        let types: Vec<TyId> = params.iter().map(|p| p.ty).chain([ret]).collect();
        let lanes: Vec<Option<TyId>> = types.iter().map(|ty| self.lanes_of(*ty)).collect();
        let mut is_reported = false;
        for ((name, body), func) in ast.impls.iter().zip(impls) {
            let is_known = TARGETS.contains(&name.name.as_str());
            if is_known && name.name == TARGETS[0] {
                self.set_head(*func, params, ret);
                continue;
            }
            let mut own: Vec<TyId> = lanes
                .iter()
                .map(|ty| ty.unwrap_or(TypeTable::ERROR))
                .collect();
            if !is_known {
                self.unknown_target(*name, body);
                // Nobody knows what its code works on.
                own.fill(TypeTable::ERROR);
            } else if !is_reported && lanes.contains(&None) {
                is_reported = true;
                self.no_lanes(*name, &types, &lanes, &written);
            }
            let ret = own.pop().expect("the result is the last");
            let params: Vec<ParamSig> = params
                .iter()
                .zip(own)
                .map(|(p, ty)| ParamSig { ty, ..p.clone() })
                .collect();
            self.set_head(*func, &params, ret);
        }
    }

    /// `Lanes<T>` for a type that lanes hold, or for the base of a refinement type.
    fn lanes_of(&mut self, ty: TyId) -> Option<TyId> {
        let base = self.underlying(ty);
        if base == TypeTable::ERROR {
            return Some(base);
        }
        let holds = matches!(
            self.kind(base),
            Ty::Bool | Ty::Int(IntTy::U8 | IntTy::I16 | IntTy::I32) | Ty::Float32
        );
        let lanes = self.lang.lanes?;
        holds.then(|| self.applied(TypeDef::Opaque(lanes), vec![base]))
    }

    fn no_lanes(
        &mut self,
        name: Ident,
        types: &[TyId],
        lanes: &[Option<TyId>],
        written: &[Option<Span>],
    ) {
        let mut wrong = lanes.iter().zip(types).zip(written);
        let mut labels = Vec::new();
        let mut first = None;
        for ((_, ty), span) in wrong.by_ref().filter(|((lanes, _), _)| lanes.is_none()) {
            let shown = self.show(*ty);
            if let Some(span) = span {
                labels.push((*span, format!("a lane can't hold a `{shown}`")));
            }
            first.get_or_insert(shown);
        }
        let first = first.unwrap_or_default();
        let mut diagnostic = Diagnostic::error(
            "kernel.lanes",
            name.span,
            format!(
                "`impl {}` works on lanes, and they don't hold a `{first}`",
                name.name
            ),
        );
        for (span, text) in labels {
            diagnostic = diagnostic.label(span, text);
        }
        self.report(diagnostic.note(
            "lanes hold `bool`, `uint8`, `int16`, `int` or `float32`; `impl portable` works on one set of values of any type",
        ));
    }

    fn unknown_target(&mut self, name: Ident, body: &ast::FuncBody) {
        if name.name == Symbol::EMPTY {
            return;
        }
        let end = match body {
            ast::FuncBody::Expr(e) => e.span.end,
            ast::FuncBody::Block(block) => block.span.end,
        };
        if name.name == "gpu" {
            let rest = Span::new(name.span.file, name.span.end, end);
            self.report(
                Diagnostic::error(
                    "kernel.target",
                    name.span,
                    "`impl gpu` has no code of its own",
                )
                .note("what runs on a graphics card is made from the reference")
                .fix(FixStatus::Likely, "leave the code out", rest, ""),
            );
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "kernel.target",
            name.span,
            format!("there is no kind of processor called `{}`", name.name),
        );
        let meant = match name.name.as_str() {
            "sse" | "sse4_1" | "sse41" => Some("sse4"),
            "avx" => Some("avx2"),
            "wasm" | "wasm_simd128" | "simd128" => Some("wasm_simd"),
            "lanes" | "vector" => Some("simd"),
            text => similar(text, TARGETS),
        };
        let is_card =
            ["cuda", "metal", "vulkan", "webgpu", "wgsl", "card"].contains(&name.name.as_str());
        diagnostic = match meant {
            _ if is_card => diagnostic
                .note("`impl gpu` is for every graphics card, and made from the reference")
                .fix(
                    FixStatus::Likely,
                    "use `impl gpu`, without code",
                    Span::new(name.span.file, name.span.start, end),
                    "gpu",
                ),
            Some(meant) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{meant}`"),
                name.span,
                meant,
            ),
            None => diagnostic.note(
                "after `impl` stands `portable` for any processor, or `simd`, `avx2`, `sse4`, `neon` or `wasm_simd` for code that works on lanes. `impl gpu` without code is for graphics cards",
            ),
        };
        self.report(diagnostic);
    }

    /// Reports versions of kernels that call their kernel, whose results would follow from themselves.
    pub fn kernels_in_themselves(&mut self) {
        for id in (0..self.kernels.all.len()).map(|i| KernelId(i as u32)) {
            let kernel = &self.program.kernels[id];
            let versions = kernel.impls.iter().map(|(_, func)| *func);
            for version in std::iter::once(kernel.reference)
                .chain(versions)
                .collect::<Vec<_>>()
            {
                let kernel = self.program.kernels[id].func;
                let mut calls = Vec::new();
                self.each_call(version, &mut calls);
                let mut seen = Set::default();
                let found = calls
                    .into_iter()
                    .find(|(called, _)| self.leads_to(*called, kernel, &mut seen));
                let Some((called, span)) = found else {
                    continue;
                };
                let name = self.kernels.all[id].ast.name.name;
                let message = if called == kernel {
                    format!("a kernel can't call itself, and this is part of `{name}`")
                } else {
                    let called = self.func_name(called);
                    format!("`{called}` calls `{name}`, and this is part of `{name}`")
                };
                self.report(Diagnostic::error("kernel.itself", span, message).note(
                    "all versions are compared with the reference, which has to say by itself what comes out; a loop can do what a call of itself would",
                ));
            }
        }
    }

    fn leads_to(&self, from: FuncId, to: FuncId, seen: &mut Set<FuncId>) -> bool {
        if from == to {
            return true;
        }
        if !seen.insert(from) {
            return false;
        }
        let mut calls = Vec::new();
        self.each_call(from, &mut calls);
        calls
            .into_iter()
            .any(|(called, _)| self.leads_to(called, to, seen))
    }

    // `verify`

    /// Checks that a kernel with versions says how they are compared, and that one without doesn't.
    fn kernel_is_verified(&mut self, id: KernelId, params: &[ParamSig]) {
        let ast = self.kernels.all[id].ast;
        if ast.impls.is_empty() && ast.gpu.is_none() {
            self.nothing_to_verify(ast);
            return;
        }
        if let Some(within) = &ast.within {
            self.kernel_within(id, within);
        }
        let Some(verify) = &ast.verify else {
            // What is made for cards comes from the reference, so only numbers that cards round are in question.
            if ast.impls.iter().any(|(name, _)| name.name != "gpu") {
                self.not_verified(ast, params);
            }
            return;
        };
        let found = match &verify.kind {
            ast::ExprKind::Name(name) if name == "exhaustive" => Some(Verify::Exhaustive),
            ast::ExprKind::Name(name) if name == "solver" => Some(Verify::Solver),
            // The number comes later.
            _ if sampled(verify).is_some() => Some(Verify::Sampled(1)),
            _ => None,
        };
        match found {
            Some(found) => self.program.kernels[id].verify = found,
            None => self.unknown_way(verify),
        }
    }

    /// `within n`: how far numbers may be off that come from a graphics card.
    fn kernel_within(&mut self, id: KernelId, within: &ast::Expr) {
        if matches!(within.kind, ast::ExprKind::Error) {
            return;
        }
        let units = within.whole_number().and_then(|n| u32::try_from(n).ok());
        let Some(card) = &mut self.program.kernels[id].card else {
            self.report(
                Diagnostic::error(
                    "kernel.verify",
                    within.span,
                    "`within` is only for a kernel with `impl gpu`",
                )
                .note("versions for processors give the same result as the reference, to the last bit"),
            );
            return;
        };
        match units.filter(|units| *units > 0) {
            Some(units) => card.within = Some(units),
            None => self.report(
                Diagnostic::error(
                    "kernel.verify",
                    within.span,
                    "`within` needs a whole number from 1 up",
                )
                .note("it says how many units in the last place of a `float32` a result from a graphics card may be off")
                .fix(FixStatus::Likely, "try 2", within.span, "2"),
            ),
        }
    }

    fn unknown_way(&mut self, verify: &ast::Expr) {
        let name = match &verify.kind {
            ast::ExprKind::Error => return,
            ast::ExprKind::Name(name) => Some(*name),
            ast::ExprKind::Call(call) => match &call.callee.kind {
                ast::ExprKind::Name(name) => Some(*name),
                _ => None,
            },
            _ => None,
        };
        let text = self.text(verify.span);
        let is_sampled = name.is_some_and(|name| name == "sampled");
        let mut diagnostic = Diagnostic::error(
            "kernel.verify",
            verify.span,
            if is_sampled {
                "`sampled` needs how many inputs it tries".to_string()
            } else {
                format!("`{text}` isn't a way to verify a kernel")
            },
        );
        let meant =
            name.and_then(|name| similar(name.as_str(), ["exhaustive", "solver", "sampled"]));
        diagnostic = match meant {
            Some(meant) => {
                let new = if meant == "sampled" {
                    "sampled(10000)"
                } else {
                    meant
                };
                diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `{new}`"),
                    verify.span,
                    new,
                )
            }
            None => diagnostic.note(
                "`exhaustive` tries all inputs, `solver` looks for a proof, and `sampled(10000)` tries that many",
            ),
        };
        self.report(diagnostic);
    }

    fn not_verified(&mut self, ast: &ast::Kernel, params: &[ParamSig]) {
        let (Some((first, _)), Some((_, last))) = (ast.impls.first(), ast.impls.last()) else {
            return;
        };
        let end = match last {
            ast::FuncBody::Expr(e) => e.span.at_end(),
            ast::FuncBody::Block(block) => block.span.at_end(),
        };
        let file = &self.project.sources.file(first.span.file).text;
        let line = file[..first.span.start as usize].rfind('\n');
        let line = &file[line.map_or(0, |at| at + 1)..first.span.start as usize];
        let indent = &line[..line.len() - line.trim_start().len()];
        let few = params
            .iter()
            .try_fold(1u128, |count, p| Some(count * self.count_of_values(p.ty)?))
            .is_some_and(|count| count <= 1 << 32);
        let way = if few { "exhaustive" } else { "sampled(10000)" };
        self.report(
            Diagnostic::error(
                "kernel.unverified",
                first.span,
                format!(
                    "nothing says how `impl {}` is compared with the reference",
                    first.name
                ),
            )
            .note("`verify exhaustive` tries all inputs, `verify solver` looks for a proof, and `verify sampled(10000)` tries that many")
            .fix(
                FixStatus::Likely,
                format!("add `verify {way}`"),
                end,
                format!("\n{indent}verify {way}"),
            ),
        );
    }

    /// How many values the simplest types have.
    fn count_of_values(&self, ty: TyId) -> Option<u128> {
        Some(match self.kind(self.underlying(ty)) {
            Ty::Bool => 2,
            Ty::Int(int) => 1 << int.bits(),
            Ty::Char | Ty::Color | Ty::Float32 => 1 << 32,
            _ => return None,
        })
    }

    fn nothing_to_verify(&mut self, ast: &ast::Kernel) {
        let lines = [("verify", &ast.verify), ("keep", &ast.keep)];
        let lines: Vec<(&str, Span)> = lines
            .iter()
            .filter_map(|(word, e)| {
                let e = e.as_ref()?;
                let text = &self.project.sources.file(e.span.file).text;
                let start = text[..e.span.start as usize].rfind(word)? as u32;
                let within = ast.within.as_ref().filter(|_| *word == "verify");
                let end = within.map_or(e.span.end, |within| within.span.end);
                Some((*word, Span::new(e.span.file, start, end)))
            })
            .collect();
        let Some((_, first)) = lines.first() else {
            return;
        };
        let edits = lines.iter().map(|(_, span)| Edit {
            span: self.with_line(*span),
            text: String::new(),
        });
        let edits = edits.collect();
        let words: Vec<&str> = lines.iter().map(|(word, _)| *word).collect();
        let words = crate::text::list_of_names(words.iter());
        self.report(
            Diagnostic::warning(
                "kernel.nothing_to_verify",
                *first,
                format!(
                    "`{}` has only its reference, so there is nothing for {words} to compare",
                    ast.name.name
                ),
            )
            .fix_edits(FixStatus::Likely, format!("remove {words}"), edits),
        );
    }

    /// A place with the line it is on, if nothing else is there.
    fn with_line(&self, span: Span) -> Span {
        let text = &self.project.sources.file(span.file).text;
        let before = &text[..span.start as usize];
        let after = &text[span.end as usize..];
        let blank = before.len() - before.trim_end_matches([' ', '\t']).len();
        let start = span.start - blank as u32;
        let is_alone = before[..start as usize].ends_with('\n')
            && after.trim_start_matches([' ', '\t']).starts_with('\n');
        match is_alone {
            // With the end of the line before.
            true => Span::new(span.file, start - 1, span.end),
            false => span,
        }
    }

    /// Checks the number after `sampled`.
    pub fn kernel_samples(&mut self) {
        for id in (0..self.kernels.all.len()).map(|i| KernelId(i as u32)) {
            let KernelInfo { ast, module, .. } = self.kernels.all[id];
            if !self.is_looked_at(module) {
                continue;
            }
            let Some(count) = ast.verify.as_ref().and_then(sampled) else {
                continue;
            };
            let env = Env::module(module);
            let (code, effects, _) = self.constant_code(count, Some(TypeTable::INT), env, None);
            self.kernels.all[id].samples = Some((code, count.span));
            self.sample_effects.push(effects);
        }
    }

    /// Finds the numbers after `sampled`, when all constants are checked.
    pub fn count_samples(&mut self) {
        for effects in std::mem::take(&mut self.sample_effects) {
            self.constant_effects(&effects, "the number of inputs");
        }
        let mut found = Vec::new();
        let mut evaluator: Option<Evaluator<'_>> = None;
        for (id, info) in self.kernels.all.iter_enumerated() {
            let Some((code, span)) = &info.samples else {
                continue;
            };
            let count = match &code.expr.kind {
                ExprKind::Error => continue,
                ExprKind::Const(Const::Int(count)) => (Outcome::Done, Some(*count)),
                _ => {
                    let evaluator = evaluator.get_or_insert_with(|| {
                        let mut new = Evaluator::new(&self.program, STEPS);
                        new.globals((0..self.globals.len()).map(|i| GlobalId(i as u32)));
                        new
                    });
                    evaluator.whole(code)
                }
            };
            found.push((id, *span, count));
        }
        drop(evaluator);
        for (id, span, (outcome, count)) in found {
            let message = match (outcome, count) {
                (Outcome::Done, Some(count)) if count > 0 => {
                    self.program.kernels[id].verify = Verify::Sampled(count as u64);
                    continue;
                }
                (Outcome::Done, Some(count)) => {
                    format!("this tries {count} inputs, and at least one is needed")
                }
                (Outcome::Stops(..), _) => "finding out this number stops the program".to_string(),
                _ => "it can't be found out while compiling what this number is".to_string(),
            };
            self.report(Diagnostic::error("kernel.verify", span, message).fix(
                FixStatus::Likely,
                "try 10000",
                span,
                "10000",
            ));
        }
    }
}

/// What stands in the parentheses of `sampled(…)`.
fn sampled(verify: &ast::Expr) -> Option<&ast::Expr> {
    let ast::ExprKind::Call(call) = &verify.kind else {
        return None;
    };
    let ast::ExprKind::Name(name) = &call.callee.kind else {
        return None;
    };
    let is_plain = name == "sampled" && call.type_args.is_empty() && call.children.is_none();
    match call.args.as_deref() {
        Some(
            [
                ast::Arg {
                    kind:
                        ast::ArgKind::Value {
                            name: None,
                            mode: ast::ArgMode::Plain,
                            value,
                        },
                    ..
                },
            ],
        ) if is_plain => Some(value),
        _ => None,
    }
}
