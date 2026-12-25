//! A `draw` with `pixel` instead of `paint`: a function from a position to a color, which runs on a graphics card.
//!
//! What such a function may use is decided by [`mosaic_shader`], which translates it. Here is what the checker itself has to know: the type
//! of what is behind an effect, which nothing but its last parameter has.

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

    /// The type that `Layer` means at `span`, if that is where an effect gets what is behind it.
    pub fn behind(&mut self, span: Span, def: Def) -> Option<TyId> {
        if !self.behind_at.is_some_and(|params| is_inside(span, params)) || !self.is_layer(def) {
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
                "nothing but the last parameter of {EFFECT} in a `draw` can have it"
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

    /// Makes the `paint` of a shader, which asks `pixel` for each color. The program has no place for shaders themselves yet, so this
    /// is what runs. What is behind an effect only a graphics card knows, so without one it changes nothing.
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
            let ItemKind::Draw(ast) = &item.kind else {
                continue;
            };
            if pixel_of(ast).is_none() {
                continue;
            }
            let Some(sig) = self.view_sig(id) else {
                continue;
            };
            let ViewTarget::Canvas(comp, _) = sig.target else {
                continue;
            };
            let funcs = &self.program.comps[comp].funcs;
            if let Some((_, pixel)) = funcs.iter().find(|(name, _)| *name == "pixel") {
                found.push(Shader {
                    comp,
                    pixel: *pixel,
                    span: item.span,
                });
            }
        }
        found
    }

    /// Checks that each shader can run on a graphics card, and that effects don't keep what is behind them.
    pub fn shaders(&mut self) {
        let mut shaders = self.with_pixel();
        if shaders.is_empty() {
            return;
        }
        if let Some(ty) = self.layer() {
            for shader in &shaders {
                let mut uses = Uses::new(&self.program, ty);
                uses.func(shader.pixel);
                let kept = uses.kept;
                for span in kept {
                    self.report(
                        Diagnostic::error(
                            "gpu.unsupported",
                            span,
                            "the picture behind an effect can't be kept or passed on",
                        )
                        .note("it is only there to be asked for the color at a position, as in `behind.at(at)`"),
                    );
                }
            }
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
        for shader in &shaders {
            let comp = &mut program.comps[shader.comp];
            comp.kind = CompKind::Draw(shader.pixel);
            only.roots.push(comp.path);
        }
        // Types without end have their message.
        let Ok(program) = mono_with(program, &only) else {
            return;
        };
        for path in only.roots {
            let comp = program.comps.iter().find(|comp| comp.path == path);
            let Some(CompKind::Draw(pixel)) = comp.map(|comp| &comp.kind) else {
                continue;
            };
            if let Err(problems) = Pixel::new(&program, *pixel, OnStop::Magenta) {
                for problem in problems {
                    let problem = self.outside_of_library(problem);
                    self.report(problem);
                }
            }
        }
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
    pixel: FuncId,
    /// The whole declaration.
    span: Span,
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

    fn is_question(&self, func: FuncId) -> bool {
        matches!(&self.program.funcs[func].body, FuncBody::Intrinsic(name) if *name == "layer.at")
    }
}

impl Visitor for Uses<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) if self.is_question(*func) => {
                let is_plain = |arg: &Expr| matches!(arg.kind, ExprKind::Local(_));
                let asked = args.first().is_some_and(is_plain);
                args.iter()
                    .skip(asked.into())
                    .for_each(|arg| self.expr(arg));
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
