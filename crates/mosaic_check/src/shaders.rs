//! A `draw` with `pixel` instead of `paint`: a function from a position to a color, which runs on a graphics card.
//!
//! What such a function may use is decided by [`mosaic_shader`], which translates it. Here is what the checker itself has to know: the type
//! of what is behind an effect, which nothing but its last parameter has.

use std::collections::{HashMap, HashSet};

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CompId, CompKind, Expr, ExprKind, FuncBody, FuncId, Local, Program, TyId, TypeTable,
};
use mosaic_shader::{OnStop, Pixel};
use mosaic_syntax::ast::{self, ItemKind};

use crate::checker::Checker;
use crate::comps::ViewTarget;
use crate::decl::{Def, FuncInfo, Owner, TypeParams};
use crate::text::is_inside;

/// How the function of an effect looks, for messages.
const EFFECT: &str = "`func pixel(at: Point, size: Size, behind: Layer) -> Color`";

/// The function that makes a drawing a shader. If there is a `paint`, that one paints, and `pixel` is a function like any other.
pub(crate) fn pixel_of(ast: &ast::Primitive) -> Option<&ast::Func> {
    let named = |name: &str| ast.funcs.iter().find(|func| func.name.name == name);
    named("paint").is_none().then(|| named("pixel")).flatten()
}

impl<'a> Checker<'a> {
    /// The type of what is behind an effect.
    pub fn layer(&mut self) -> Option<TyId> {
        let decl = self.lang.layer?;
        Some(self.opaque(decl, Vec::new()))
    }

    /// The type of a parameter, if that may be `Layer`: in functions of modules, types and drawings, which an effect can call.
    pub fn may_be_behind(&self, id: FuncId, ast: &ast::Func, param: &ast::Param) -> Option<Span> {
        let is_drawing = |comp: CompId| matches!(self.program.comps[comp].kind, CompKind::Draw(_));
        let is_for_effects = match self.funcs[id].owner {
            Owner::Module | Owner::Extend(_) => true,
            Owner::Component(comp) => is_drawing(comp) && ast.name.name != "paint",
            _ => false,
        };
        let is_plain = !ast.is_async && !ast.is_intrinsic && !param.is_out;
        let ty = param
            .ty
            .as_ref()
            .filter(|_| is_for_effects && is_plain && param.default.is_none())?;
        matches!(ty.kind, ast::TypeKind::Named(..)).then_some(ty.span)
    }

    /// The type that `Layer` means at `span`, if that is where an effect or a function that helps it gets what is behind.
    pub fn behind(&mut self, span: Span, def: Def) -> Option<TyId> {
        // Not `List<Layer>`.
        if self.behind_at != Some(span) || !self.is_layer(def) {
            return None;
        }
        self.layer()
    }

    /// Whether this is the `Layer` of the library: a component, whose name is that of the type as well.
    fn is_layer(&self, def: Def) -> bool {
        let Def::Other(id) = def else {
            return false;
        };
        let of = &self.others[id];
        self.modules[of.module].is_std
            && matches!(&of.item.kind, ItemKind::Component(ast) if ast.name.name == "Layer")
    }

    /// Says who can have what is behind an effect, if `def` is the component with the same name.
    pub fn no_layer_here(&self, def: Def, span: Span) -> Option<Diagnostic> {
        self.is_layer(def).then(|| {
            Diagnostic::error(
                "type.not_a_type",
                span,
                "`Layer` is only a type for the picture behind an effect",
            )
            .note(format!(
                "only the last parameter of {EFFECT} in a `draw` has it, and a function that this one calls can take it as a parameter"
            ))
            .note("for a view, use the type `View`")
        })
    }

    /// Reports that what is behind an effect stands where something else is expected. `func` is the code around it.
    pub fn is_only_behind(&self, func: Option<FuncId>, span: Span, to: TyId) -> Diagnostic {
        let wanted = self.show(to);
        let diagnostic = Diagnostic::error(
            "type.mismatch",
            span,
            format!("this is the picture behind the effect, and a `{wanted}` is expected"),
        );
        let first = func.and_then(|func| self.program.funcs[func].locals.raw.first());
        match first {
            Some(at) if to == TypeTable::COLOR && self.show(at.ty) == "Point" => {
                let new = format!("{}.at({})", self.text(span), at.name);
                diagnostic.fix(
                    FixStatus::Likely,
                    "take the color at the same position",
                    span,
                    new,
                )
            }
            _ => diagnostic,
        }
    }

    /// Makes the `paint` of a shader, which asks `pixel` for each color: for what doesn't know [`mosaic_ir::Pixel`]. What is behind an effect
    /// it can't know, so there it paints nothing.
    pub fn paint_of_shader(&mut self, comp: CompId, pixel: FuncId) -> Option<FuncId> {
        let paints = self.lang.paint_pixels?;
        let of = &self.program.funcs[paints];
        let params: Vec<_> = of.locals.raw.iter().take(3).map(|local| local.ty).collect();
        let [canvas, size, color] = params[..] else {
            return None;
        };
        let module = self.comps[comp].module;
        let info = FuncInfo::made(module, Owner::Component(comp), TypeParams::from([]));
        let name = Symbol::new(&format!("{}.paint", self.comps[comp].name));
        let span = self.program.funcs[pixel].span;
        let id = self.new_func(name, span, info);
        let mut args = Vec::new();
        let func = &mut self.program.funcs[id];
        for (name, ty) in [("canvas", canvas), ("size", size)] {
            let local = func.locals.push(Local {
                name: Symbol::new(name),
                ty,
                mutable: false,
                span,
            });
            args.push(Expr::new(ExprKind::Local(local), ty, span));
        }
        func.params = 2;
        func.defaults = vec![None; 2];
        func.owner = Some((comp, BlockId(0)));
        let body = match self.program.funcs[pixel].params {
            2 => {
                args.push(Expr::new(ExprKind::Closure(pixel, Vec::new()), color, span));
                ExprKind::Call(paints, Vec::new(), args)
            }
            _ => ExprKind::Block(Vec::new(), None),
        };
        self.program.funcs[id].body = FuncBody::Expr(Expr::new(body, TypeTable::VOID, span));
        Some(id)
    }

    /// The drawings that are shaders.
    fn with_pixel(&mut self) -> Vec<Shader> {
        let mut found = Vec::new();
        for id in self.others.indices() {
            let item = self.others[id].item;
            if !matches!(item.kind, ItemKind::Draw(_)) {
                continue;
            }
            let Some(sig) = self.view_sig(id) else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            if self.program.comps[comp].pixel.is_some() {
                found.push(Shader {
                    comp,
                    span: item.span,
                });
            }
        }
        found
    }

    /// Checks that each shader can run on a graphics card, and that effects don't keep what is behind them.
    pub fn shaders(&mut self) {
        self.keep_no_layers();
        self.read_no_pictures();
        let mut shaders = self.with_pixel();
        // Looking at them takes a copy of the whole program. Those of the library are looked at where it is checked by itself.
        let project = self.project;
        if project.files().any(|file| !project.is_std(file)) {
            shaders.retain(|shader| !project.is_std(shader.span.file));
        }
        // A function that isn't right has its message, and would only get a second one.
        shaders.retain(|shader| {
            let mut errors = self.diagnostics.iter().filter(|d| d.is_error());
            !errors.any(|d| is_inside(d.span, shader.span))
        });
        if shaders.is_empty() {
            return;
        }
        let mut program = self.program.clone();
        program.app = None;
        let mut only = MonoOptions::app();
        let paths = shaders.iter().map(|shader| program.comps[shader.comp].path);
        only.roots.extend(paths);
        // Types without end have their message.
        let Ok(program) = mono_with(program, &only) else {
            return;
        };
        // Nor is anything known about functions elsewhere that have a mistake.
        let errors: Vec<Span> = (self.diagnostics.iter())
            .filter(|d| d.is_error())
            .map(|d| d.span)
            .collect();
        let items = self.modules.iter().flat_map(|module| &module.ast.items);
        let wrong: Vec<Span> = items
            .map(|item| item.span)
            .filter(|item| errors.iter().any(|error| is_inside(*error, *item)))
            .collect();
        let mut called = program.funcs.iter();
        if called.any(|func| wrong.iter().any(|item| is_inside(func.span, *item))) {
            return;
        }
        for path in only.roots {
            let comp = program.comps.iter().find(|comp| comp.path == path);
            let Some(pixel) = comp.and_then(|comp| comp.pixel) else {
                continue;
            };
            if let Err(problems) = Pixel::new(&program, pixel.func, OnStop::Magenta) {
                for problem in problems {
                    let problem = self.outside_of_library(problem);
                    self.report(problem);
                }
            }
        }
    }

    /// Checks that no function keeps what is behind an effect.
    fn keep_no_layers(&mut self) {
        let Some(ty) = self.layer() else {
            return;
        };
        let mut uses = Uses::new(&self.program, ty);
        for (id, func) in self.program.funcs.iter_enumerated() {
            let mut params = func.locals.raw.iter().take(func.params as usize);
            // Lambdas are looked at where they are.
            if func.captures == 0 && params.any(|param| param.ty == ty) {
                uses.func(id);
            }
        }
        for span in uses.kept {
            self.report(
                Diagnostic::error(
                    "gpu.unsupported",
                    span,
                    "the picture behind an effect can't be kept",
                )
                .note("it is only there to be asked for the color at a position, as in `behind.at(at)`, and for functions with a parameter `behind: Layer`"),
            );
        }
    }

    /// Checks that only `pixel` and what it calls read pictures.
    fn read_no_pictures(&mut self) {
        let (mut found, is_in_trait) = self.pictures_read(&self.program, false);
        // Which function of a trait a call means is only known when all type arguments are put in.
        if is_in_trait && !self.diagnostics.iter().any(Diagnostic::is_error) {
            let options = MonoOptions {
                keep_all: true,
                ..MonoOptions::default()
            };
            // A program that this can't handle has a mistake that is reported elsewhere.
            if let Ok(program) = mono_with(self.program.clone(), &options) {
                for one in self.pictures_read(&program, true).0 {
                    if !found.iter().any(|(at, _)| *at == one.0) {
                        found.push(one);
                    }
                }
            }
        }
        for (span, read) in found {
            let mut problem =
                Diagnostic::error("gpu.unsupported", span, "pictures can only be read in `pixel`").note(
                    "`at` and `value` of a picture are for the function `pixel` of a `draw`, and for functions that it calls",
                );
            if read != span {
                problem = problem.label(read, "a picture is read here");
            }
            self.report(problem);
        }
    }

    /// Where a program does something outside of `pixel` that reads pictures, each with the place that reads one, and whether a function that
    /// reads them belongs to a trait. The library itself has no such function, but `with_library` says that it may call some, because `program`
    /// has no type parameters any more.
    fn pictures_read(&self, program: &Program, with_library: bool) -> (Vec<(Span, Span)>, bool) {
        let is_left_out = |span: Span| !with_library && self.project.is_std(span.file);
        // With the place that reads the picture, if it isn't the call.
        let mut readers = HashMap::new();
        for (id, func) in program.funcs.iter_enumerated() {
            if let FuncBody::Intrinsic(name) = &func.body
                && ["image.at", "image.value"].contains(&name.as_str())
            {
                readers.insert(id, None);
            }
        }
        let comps = &program.comps;
        let pixels: HashSet<_> = comps
            .iter()
            .filter_map(|comp| Some(comp.pixel.as_ref()?.func))
            .collect();
        let mut calls = Vec::new();
        for (id, func) in program.funcs.iter_enumerated() {
            if !is_left_out(func.span) && !pixels.contains(&id) {
                let mut called = Called {
                    at: func.span,
                    found: Vec::new(),
                };
                read::walk_func(&mut called, func);
                calls.push((id, called.found));
            }
        }
        loop {
            let before = readers.len();
            for (id, called) in &calls {
                let read = called
                    .iter()
                    .find_map(|(func, at)| Some(readers.get(func)?.unwrap_or(*at)));
                if let Some(read) = read {
                    readers.entry(*id).or_insert(Some(read));
                }
            }
            if readers.len() == before {
                break;
            }
        }
        let mut methods = program.impls.iter().flat_map(|of| &of.methods);
        let is_in_trait = methods.any(|func| readers.contains_key(func));
        // All code that isn't in a function, and the functions that something else than a call starts.
        let is_std = |span: Span| self.project.is_std(span.file);
        let mut reads = Reads {
            program,
            is_std: &is_std,
            readers,
            entered: HashSet::new(),
            found: Vec::new(),
        };
        for comp in comps {
            if is_left_out(comp.span) {
                continue;
            }
            // Nearly no component has anything to do with pictures.
            let mut called = Called {
                at: comp.span,
                found: Vec::new(),
            };
            called.component(comp);
            if !called
                .found
                .iter()
                .any(|(func, _)| reads.readers.contains_key(func))
            {
                continue;
            }
            let mut comp = comp.clone();
            // Those that are called are found where that is.
            comp.funcs.clear();
            comp.pixel = None;
            reads.component(&comp);
        }
        program.globals.iter().for_each(|g| reads.code(&g.value));
        program.contexts.iter().for_each(|c| reads.code(&c.default));
        let derived = program.tokens.iter().filter_map(|t| t.derived.as_ref());
        derived.for_each(|value| reads.expr(value));
        let themes = program.themes.iter();
        themes.for_each(|theme| theme.values.iter().for_each(|value| reads.expr(value)));
        let tests = program.tests.iter();
        tests.for_each(|test| reads.func_id(&test.func, None));
        (reads.found, is_in_trait)
    }

    /// Puts what is wrong with a function of the library where the program calls it.
    fn outside_of_library(&self, mut diagnostic: Diagnostic) -> Diagnostic {
        let is_std = |span: Span| self.project.is_std(span.file);
        if is_std(diagnostic.span) {
            // The innermost call comes first.
            let at = diagnostic
                .labels
                .iter()
                .position(|label| !is_std(label.span));
            if let Some(at) = at {
                diagnostic.span = diagnostic.labels[at].span;
                diagnostic.labels.drain(..=at);
                diagnostic =
                    diagnostic.note("it is in the function of the library that is called here");
            }
        }
        diagnostic.labels.retain(|label| !is_std(label.span));
        diagnostic
    }
}

/// A drawing with `pixel`.
struct Shader {
    comp: CompId,
    /// The whole declaration.
    span: Span,
}

/// The functions that something mentions, and where.
struct Called {
    at: Span,
    found: Vec<(FuncId, Span)>,
}

impl Visitor for Called {
    fn expr(&mut self, e: &Expr) {
        let before = std::mem::replace(&mut self.at, e.span);
        read::walk_expr(self, e);
        self.at = before;
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.found.push((*id, self.at));
    }
}

/// Finds where pictures are read, or functions called that do.
struct Reads<'a> {
    program: &'a Program,
    is_std: &'a dyn Fn(Span) -> bool,
    /// With the place that reads the picture, if it isn't the call.
    readers: HashMap<FuncId, Option<Span>>,
    entered: HashSet<FuncId>,
    found: Vec<(Span, Span)>,
}

impl Visitor for Reads<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, _, args) = &e.kind
            && let Some(read) = self.readers.get(func).copied()
        {
            if (self.is_std)(e.span) {
                // What the library calls belongs to the program, and reads the picture there.
                self.func_id(func, None);
            } else {
                self.found.push((e.span, read.unwrap_or(e.span)));
            }
            args.iter().for_each(|arg| self.expr(arg));
        } else {
            read::walk_expr(self, e);
        }
    }

    /// A lambda, or a function that starts by itself such as `paint`.
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if self.readers.contains_key(id)
            && self.entered.insert(*id)
            && let FuncBody::Expr(body) = &self.program.funcs[*id].body
        {
            self.expr(body);
        }
    }
}

/// Finds where a function does something else with what is behind it than asking for a color.
struct Uses<'a> {
    program: &'a Program,
    layer: TyId,
    kept: Vec<Span>,
    /// The functions around this place, because one can use itself as a value.
    around: Vec<FuncId>,
}

impl<'a> Uses<'a> {
    fn new(program: &'a Program, layer: TyId) -> Self {
        Self {
            program,
            layer,
            kept: Vec::new(),
            around: Vec::new(),
        }
    }

    fn func(&mut self, func: FuncId) {
        if self.around.contains(&func) {
            return;
        }
        if let FuncBody::Expr(body) = &self.program.funcs[func].body {
            self.around.push(func);
            self.expr(body);
            self.around.pop();
        }
    }

    /// Whether a function takes it at this place. A function for every type could do anything with it.
    fn takes(&self, func: FuncId, arg: usize) -> bool {
        let of = &self.program.funcs[func];
        let param = of.locals.raw.get(of.captures as usize + arg);
        param.is_some_and(|param| param.ty == self.layer)
    }
}

impl Visitor for Uses<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) => {
                for (i, arg) in args.iter().enumerate() {
                    if !(matches!(arg.kind, ExprKind::Local(_)) && self.takes(*func, i)) {
                        self.expr(arg);
                    }
                }
            }
            // A lambda sees it like the code around it.
            ExprKind::Closure(func, captured) => {
                for value in captured {
                    if value.ty != self.layer {
                        self.expr(value);
                    }
                }
                self.func(*func);
            }
            ExprKind::Local(_) if e.ty == self.layer => self.kept.push(e.span),
            _ => read::walk_expr(self, e),
        }
    }
}
