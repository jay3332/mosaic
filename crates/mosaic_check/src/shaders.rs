//! A `draw` with `pixel` instead of `paint`: a function from a position to a color, which runs on a graphics card.
//!
//! What such a function may use is decided by [`mosaic_shader`], which translates it. Here is what the checker itself has to know: the type
//! of what is behind an effect, which nothing but its last parameter has.

use std::collections::{HashMap, HashSet, VecDeque};

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, Code, CompId, CompKind, CompUse, Component, Expr, ExprKind, Func, FuncBody, FuncId,
    JsonOp, Local, Node, Program, RefinedId, Ty, TyId, TypeTable,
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
        let (mut found, is_in_trait) = self.pictures_read(&self.program, None);
        // Which function of a trait a call means is only known when all type arguments are put in.
        if is_in_trait && !self.diagnostics.iter().any(Diagnostic::is_error) {
            match self.specialized() {
                Ok(program) => {
                    for one in self.pictures_read(&program, Some(&found)).0 {
                        if !found.iter().any(|(at, _)| *at == one.0) {
                            found.push(one);
                        }
                    }
                }
                // Nothing can run this program.
                Err(problem) => self.report(*problem),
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

    /// The program with all type arguments put in, for what can't be known before: with everything that is in it, or, if something that nobody
    /// uses can't be made, with what components, tests and `app` use.
    ///
    /// # Errors
    ///
    /// Something that is used can't be made, so nothing can run this program.
    pub(crate) fn specialized(&self) -> Result<Program, Box<Diagnostic>> {
        let everything = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        mono_with(self.program.clone(), &everything).or_else(|_| {
            let used = MonoOptions {
                roots: self.program.comps.iter().map(|comp| comp.path).collect(),
                ..MonoOptions::default()
            };
            mono_with(self.program.clone(), &used)
        })
    }

    /// Where a program does something outside of `pixel` that reads pictures, each with the place that reads one, and whether a function that
    /// reads them belongs to a trait.
    ///
    /// `before` is what was found while there were type parameters, and only given when there are none any more. Then two things are different.
    /// The library itself has no function that reads pictures, but it may call one of the program. And if a component with type parameters
    /// reads pictures that weren't found before, it does so because of the types it gets, which is a mistake where it is used.
    fn pictures_read(
        &self,
        program: &Program,
        before: Option<&[(Span, Span)]>,
    ) -> (Vec<(Span, Span)>, bool) {
        let is_std = |span: Span| self.project.is_std(span.file);
        let is_left_out = |span: Span| before.is_none() && is_std(span);
        let comps = &program.comps;
        let pixels: HashSet<_> = comps
            .iter()
            .filter_map(|comp| Some(comp.pixel.as_ref()?.func))
            .collect();
        let had_types: HashSet<Span> = (self.program.comps.iter())
            .filter(|comp| before.is_some() && !comp.generics.is_empty())
            .map(|comp| comp.span)
            .collect();
        // With the place that reads the picture, if it isn't the one that asks.
        let mut readers = HashMap::new();
        let mut new = VecDeque::new();
        // Who asks for what, and where.
        let mut asked: HashMap<Part, Vec<(Part, Span)>> = HashMap::new();
        for (id, func) in program.funcs.iter_enumerated() {
            let part = Part::Func(id);
            if let FuncBody::Intrinsic(name) = &func.body
                && ["image.at", "image.value"].contains(&name.as_str())
            {
                readers.insert(part, None);
                new.push_back(part);
            }
            if !is_left_out(func.span) && !pixels.contains(&id) {
                for (what, at) in Asks::of_func(program, func) {
                    asked.entry(what).or_default().push((part, at));
                }
            }
        }
        for (id, comp) in comps.iter_enumerated() {
            if had_types.contains(&comp.span) {
                for (what, at) in Asks::of_component(program, comp) {
                    if !before.iter().copied().flatten().any(|(is, _)| *is == at) {
                        asked.entry(what).or_default().push((Part::Comp(id), at));
                    }
                }
            }
        }
        while let Some(part) = new.pop_front() {
            let read: Option<Span> = readers[&part];
            for (who, at) in asked.get(&part).into_iter().flatten() {
                if !readers.contains_key(who) {
                    readers.insert(*who, Some(read.unwrap_or(*at)));
                    new.push_back(*who);
                }
            }
        }
        let mut methods = program.impls.iter().flat_map(|of| &of.methods);
        let is_in_trait = methods.any(|func| readers.contains_key(&Part::Func(*func)));
        // All code that isn't in a function, and the functions that something else than a call starts.
        let mut reads = Reads {
            program,
            is_std: &is_std,
            readers,
            at: Span::default(),
            entered: HashSet::new(),
            found: Vec::new(),
        };
        for comp in comps {
            if !is_left_out(comp.span) && !had_types.contains(&comp.span) {
                reads.component(&itself(comp));
            }
        }
        program.globals.iter().for_each(|g| reads.code(&g.value));
        program.contexts.iter().for_each(|c| reads.code(&c.default));
        let derived = program.tokens.iter().filter_map(|t| t.derived.as_ref());
        derived.for_each(|value| reads.expr(value));
        let themes = program.themes.iter();
        themes.for_each(|theme| theme.values.iter().for_each(|value| reads.expr(value)));
        for test in &program.tests {
            test.services.iter().for_each(|(_, code)| reads.code(code));
            test.contexts.iter().for_each(|(_, code)| reads.code(code));
            reads.func_id(&test.func, None);
        }
        for explore in &program.explores {
            let kinds = explore.vary.iter().chain(&explore.across);
            kinds.for_each(|kind| reads.code(&kind.values));
        }
        if let Some(app) = &program.app {
            let args = app.windows.iter().flat_map(|window| &window.args);
            args.for_each(|(_, value)| reads.expr(value));
            app.provides.iter().for_each(|(_, of)| reads.provided(of));
            app.on_stop
                .iter()
                .for_each(|func| reads.func_id(func, None));
        }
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

/// Something that can read pictures.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Func(FuncId),
    Comp(CompId),
}

/// A component without its functions, which count where they are called, and without `pixel`, which may read pictures.
fn itself(comp: &Component) -> Component {
    let mut comp = comp.clone();
    comp.funcs.clear();
    comp.pixel = None;
    comp
}

/// The defaults of fields and of parts of cases that are used if they are missing in a text from which a value of this type is made.
fn defaults_in(program: &Program, ty: TyId) -> Vec<&Code> {
    /// The types in a type.
    struct Inside(Vec<TyId>);
    impl Visitor for Inside {
        fn ty(&mut self, id: &TyId) {
            self.0.push(*id);
        }
    }
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut left = Inside(vec![ty]);
    while let Some(id) = left.0.pop() {
        if !seen.insert(id) {
            continue;
        }
        let ty = program.types.get(id);
        read::walk_ty(&mut left, ty);
        match ty {
            Ty::Struct(of, _) => {
                for field in &program.structs[*of].fields {
                    left.0.push(field.ty);
                    found.extend(&field.default);
                }
            }
            Ty::Refined(of) => left.0.push(program.refined[*of].base),
            Ty::Enum(of, _) => {
                for case in &program.enums[*of].cases {
                    left.0.extend(case.payload.iter().map(|(_, ty)| *ty));
                    found.extend(case.defaults.iter().flatten());
                }
            }
            _ => {}
        }
    }
    found
}

/// Finds the functions and components that something asks for, and where.
struct Asks<'a> {
    program: &'a Program,
    at: Span,
    found: Vec<(Part, Span)>,
}

impl<'a> Asks<'a> {
    /// Only what its body does: a call has the defaults of the parameters that it leaves out.
    fn of_func(program: &'a Program, func: &Func) -> Vec<(Part, Span)> {
        Self::of(program, func.span, |asks| {
            if let FuncBody::Expr(body) = &func.body {
                asks.expr(body);
            }
        })
    }

    fn of_component(program: &'a Program, comp: &Component) -> Vec<(Part, Span)> {
        Self::of(program, comp.span, |asks| asks.component(&itself(comp)))
    }

    fn of(program: &'a Program, at: Span, look: impl FnOnce(&mut Self)) -> Vec<(Part, Span)> {
        let found = Vec::new();
        let mut asks = Self { program, at, found };
        look(&mut asks);
        asks.found
    }

    /// Looks at something that is at this place.
    fn inside(&mut self, at: Span, look: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.at, at);
        look(self);
        self.at = before;
    }
}

impl Visitor for Asks<'_> {
    fn expr(&mut self, e: &Expr) {
        self.inside(e.span, |asks| {
            if let ExprKind::Json(JsonOp::Decode, _) = e.kind {
                let defaults = defaults_in(asks.program, e.ty);
                defaults.into_iter().for_each(|code| asks.code(code));
            }
            read::walk_expr(asks, e);
        });
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        self.inside(node.span, |asks| read::walk_node(asks, block, node));
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.inside(usage.span, |asks| read::walk_comp_use(asks, usage));
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.found.push((Part::Func(*id), self.at));
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        self.found.push((Part::Comp(*id), self.at));
    }

    fn refined_id(&mut self, id: &RefinedId) {
        let condition = self.program.refined[*id].condition;
        self.func_id(&condition, None);
    }
}

/// Finds where pictures are read, or something is used that reads them.
struct Reads<'a> {
    program: &'a Program,
    is_std: &'a dyn Fn(Span) -> bool,
    /// With the place that reads the picture, if it isn't the one that asks.
    readers: HashMap<Part, Option<Span>>,
    at: Span,
    entered: HashSet<FuncId>,
    found: Vec<(Span, Span)>,
}

impl Reads<'_> {
    fn is_reader(&self, func: FuncId) -> bool {
        self.readers.contains_key(&Part::Func(func))
    }

    /// Something that reads pictures is used here.
    fn uses(&mut self, func: FuncId) {
        if (self.is_std)(self.at) {
            // What the library calls belongs to the program, and reads the picture there.
            self.func_id(&func, None);
        } else {
            self.reports(Part::Func(func));
        }
    }

    fn reports(&mut self, part: Part) {
        if let Some(read) = self.readers.get(&part) {
            self.found.push((self.at, read.unwrap_or(self.at)));
        }
    }

    fn inside(&mut self, at: Span, look: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.at, at);
        look(self);
        self.at = before;
    }
}

impl Visitor for Reads<'_> {
    fn expr(&mut self, e: &Expr) {
        self.inside(e.span, |reads| match &e.kind {
            ExprKind::Call(func, _, args) if reads.is_reader(*func) => {
                reads.uses(*func);
                args.iter().for_each(|arg| reads.expr(arg));
            }
            ExprKind::CallMut(func, _, place, args) if reads.is_reader(*func) => {
                reads.uses(*func);
                reads.place(place);
                args.iter().for_each(|arg| reads.expr(arg));
            }
            // The name of a function as a value. What a lambda does stands in it.
            ExprKind::Closure(func, _)
                if reads.is_reader(*func)
                    && !is_inside(reads.program.funcs[*func].span, e.span) =>
            {
                reads.uses(*func);
            }
            ExprKind::Json(JsonOp::Decode, text) => {
                let defaults = defaults_in(reads.program, e.ty);
                defaults.into_iter().for_each(|code| reads.code(code));
                reads.expr(text);
            }
            _ => read::walk_expr(reads, e),
        });
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        self.inside(node.span, |reads| read::walk_node(reads, block, node));
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.inside(usage.span, |reads| read::walk_comp_use(reads, usage));
    }

    /// A lambda, or a function that starts by itself such as `paint`.
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if self.is_reader(*id)
            && self.entered.insert(*id)
            && let FuncBody::Expr(body) = &self.program.funcs[*id].body
        {
            self.expr(body);
        }
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        self.reports(Part::Comp(*id));
    }

    fn refined_id(&mut self, id: &RefinedId) {
        let condition = self.program.refined[*id].condition;
        if self.is_reader(condition) {
            self.uses(condition);
        }
    }
}

/// Finds where a function does something else with what is behind it than asking for a color.
struct Uses<'a> {
    program: &'a Program,
    layer: TyId,
    kept: Vec<Span>,
}

impl<'a> Uses<'a> {
    fn new(program: &'a Program, layer: TyId) -> Self {
        Self {
            program,
            layer,
            kept: Vec::new(),
        }
    }

    fn func(&mut self, func: FuncId) {
        if let FuncBody::Expr(body) = &self.program.funcs[func].body {
            self.expr(body);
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
