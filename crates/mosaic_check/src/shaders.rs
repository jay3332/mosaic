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
use mosaic_shader::{Kernel, OnStop, Pixel, Type};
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
            let is_shown = !self.is_out_of_sight(self.comps[comp].module);
            if self.program.comps[comp].pixel.is_some() && is_shown {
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
        self.change_no_refined();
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

    /// Checks that each kernel with `impl gpu` can run on a graphics card, and that one whose numbers a card may round differently says how far they
    /// may be off.
    pub fn kernels_on_cards(&mut self) {
        let has_card = |kernel: &mosaic_ir::Kernel| kernel.card.is_some();
        // What isn't right has its message already.
        if !self.program.kernels.iter().any(has_card)
            || self.diagnostics.iter().any(Diagnostic::is_error)
        {
            return;
        }
        let Ok(program) = self.specialized() else {
            return;
        };
        for kernel in program.kernels.iter() {
            let Some(card) = kernel.card else { continue };
            let func = &program.funcs[kernel.reference];
            let params = func.locals.raw.iter().take(func.params as usize);
            let each: Vec<bool> = params
                .map(|param| !matches!(program.types.get(param.ty), Ty::List(_)))
                .collect();
            match Kernel::new(&program, kernel.reference, &each) {
                Ok(made) if has_list(&made.result) => {
                    let problem = Diagnostic::error(
                        "gpu.unsupported",
                        card.span,
                        "a graphics card can't give a list for each item",
                    );
                    self.report(problem.label(func.span, "the result has a list in it"));
                }
                Ok(made) if !made.exact && card.within.is_none() => self.rounds(card.span),
                Ok(_) => {}
                Err(problems) => {
                    for problem in problems {
                        let problem = self.outside_of_library(problem);
                        self.report(problem.label(card.span, "this asks for it"));
                    }
                }
            }
        }
    }

    /// Reports a kernel with numbers that aren't whole, and without `within`.
    fn rounds(&mut self, gpu: Span) {
        let ast = (self.kernels.all.iter())
            .map(|info| info.ast)
            .find(|ast| ast.gpu.is_some_and(|name| name.span == gpu));
        let Some(ast) = ast else { return };
        let diagnostic = Diagnostic::error(
            "kernel.within",
            gpu,
            "nothing says how far the numbers from a graphics card may be off",
        )
        .note("cards don't all round `float` and `float32` in the same way, and compute with 32 bits; `within 2` allows two units in the last place of a `float32`");
        let diagnostic = match &ast.verify {
            Some(verify) => diagnostic.fix(
                FixStatus::Likely,
                "allow two units",
                verify.span.at_end(),
                " within 2",
            ),
            None => {
                let text = &self.project.sources.file(gpu.file).text;
                let line = text[..gpu.start as usize]
                    .rfind('\n')
                    .map_or(0, |at| at + 1);
                let line = &text[line..gpu.start as usize];
                let indent = &line[..line.len() - line.trim_start().len()];
                let is_alone = line.trim_start().starts_with("impl");
                let before = match is_alone {
                    true => format!("\n{indent}"),
                    false => "; ".to_owned(),
                };
                diagnostic.fix(
                    FixStatus::Likely,
                    "allow two units",
                    gpu.at_end(),
                    format!("{before}verify sampled(10000) within 2"),
                )
            }
        };
        self.report(diagnostic);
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
        let (mut found, depends_on_types) = self.pictures_read(&self.program, None);
        if depends_on_types && !self.diagnostics.iter().any(Diagnostic::is_error) {
            match self.specialized() {
                Ok(program) => {
                    let before = found.iter().map(|one| one.at).collect();
                    let mut more = self.pictures_read(&program, Some(&before)).0;
                    more.retain(|one| !before.contains(&one.at));
                    found.append(&mut more);
                }
                // Nothing can run this program.
                Err(problem) => self.report(*problem),
            }
        }
        for Found { at, runs, read } in found {
            let mut problem =
                Diagnostic::error("gpu.unsupported", at, "pictures can only be read in `pixel`").note(
                    "`at` and `value` of a picture are for the function `pixel` of a `draw`, and for functions that it calls",
                );
            if let Some((span, why)) = runs {
                problem = problem.label(span, why);
            }
            if read != at {
                problem = problem.label(read, "a picture is read here");
            }
            self.report(problem);
        }
    }

    /// Checks that no function of a trait that changes `self` is called on a refined type that has the trait by its base: what it makes
    /// may not fulfill the condition. Behind a type parameter that is only known when all type arguments are put in.
    fn change_no_refined(&mut self) {
        let funcs = &self.program.funcs;
        let mut methods = self.program.traits.iter().flat_map(|of| &of.methods);
        let is_std = |id: FuncId| self.project.is_std(funcs[id].span.file);
        if !self.program.refined.is_empty()
            && methods.any(|id| funcs[*id].inout_self && !is_std(*id))
            && !self.diagnostics.iter().any(Diagnostic::is_error)
            && let Err(problem) = self.specialized()
        {
            self.report(*problem);
        }
    }

    /// The program with all type arguments put in, for what can't be known before: with everything that is in it. If something can't be made,
    /// with the components of this package, and if it is one of these, with what `app`, tests and explorations use.
    ///
    /// # Errors
    ///
    /// Something that `app`, a test or an exploration uses can't be made, so nothing can run this program.
    pub(crate) fn specialized(&self) -> Result<Program, Box<Diagnostic>> {
        let everything = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let used = MonoOptions {
            exported: false,
            ..MonoOptions::default()
        };
        let root = self.project.root();
        let comps = self.program.comps.iter_enumerated();
        let own =
            comps.filter(|(id, _)| Some(self.modules[self.comps[*id].module].package) == root);
        let with_own = MonoOptions {
            roots: own.map(|(_, comp)| comp.path).collect(),
            ..used.clone()
        };
        mono_with(self.program.clone(), &everything)
            .or_else(|_| mono_with(self.program.clone(), &with_own))
            .or_else(|_| mono_with(self.program.clone(), &used))
    }

    /// Where a program does something outside of `pixel` that reads pictures, each with the place that reads one, and whether there can be more
    /// when all type arguments are put in: which function of a trait a call means is only known then, and what a decoded value is made with.
    ///
    /// `before` is where something was found while there were type parameters, and only given when there are none any more. Then two things are different.
    /// The library itself has no function that reads pictures, but it may call one of the program. And if a component with type parameters
    /// reads pictures that weren't found before, it does so because of the types it gets, which is a mistake where it is used.
    fn pictures_read(
        &self,
        program: &Program,
        before: Option<&HashSet<Span>>,
    ) -> (Vec<Found>, bool) {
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
                    if before.is_none_or(|before| !before.contains(&at)) {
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
        let is_reader = |func: &FuncId| readers.contains_key(&Part::Func(*func));
        let fields = program.structs.iter().flat_map(|of| &of.fields);
        let cases = program.enums.iter().flat_map(|of| &of.cases);
        let mut defaults = (fields.filter_map(|field| field.default.as_ref()))
            .chain(cases.flat_map(|case| case.defaults.iter().flatten()));
        let depends_on_types = (program.impls.iter().flat_map(|of| &of.methods)).any(is_reader)
            || program.refined.iter().any(|of| is_reader(&of.condition))
            || defaults.any(|code| {
                let asks = Asks::of_code(program, code);
                asks.iter().any(|(part, _)| readers.contains_key(part))
            });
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
            if is_left_out(comp.span) || had_types.contains(&comp.span) {
                continue;
            }
            // Nearly no component has anything to do with pictures. Looking at its functions as well costs less than a copy without them.
            let asks = Asks::of(program, comp.span, |asks| asks.component(comp));
            if (asks.iter()).any(|(part, _)| reads.readers.contains_key(part)) {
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
            app.contexts.iter().for_each(|(_, code)| reads.code(code));
            app.on_stop
                .iter()
                .for_each(|func| reads.func_id(func, None));
        }
        let mut places = HashSet::new();
        reads.found.retain(|one| places.insert(one.at));
        (reads.found, depends_on_types)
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

/// Whether a value on a card has a list in it.
fn has_list(ty: &Type) -> bool {
    match ty {
        Type::List { .. } | Type::Buffer { .. } => true,
        Type::Struct { fields, .. } => fields.iter().any(|(_, ty)| has_list(ty)),
        _ => false,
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

/// Something outside of `pixel` that reads a picture.
struct Found {
    at: Span,
    /// What runs there and is written somewhere else, such as a default, and why it runs.
    runs: Option<(Span, &'static str)>,
    /// Where the picture is read.
    read: Span,
}

/// A component without its functions, which count where they are called, and without `pixel`, which may read pictures.
fn itself(comp: &Component) -> Component {
    let mut comp = comp.clone();
    comp.funcs.clear();
    comp.pixel = None;
    comp
}

/// What runs when a value of a type is made from a text.
#[derive(Default)]
struct Decoded<'a> {
    /// Of fields and of parts of cases, if they are missing.
    defaults: Vec<&'a Code>,
    /// Of refinement types.
    conditions: Vec<FuncId>,
}

impl<'a> Decoded<'a> {
    fn new(program: &'a Program, ty: TyId) -> Self {
        /// The types in a type.
        struct Inside(Vec<TyId>);
        impl Visitor for Inside {
            fn ty(&mut self, id: &TyId) {
                self.0.push(*id);
            }
        }
        let mut found = Self::default();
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
                        found.defaults.extend(&field.default);
                    }
                }
                Ty::Refined(of) => {
                    let of = &program.refined[*of];
                    left.0.push(of.base);
                    found.conditions.push(of.condition);
                }
                Ty::Enum(of, _) => {
                    for case in &program.enums[*of].cases {
                        left.0.extend(case.payload.iter().map(|(_, ty)| *ty));
                        found.defaults.extend(case.defaults.iter().flatten());
                    }
                }
                _ => {}
            }
        }
        found
    }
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

    fn of_code(program: &'a Program, code: &Code) -> Vec<(Part, Span)> {
        Self::of(program, code.expr.span, |asks| asks.code(code))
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
                let decoded = Decoded::new(asks.program, e.ty);
                decoded.defaults.iter().for_each(|code| asks.code(code));
                let conditions = decoded.conditions.iter();
                conditions.for_each(|func| asks.func_id(func, None));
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
    found: Vec<Found>,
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
            self.reports(Part::Func(func), None);
        }
    }

    fn reports(&mut self, part: Part, runs: Option<(Span, &'static str)>) {
        if let Some(read) = self.readers.get(&part) {
            self.found.push(Found {
                at: self.at,
                runs,
                read: read.unwrap_or(self.at),
            });
        }
    }

    /// A value is made from a text here. Where the defaults of its fields are written, they aren't wrong: `pixel` can use them.
    fn decodes(&mut self, ty: TyId) {
        let decoded = Decoded::new(self.program, ty);
        for code in decoded.defaults {
            let asks = Asks::of_code(self.program, code);
            let mut read = asks
                .iter()
                .filter_map(|(part, at)| Some(self.readers.get(part)?.unwrap_or(*at)));
            if let Some(read) = read.next() {
                self.found.push(Found {
                    at: self.at,
                    runs: Some((
                        code.expr.span,
                        "its default is used if the text doesn't have it",
                    )),
                    read,
                });
            }
        }
        for condition in decoded.conditions {
            self.condition(condition);
        }
    }

    /// The condition of a refinement type is checked here.
    fn condition(&mut self, func: FuncId) {
        let span = self.program.funcs[func].span;
        self.reports(Part::Func(func), Some((span, "this condition is checked")));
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
                reads.decodes(e.ty);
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
        self.reports(Part::Comp(*id), None);
    }

    fn refined_id(&mut self, id: &RefinedId) {
        let condition = self.program.refined[*id].condition;
        if (self.is_std)(self.at) {
            self.uses(condition);
        } else {
            self.condition(condition);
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
