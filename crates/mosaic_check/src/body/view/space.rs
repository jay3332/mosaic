//! Flat views and things in space: one of them where the other belongs, and what calls of things don't take.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{CellKind, Code, Expr, ExprKind, Ty, ViewKind};
use mosaic_syntax::ast::{self, ArgKind, Ident, MemberKind};

use super::super::Body;
use super::args::is_given;
use crate::comps::{ViewSig, ViewTarget};
use crate::text::{list_of_names, similar};

/// What can stand in the block of views around the code.
#[derive(Clone, Copy, Default)]
pub(in crate::body) struct Holds<'a> {
    pub kind: ViewKind,
    /// The type that says so, if it is written in this program: that of the result of a function.
    written: Option<Span>,
    /// The call of the scene, if it is the block of one.
    scene: Option<(Span, &'a ast::Block)>,
}

impl<'a> Holds<'a> {
    pub fn of(kind: ViewKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// The code of a function, with the type of its result.
    pub fn result(kind: ViewKind, written: Option<Span>) -> Self {
        Self {
            written,
            ..Self::of(kind)
        }
    }

    /// The braces of the call at `span`, which stands in `self`.
    pub fn inside(self, kind: ViewKind, span: Span, block: &'a ast::Block) -> Self {
        let is_scene = self.kind == ViewKind::Flat && kind == ViewKind::Thing;
        Self {
            kind,
            written: None,
            scene: is_scene.then_some((span, block)),
        }
    }
}

/// What there is instead of an argument that flat views have, or that things have in other libraries.
enum Instead {
    /// Another name for the same.
    Name(&'static str),
    /// A field of the material.
    Material(&'static str),
    /// Something else says it.
    Says(&'static str),
}

/// The same for lights, before the others.
const LIGHTS: [(&[&str], Instead); 5] = [
    (
        &[
            "label",
            "role",
            "hint",
            "hidden",
            "focusable",
            "disabled",
            "inert",
            "cursor",
        ],
        Instead::Says("a light isn't a thing that somebody could reach"),
    ),
    (&["shadow", "casts_shadow"], Instead::Name("shadows")),
    (
        &["target", "direction", "to", "toward"],
        Instead::Name("look_at"),
    ),
    (
        &["turn", "tilt", "roll", "rotate", "rotation"],
        Instead::Says("a light shines from `at` to `look_at`, so it has no angles"),
    ),
    (
        &["opacity", "strength", "intensity", "brightness"],
        Instead::Says(
            "a darker `color` shines less, and the `reach` of its kind says how far it goes",
        ),
    ),
];

/// The same for lines.
const LINES: [(&[&str], Instead); 7] = [
    (
        &[
            "label",
            "role",
            "hint",
            "hidden",
            "focusable",
            "disabled",
            "inert",
            "cursor",
        ],
        Instead::Says("a line isn't a thing that somebody could reach: presses go through it"),
    ),
    (
        &["turn", "tilt", "roll", "rotate", "rotation", "scale"],
        Instead::Says("its `points` say where it goes, and a `Group` around it can be turned"),
    ),
    (
        &["opacity", "alpha", "transparency"],
        Instead::Says("its `color` can have an opacity"),
    ),
    (
        &["material", "fill", "stroke", "tint"],
        Instead::Name("color"),
    ),
    (
        &["thickness", "stroke_width", "line_width", "size", "radius"],
        Instead::Name("width"),
    ),
    (
        &["path", "positions", "places", "corners", "data"],
        Instead::Name("points"),
    ),
    (
        &["from", "to", "start", "end"],
        Instead::Says("`points: [a, b]` is a line from `a` to `b`"),
    ),
];

/// What every thing takes and messages name. The rest is what flat views have too.
const COMMON: [&str; 13] = [
    "at", "turn", "tilt", "roll", "scale", "opacity", "animate", "enter", "exit", "label",
    "hidden", "inert", "id",
];

/// Whether it is a `Pin`, whose views are flat.
fn is_pin(sig: &ViewSig) -> bool {
    matches!(sig.target, ViewTarget::Node(NodeKind::Pin))
}

/// The words for the same, and what there is instead of them.
const INSTEAD: [(&[&str], Instead); 18] = [
    (
        &[
            "offset_x",
            "offset_y",
            "offset",
            "position",
            "pos",
            "translate",
            "location",
            "center",
            "x",
            "y",
            "z",
            "top",
            "start",
        ],
        Instead::Says("`at: float3(1, 0, 0)` says where it is. Lengths in space have no unit"),
    ),
    (
        &["rotate", "rotation", "rotate_y", "heading"],
        Instead::Name("turn"),
    ),
    (&["transition"], Instead::Name("animate")),
    (&["rotate_x", "pitch"], Instead::Name("tilt")),
    (&["rotate_z"], Instead::Name("roll")),
    (&["geometry", "mesh", "form"], Instead::Name("shape")),
    (&["anchor", "pivot"], Instead::Name("origin")),
    (
        &[
            "width",
            "height",
            "depth",
            "size",
            "radius",
            "min_width",
            "max_width",
            "min_height",
            "max_height",
            "thickness",
            "length",
        ],
        Instead::Says(
            "its shape says how large it is, such as `.box(width: 2, height: 1, depth: 1)`",
        ),
    ),
    (
        &["background", "color", "fill", "tint"],
        Instead::Material("color"),
    ),
    (&["emissive", "emission", "glow"], Instead::Material("glow")),
    (
        &["metal", "metalness", "metallic"],
        Instead::Material("metal"),
    ),
    (&["roughness"], Instead::Material("roughness")),
    (
        &["shared"],
        Instead::Says("`animate` moves a thing from where it was to where it is"),
    ),
    (
        &["texture", "map", "image", "source"],
        Instead::Name("picture"),
    ),
    (&["alpha", "transparency"], Instead::Name("opacity")),
    (
        &[
            "pad",
            "pad_x",
            "pad_y",
            "margin",
            "gap",
            "align",
            "align_self",
            "justify",
            "area",
            "columns",
        ],
        Instead::Says("nothing arranges things in space. `at` says where each of them is"),
    ),
    (
        &["loop", "repeat", "spin"],
        Instead::Says(
            "an `enter` with `repeats` goes on and on: `Transition(rotate: 360deg, motion: linear(9s), repeats: .forever)`",
        ),
    ),
    (
        &["tooltip", "text", "caption"],
        Instead::Says("a `Pin` in it shows flat views at its place, such as a `Text`"),
    ),
];

/// A view of this kind where only the other kind can stand.
fn out_of_place(kind: ViewKind, span: Span, message: String) -> Diagnostic {
    match kind {
        ViewKind::Flat => Diagnostic::error("space.flat", span, message),
        ViewKind::Thing => Diagnostic::error("space.outside", span, message),
    }
}

/// For messages.
fn word(kind: ViewKind) -> &'static str {
    match kind {
        ViewKind::Flat => "a flat view",
        ViewKind::Thing => "a thing in space",
    }
}

/// The same for several.
fn words(kind: ViewKind) -> &'static str {
    match kind {
        ViewKind::Flat => "flat views",
        ViewKind::Thing => "things in space",
    }
}

impl<'a> Body<'_, 'a> {
    /// Reports a view of this kind if the block around the code holds others. `called` is its name, if it is a call.
    pub(super) fn stands_here(&mut self, kind: ViewKind, called: Option<Span>, span: Span) {
        // In a `Text` there are no other views at all, which is said there.
        if kind == self.holds.kind || self.in_text {
            return;
        }
        let around = self.inside.map(|(comp, _)| &self.c.comps[comp]);
        if around.is_some_and(|comp| comp.both_kinds.contains(&span)) {
            return;
        }
        let what = match called {
            Some(name) => format!("`{}`", self.shorten(name)),
            None => "this".to_owned(),
        };
        self.wrong_kind(kind, self.holds, &what, span);
    }

    /// Reports a view where one of another kind belongs.
    fn wrong_kind(&mut self, kind: ViewKind, holds: Holds<'a>, what: &str, span: Span) {
        if kind == ViewKind::Thing && self.is_beside(span) {
            return;
        }
        let message = format!(
            "{what} is {}, and only {} can stand here",
            word(kind),
            words(holds.kind)
        );
        let mut diagnostic = out_of_place(kind, span, message);
        if let Some(written) = holds.written {
            diagnostic = self.with_type(diagnostic, written, holds.kind, kind);
        }
        diagnostic = match kind {
            ViewKind::Thing => self.c.in_scene(diagnostic, &[span], self.env.module),
            ViewKind::Flat => self.before_scene(diagnostic, holds, span),
        };
        self.report(diagnostic);
    }

    /// Whether the thing before this one was just reported for standing here. Then its fix is for both.
    fn is_beside(&mut self, span: Span) -> bool {
        let module = self.env.module;
        let Some(last) = self.c.diagnostics.last() else {
            return false;
        };
        let before = last.fixes.last().and_then(|fix| fix.edits.first());
        let Some(before) = before.map(|edit| edit.span) else {
            return false;
        };
        let is_next = last.code == "space.outside" && self.c.are_beside(before, span);
        if is_next && let Some(mut last) = self.c.diagnostics.pop() {
            last.fixes.pop();
            let last = self.c.in_scene(last, &[before.to(span)], module);
            self.c.diagnostics.push(last);
        }
        is_next
    }

    /// Offers to write the type of another kind where the program says what a place holds.
    fn with_type(
        &self,
        diagnostic: Diagnostic,
        written: Span,
        from: ViewKind,
        to: ViewKind,
    ) -> Diagnostic {
        let Some(at) = self.c.text(written).find(from.name()) else {
            return diagnostic;
        };
        let start = written.start + at as u32;
        let name = Span::new(written.file, start, start + from.name().len() as u32);
        let mut edits = vec![Edit {
            span: name,
            text: to.name().to_owned(),
        }];
        if to == ViewKind::Thing {
            edits.extend(self.c.import_for_space(self.env.module, to.name()));
        }
        let title = format!("declare it as `{}`", to.name());
        diagnostic.fix_edits(FixStatus::Likely, title, edits)
    }

    /// Says where a flat view can go that stands among things.
    fn before_scene(&self, diagnostic: Diagnostic, holds: Holds<'a>, span: Span) -> Diagnostic {
        let diagnostic = diagnostic
            .note("a `Pin` in the scene shows flat views at a place there")
            .note("a `Box` can hold the scene, and after it what is seen in front of it");
        let Some((scene, block)) = holds.scene else {
            return diagnostic;
        };
        // Elsewhere in the scene it can use names that are only known there.
        if !block.stmts.iter().any(|stmt| stmt.span == span) {
            return diagnostic;
        }
        let source = &self.c.project.sources.file(span.file).text;
        let line = |at: u32| source[..at as usize].rfind('\n').map_or(0, |i| i + 1);
        let before = &source[line(scene.start)..scene.start as usize];
        let (own, end) = (line(span.start), span.end as usize);
        let rest = source[end..].find('\n').map_or(source.len(), |i| end + i);
        let is_alone = source[own..span.start as usize].trim().is_empty()
            && source[end..rest].trim().is_empty()
            && own > scene.start as usize;
        let (from, to) = match is_alone {
            // With the end of the line before it.
            true => (own - 1, rest),
            false => (span.start as usize, end),
        };
        let without = [
            source[scene.start as usize..from].trim_end_matches([' ', ';']),
            &source[to..scene.end as usize],
        ];
        if !before.trim().is_empty() {
            return diagnostic;
        }
        // The view was one step further inside than the scene, and still is.
        let new = format!(
            "Box {{\n{before}  {}\n{before}  {}\n{before}}}",
            without.concat().replace('\n', "\n  "),
            self.c.text(span),
        );
        diagnostic.fix(
            FixStatus::Likely,
            "show it in front of the scene",
            scene,
            new,
        )
    }

    /// Reports a value of the other kind for a place with the type `to`, if that is what is wrong.
    pub(in crate::body) fn is_wrong_kind(&mut self, value: &Expr, to: mosaic_ir::TyId) -> bool {
        let Some(wanted) = ViewKind::of(self.c.below_optionals(to)) else {
            return false;
        };
        let from = self.c.below_optionals(value.ty);
        let is_text = matches!(self.c.kind(from), Ty::Str);
        let kind = ViewKind::of(from).or(is_text.then_some(ViewKind::Flat));
        let Some(kind) = kind.filter(|kind| *kind != wanted) else {
            return false;
        };
        let what = match is_text {
            true => "a text",
            false => "this",
        };
        self.wrong_kind(kind, Holds::of(wanted), what, value.span);
        true
    }

    /// Reports a slot that holds views of another kind than the place where it is shown, also one that is a function. Otherwise
    /// the same as [`Self::stands_here`].
    pub(super) fn slot_stands_here(&mut self, value: &Expr, kind: ViewKind, span: Span) {
        let slot = match &value.kind {
            ExprKind::CallValue(called, _) => &**called,
            _ => value,
        };
        let declared = match (&slot.kind, self.inside) {
            (ExprKind::Cell(cell), Some((comp, _)))
                if kind != self.holds.kind
                    && matches!(self.c.program.comps[comp].cells[*cell].kind, CellKind::Prop) =>
            {
                let name = self.c.program.comps[comp].cells[*cell].name;
                let written = &self.c.comps[comp].written;
                written.iter().find_map(|one| match &one.member.kind {
                    MemberKind::Property(param) if param.name.name == name => {
                        Some((name, param.ty.as_ref()?.span))
                    }
                    _ => None,
                })
            }
            _ => None,
        };
        let Some((name, written)) = declared else {
            self.stands_here(kind, None, span);
            return;
        };
        let holds = self.holds.kind;
        let message = format!(
            "`{name}` holds {}, and only {} can stand here",
            words(kind),
            words(holds)
        );
        let diagnostic = out_of_place(kind, span, message);
        let diagnostic = diagnostic.label(written, "this type says what it holds");
        let diagnostic = self.with_type(diagnostic, written, kind, holds);
        self.report(diagnostic);
    }

    // Arguments

    /// Reports the name of an argument that a call of a thing doesn't take.
    pub(super) fn not_on_thing(&mut self, sig: &ViewSig, name: Ident, args: &[ast::Arg]) {
        let of = sig.sig.name;
        let text = name.name.as_str();
        let every = self.c.every_of(sig);
        let has = |name: &str| {
            let name = Symbol::new(name);
            (sig.prop(name).is_some() || every.prop(name).is_some()) && !is_given(sig, args, name)
        };
        let is_flat = self.c.every(ViewKind::Flat).prop(name.name).is_some();
        let mut diagnostic = Diagnostic::error(
            "space.argument",
            name.span,
            match is_flat {
                true => format!("`{of}` is a thing in space, which has no `{text}`"),
                false => format!("`{of}` has no property `{text}`"),
            },
        );
        if sig.event(name.name).is_some() {
            let note = format!("`{text}` is an event, which is handled with `on {text} => …`");
            self.report(diagnostic.note(note));
            return;
        }
        let params = sig.sig.params.iter().chain(&every.sig.params);
        let free = params.clone().map(|p| p.name);
        let free = free
            .filter(|n| !is_given(sig, args, *n))
            .map(Symbol::as_str);
        let close = similar(text, free).filter(|_| !is_flat);
        // Only lights shine somewhere.
        let of_lights = LIGHTS.iter().filter(|_| has("look_at") && has("shadows"));
        let is_line =
            every.prop(Symbol::new("scale")).is_none() && sig.prop(Symbol::new("points")).is_some();
        let of_lines = LINES.iter().filter(|_| is_line);
        let mut all = of_lights.chain(of_lines).chain(&INSTEAD);
        let instead = all.find(|(words, _)| words.contains(&text));
        diagnostic = match (close, instead.map(|(_, instead)| instead)) {
            (Some(better), _) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            (None, Some(Instead::Name(better))) if has(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                *better,
            ),
            (None, Some(Instead::Material(field))) if has("material") => {
                let value = args.iter().find_map(|arg| match &arg.kind {
                    ArgKind::Value {
                        name: Some(n),
                        value,
                        ..
                    } if n.span == name.span => Some((arg.span, self.c.text(value.span))),
                    _ => None,
                });
                match value {
                    Some((whole, value)) => {
                        let new = match *field {
                            "color" => format!("material: Material({value})"),
                            _ => format!("material: Material({field}: {value})"),
                        };
                        let mut edits = vec![Edit {
                            span: whole,
                            text: new,
                        }];
                        edits.extend(self.c.import_for_space(self.env.module, "Material"));
                        let title = "say it with the material";
                        diagnostic.fix_edits(FixStatus::Likely, title, edits)
                    }
                    None => diagnostic.note("its `material` says it"),
                }
            }
            (None, Some(Instead::Material(_))) => {
                diagnostic.note("the `material` of each `Mesh` says how it looks")
            }
            (None, Some(Instead::Says(what))) => diagnostic.note(*what),
            _ if is_flat && is_pin(sig) => diagnostic.note("the views in it can have it"),
            _ => {
                let own = sig.sig.params.iter().map(|p| p.name);
                let every = every.sig.params.iter().map(|p| p.name);
                let every = every.filter(|name| COMMON.contains(&name.as_str()));
                let names = own.chain(every).filter(|name| *name != "children");
                diagnostic.note(format!("it has {}", list_of_names(names)))
            }
        };
        self.report(diagnostic);
    }

    /// Reports what things can't do when they come or go: they have no place in the window, and take no room there.
    pub(super) fn way_of_thing(&mut self, value: &ast::Expr) {
        let (object, args) = match &value.kind {
            ast::ExprKind::Call(call) => (&call.callee, call.args.as_deref().unwrap_or(&[])),
            _ => (value, &[][..]),
        };
        // `.slide_up`, `Transition.slide_up`, and the same before `.after(…)` and `.with(…)`.
        let name = match &object.kind {
            ast::ExprKind::Member { object, name, .. }
                if matches!(name.name.as_str(), "after" | "with") =>
            {
                self.way_of_thing(object);
                None
            }
            ast::ExprKind::Member { name, .. } | ast::ExprKind::Implied(name) => Some(name),
            _ => None,
        };
        let no_px = "a thing isn't moved by lengths of the window when it comes or goes";
        let no_room = "a thing takes no room that others could be given";
        if let Some(name) = name {
            let why = match name.name.as_str() {
                "slide_up" | "slide_down" => no_px,
                "expand" => no_room,
                _ => return,
            };
            let diagnostic = Diagnostic::error("space.argument", name.span, why);
            let title = "only let it appear";
            self.report(diagnostic.fix(FixStatus::Likely, title, name.span, "fade"));
            return;
        }
        for arg in args {
            let ArgKind::Value {
                name: Some(name), ..
            } = &arg.kind
            else {
                continue;
            };
            let why = match name.name.as_str() {
                "offset_x" | "offset_y" => no_px,
                "collapse" => no_room,
                _ => continue,
            };
            let note = "`opacity`, `scale` and `rotate` are for things too, and `animate` moves them when `at` changes";
            self.report(Diagnostic::error("space.argument", arg.span, why).note(note));
        }
    }

    /// Reports what `origin` can't be: ways to line views up that name no point of a shape.
    pub(super) fn point_of_shape(&mut self, value: &Code) {
        let mut found = Vec::new();
        each_expr(&value.expr, &mut |e| {
            let ExprKind::Variant(case, _) = e.kind else {
                return;
            };
            let Ty::Enum(id, _) = *self.c.kind(e.ty) else {
                return;
            };
            let of = &self.c.program.enums[id];
            let name = of.cases[case as usize].name;
            let better = match name.as_str() {
                "stretch" => "center",
                "baseline" => "bottom",
                _ => return,
            };
            if of.name == "Align" {
                found.push((e.span, name, better));
            }
        });
        for (span, name, better) in found {
            self.report(
                Diagnostic::error(
                    "space.argument",
                    span,
                    format!("a shape has no point `.{name}`"),
                )
                .fix(
                    FixStatus::Likely,
                    format!("use `.{better}`"),
                    span,
                    format!(".{better}"),
                ),
            );
        }
    }

    /// Reports a handler for an event that a thing doesn't have.
    pub(super) fn no_event_of_thing(&mut self, sig: &ViewSig, name: Ident) {
        let of = sig.sig.name;
        let text = name.name;
        let diagnostic = Diagnostic::error(
            "space.argument",
            name.span,
            format!("`{of}` is a thing in space, which has no event `{text}`"),
        );
        let every = self.c.every_of(sig);
        let own = sig.events.iter().chain(&every.events);
        let own = own.map(|e| e.sig.name.as_str());
        let diagnostic = if let Some(better) = similar(text.as_str(), own) {
            diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            )
        } else if is_pin(sig) && self.c.every(ViewKind::Flat).event(text).is_some() {
            diagnostic.note(format!("the views in it can have `on {text}`"))
        } else if self.c.every(ViewKind::Flat).event(text).is_some() {
            diagnostic.note(format!(
                "the `Scene3D` that it is in has `on {text}`, for all of the picture"
            ))
        } else {
            diagnostic
        };
        self.report(diagnostic);
    }
}
