//! Arguments about the look of a view, and `when`.

use mosaic_abi::{Interaction, PropId};
use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::{
    Arm, Attr, BinaryOp, CellId, CellKind, Code, Const, Conversion, Expr, ExprKind, Local, LocalId,
    Pattern, PatternVar, StyleCond, TyId, TypeTable, UnaryOp, ViewKind,
};
use mosaic_syntax::ast::{self, Ident, StyleKind};

use super::super::Body;
use super::args::Use;
use super::command::{COMMAND, COMMANDS};
use super::dead::Before;
use super::sheet::{Own, Sheet, Styling, moved, part};
use crate::comps::{InstanceKind, ViewTarget};

/// What the runtime takes for `column_span: .all`. No grid has as many columns.
pub(crate) const ALL_COLUMNS: i128 = i32::MAX as i128;

/// How specific a name is. In one list of arguments, the more specific one wins, wherever it stands.
pub(super) const RANKS: usize = 3;

/// Values for properties of a node, by how specific their names are.
#[derive(Default)]
pub(super) struct Ranked([Vec<Attr>; RANKS]);

impl Ranked {
    /// How many there are of each rank.
    pub fn counts(&self) -> [usize; RANKS] {
        std::array::from_fn(|rank| self.0[rank].len())
    }

    /// Those that came after a time when there were this many, with their ranks.
    pub fn since(&self, counts: &[usize; RANKS]) -> impl Iterator<Item = (usize, &Attr)> {
        let ranks = self.0.iter().zip(counts).enumerate();
        ranks.flat_map(|(rank, (attrs, count))| attrs[*count..].iter().map(move |a| (rank, a)))
    }

    /// Puts them together.
    pub fn sheet(self, types: &TypeTable) -> Sheet {
        let mut sheet = Sheet::default();
        for attrs in self.0 {
            // Of equal ones, as two edges that both say something about the color, the later one counts.
            for attr in attrs {
                let one = Sheet {
                    attrs: vec![attr],
                    rules: Vec::new(),
                };
                sheet.over(one, types);
            }
        }
        sheet
    }
}

impl<'a> Body<'_, 'a> {
    /// Splits an argument into the properties that it stands for.
    pub(super) fn attrs(&mut self, name: Symbol, value: Code, out: &mut Ranked) {
        use PropId as P;
        if self.c.has_error(value.expr.ty) {
            return;
        }
        let with = |expr: Expr| Code {
            locals: value.locals.clone(),
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        let mut set = |rank: usize, prop: PropId, expr: Expr| {
            let value = with(expr);
            out.0[rank].push(Attr { prop, value });
        };
        let whole = &value.expr;
        let px = |index| part(whole, index, TypeTable::PX);
        match name.as_str() {
            "size" => {
                set(0, P::Width, whole.clone());
                set(0, P::Height, whole.clone());
            }
            // Open, closed or neither. The scene has one type for this and for check marks.
            "expanded" => {
                let Some(state) = self.c.style_enum("Tristate") else {
                    return;
                };
                let known = match &whole.kind {
                    ExprKind::Convert(Conversion::Wrap, known) => known,
                    _ => whole,
                };
                let state = self.convert(known.clone(), state, whole.span);
                set(1, P::Expanded, state);
            }
            "width" => set(1, P::Width, whole.clone()),
            "height" => set(1, P::Height, whole.clone()),
            "pad" => {
                for (i, prop) in [P::PadTop, P::PadEnd, P::PadBottom, P::PadStart]
                    .into_iter()
                    .enumerate()
                {
                    set(0, prop, px(i));
                }
            }
            "pad_x" => {
                set(1, P::PadStart, whole.clone());
                set(1, P::PadEnd, whole.clone());
            }
            "pad_y" => {
                set(1, P::PadTop, whole.clone());
                set(1, P::PadBottom, whole.clone());
            }
            "pad_top" => set(2, P::PadTop, whole.clone()),
            "pad_end" => set(2, P::PadEnd, whole.clone()),
            "pad_bottom" => set(2, P::PadBottom, whole.clone()),
            "pad_start" => set(2, P::PadStart, whole.clone()),
            "radius" => {
                let corners = [
                    P::RadiusTopStart,
                    P::RadiusTopEnd,
                    P::RadiusBottomEnd,
                    P::RadiusBottomStart,
                ];
                for (i, prop) in corners.into_iter().enumerate() {
                    set(0, prop, px(i));
                }
            }
            "border" => {
                let Some(style) = self.c.style_enum("LineStyle") else {
                    return;
                };
                for edge in 0..4 {
                    set(0, P::BORDER_WIDTHS[edge], px(1));
                    set(0, P::BORDER_COLORS[edge], part(whole, 0, TypeTable::COLOR));
                    set(0, P::BORDER_STYLES[edge], part(whole, 2, style));
                }
            }
            "border_x" | "border_y" | "border_top" | "border_end" | "border_bottom"
            | "border_start" => {
                let Some(style) = self.c.style_enum("LineStyle") else {
                    return;
                };
                let (rank, edges): (_, &[usize]) = match name.as_str() {
                    "border_x" => (1, &[1, 3]),
                    "border_y" => (1, &[0, 2]),
                    "border_top" => (2, &[0]),
                    "border_end" => (2, &[1]),
                    "border_bottom" => (2, &[2]),
                    _ => (2, &[3]),
                };
                for &edge in edges {
                    set(rank, P::BORDER_WIDTHS[edge], px(1));
                    set(
                        rank,
                        P::BORDER_COLORS[edge],
                        part(whole, 0, TypeTable::COLOR),
                    );
                    set(rank, P::BORDER_STYLES[edge], part(whole, 2, style));
                }
            }
            "min_width" | "max_width" | "min_height" | "max_height" => {
                if let Some(props) = super::limits::props(name.as_str()) {
                    out.0[1].extend(self.limit(name, props, value));
                }
            }
            "label" => {
                for (prop, value) in self.label(&value) {
                    out.0[0].push(Attr { prop, value });
                }
            }
            "offset_x" | "offset_y" => {
                let (length, share) = match name.as_str() {
                    "offset_x" => (P::OffsetX, P::OffsetXPart),
                    _ => (P::OffsetY, P::OffsetYPart),
                };
                set(1, length, px(0));
                // Also if it is 0, so that a rule with a length alone ends the part that was there before.
                set(1, share, part(whole, 1, TypeTable::RATIO));
            }
            "column_span" => {
                let value = self.column_span(value);
                out.0[1].push(Attr {
                    prop: P::ColumnSpan,
                    value,
                });
            }
            "rows" => {
                // A list of columns is written the same way, and what takes that takes this too.
                let Some(tracks) = self.lang_enum("Tracks") else {
                    return;
                };
                let Some(list) = self.c.case_number(tracks, "list") else {
                    return;
                };
                let kind = ExprKind::Variant(list, vec![whole.clone()]);
                set(1, P::Rows, Expr::new(kind, tracks, whole.span));
            }
            "position" => {
                let (Some(goal), Some(align), Some(point)) = (
                    self.c.enum_called("ScrollGoal"),
                    self.c.enum_called("ScrollAlign"),
                    self.c.struct_called("Point"),
                ) else {
                    return;
                };
                // In the order of the fields of `ScrollPosition`.
                let offset = part(whole, 0, point);
                set(1, P::ScrollX, part(&offset, 0, TypeTable::PX));
                set(1, P::ScrollY, part(&offset, 1, TypeTable::PX));
                set(1, P::ScrollGoal, part(whole, 3, goal));
                set(1, P::ScrollName, part(whole, 4, TypeTable::STR));
                set(1, P::ScrollAlign, part(whole, 5, align));
            }
            "selection" => {
                for (prop, value) in self.selection(&value) {
                    out.0[1].push(Attr { prop, value });
                }
            }
            "animate" => {
                let plain = self.c.plain_motions().and_then(|plain| plain.of(whole));
                set(1, P::Animate, plain.unwrap_or_else(|| whole.clone()));
            }
            other => {
                if let Some(prop) = PropId::from_name(other) {
                    set(1, prop, whole.clone());
                }
            }
        }
    }

    /// A `ColumnSpan` as a number.
    fn column_span(&mut self, value: Code) -> Code {
        let Code {
            mut locals, expr, ..
        } = value;
        let span = expr.span;
        let int = |kind: ExprKind| Expr::new(kind, TypeTable::INT, span);
        let all = int(ExprKind::Const(Const::Int(ALL_COLUMNS)));
        let expr = match expr.kind {
            // Messages about the number are about all of `.count(2)`.
            ExprKind::Variant(0, mut parts) if parts.len() == 1 => Expr {
                span,
                ..parts.remove(0)
            },
            ExprKind::Variant(..) => all,
            _ => {
                let count = locals.push(Local {
                    name: Symbol::EMPTY,
                    ty: TypeTable::INT,
                    mutable: false,
                    span,
                });
                let bound = Pattern::Bind(PatternVar::Local(count));
                let arm = |pattern: Pattern, body: Expr| Arm {
                    pattern,
                    guard: None,
                    body,
                };
                let arms = vec![
                    arm(
                        Pattern::Variant(0, vec![bound]),
                        int(ExprKind::Local(count)),
                    ),
                    arm(Pattern::Any, all),
                ];
                int(ExprKind::Match(Box::new(expr), arms))
            }
        };
        Code {
            locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        }
    }

    /// Takes a `Label` apart: into its text, and whether the view is hidden from assistive technology.
    fn label(&mut self, value: &Code) -> Vec<(PropId, Code)> {
        let whole = &value.expr;
        let span = whole.span;
        let with = |locals: IndexVec<LocalId, Local>, expr: Expr| Code {
            locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        let yes = Expr::new(ExprKind::Const(Const::Bool(true)), TypeTable::BOOL, span);
        match &whole.kind {
            ExprKind::Variant(0, parts) if parts.len() == 1 => {
                return vec![(PropId::Label, with(value.locals.clone(), parts[0].clone()))];
            }
            ExprKind::Variant(1, _) => {
                return vec![(PropId::Hidden, with(IndexVec::new(), yes))];
            }
            _ => {}
        }
        let mut one_case = |case: u32, parts: Vec<Pattern>, shown: Expr| {
            let optional = self.c.optional(shown.ty);
            let arms = vec![
                Arm {
                    pattern: Pattern::Variant(case, parts),
                    guard: None,
                    body: Expr::new(ExprKind::Some(Box::new(shown)), optional, span),
                },
                Arm {
                    pattern: Pattern::Any,
                    guard: None,
                    body: Expr::new(ExprKind::None, optional, span),
                },
            ];
            let kind = ExprKind::Match(Box::new(whole.clone()), arms);
            Expr::new(kind, optional, span)
        };
        let mut locals = value.locals.clone();
        let text = locals.push(Local {
            name: Symbol::EMPTY,
            ty: TypeTable::STR,
            mutable: false,
            span,
        });
        let shown = Expr::new(ExprKind::Local(text), TypeTable::STR, span);
        let bound = Pattern::Bind(PatternVar::Local(text));
        let text = one_case(0, vec![bound], shown);
        let is_hidden = one_case(1, Vec::new(), yes);
        vec![
            (PropId::Label, with(locals, text)),
            (PropId::Hidden, with(value.locals.clone(), is_hidden)),
        ]
    }

    /// Takes a `TextRange?` apart. The parts are unset without one.
    fn selection(&mut self, value: &Code) -> Vec<(PropId, Code)> {
        let whole = &value.expr;
        let span = whole.span;
        // In the order of the fields of `TextRange`.
        let parts = [
            (PropId::SelectionStart, TypeTable::INT),
            (PropId::SelectionEnd, TypeTable::INT),
            (PropId::CaretFirst, TypeTable::BOOL),
        ]
        .into_iter()
        .enumerate();
        let with = |locals: IndexVec<LocalId, Local>, expr: Expr| Code {
            locals,
            expr,
            deps: Default::default(),
            needs_size: false,
        };
        let known = match &whole.kind {
            ExprKind::None => return Vec::new(),
            ExprKind::Some(range) | ExprKind::Convert(Conversion::Wrap, range) => Some(range),
            _ => None,
        };
        if let Some(range) = known {
            let parts = parts.map(|(i, (prop, ty))| {
                let value = with(value.locals.clone(), part(range, i, ty));
                (prop, value)
            });
            return parts.collect();
        }
        let Some(range) = self.c.struct_called("TextRange") else {
            return Vec::new();
        };
        let mut locals = value.locals.clone();
        let bound = locals.push(Local {
            name: Symbol::EMPTY,
            ty: range,
            mutable: false,
            span,
        });
        let range = Expr::new(ExprKind::Local(bound), range, span);
        let parts = parts.map(|(i, (prop, ty))| {
            let optional = self.c.optional(ty);
            let some = ExprKind::Some(Box::new(part(&range, i, ty)));
            let arm = |pattern: Pattern, kind: ExprKind| Arm {
                pattern,
                guard: None,
                body: Expr::new(kind, optional, span),
            };
            let arms = vec![
                arm(
                    Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(bound)))),
                    some,
                ),
                arm(Pattern::Any, ExprKind::None),
            ];
            let kind = ExprKind::Match(Box::new(whole.clone()), arms);
            (prop, with(locals.clone(), Expr::new(kind, optional, span)))
        });
        parts.collect()
    }

    // Rules

    /// `when c { … }`. `is_live` says that a condition around it depends on the pointer or the focus.
    pub(super) fn rule(
        &mut self,
        of: &Use<'a>,
        cond: &'a ast::Expr,
        styles: &'a [ast::Style],
        is_live: bool,
    ) -> Styling {
        let before = self.flow.fork();
        let is_live = is_live || self.has_interaction(cond);
        let at = cond.span;
        let cond = self.style_cond(cond);
        if of.sig.shows() == ViewKind::Thing {
            self.no_state_of_thing(&of.sig, &cond, at);
        }
        let outer = self.open_rule(&cond, at);
        let body = self.styles(of, styles, is_live);
        self.close_rule(outer);
        self.flow.back(before);
        body.when(&cond)
    }

    /// The block of a rule: `set`s win over templates, and rules inside over both.
    pub(super) fn styles(
        &mut self,
        of: &Use<'a>,
        styles: &'a [ast::Style],
        is_live: bool,
    ) -> Styling {
        let mut all = Styling::default();
        let mut rules = Styling::default();
        let mut own = Vec::new();
        let mut ranked = Ranked::default();
        self.open_rules();
        for style in styles {
            match &style.kind {
                StyleKind::Use(template) if self.is_gesture(&template.name) => {
                    self.gesture_in_rule(&template.name);
                }
                StyleKind::Use(template) => {
                    let template = self.template_in_style(of, template, is_live);
                    all.over(template, &self.c.program.types);
                }
                StyleKind::Set { name, raw, value } => {
                    let before = Before::of(&ranked, &own);
                    self.set(of, *name, *raw, value, is_live, &mut ranked, &mut own);
                    let place = (name.name, name.span, style.span);
                    self.wrote_style(place, &before, &ranked, &own);
                }
                StyleKind::When { cond, rules: inner } => {
                    let inner = self.rule(of, cond, inner, is_live);
                    rules.over(inner, &self.c.program.types);
                }
            }
        }
        self.close_rules();
        let types = &self.c.program.types;
        let sheet = ranked.sheet(types);
        all.over(Styling { sheet, own }, types);
        all.over(rules, types);
        all
    }

    /// `set name = value`
    #[allow(clippy::too_many_arguments)]
    fn set(
        &mut self,
        of: &Use<'a>,
        name: Ident,
        raw: bool,
        value: &'a ast::Expr,
        is_live: bool,
        ranked: &mut Ranked,
        own: &mut Vec<Own>,
    ) {
        self.raw_in_branches(value);
        if name.name == Symbol::EMPTY {
            self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
            return;
        }
        let is_node = matches!(of.sig.target, ViewTarget::Node(_));
        if let Some(prop) = of.sig.prop(name.name) {
            self.c.index.refer(name.span, of.sig.prop_defs[prop]);
            let ty = of.types[prop];
            let value = self.styled(name.name, raw, value, ty);
            if is_node && ViewKind::of(ty).is_some() {
                self.not_in_rule(name, "is a view, which can't depend on a condition here");
            } else if is_node {
                self.attrs(name.name, value, ranked);
            } else if is_live {
                self.not_in_rule(
                    name,
                    "is a property of the component, whose code can't know about the pointer and the focus",
                );
            } else {
                own.push(Own {
                    prop,
                    cond: None,
                    value,
                });
            }
            return;
        }
        let Some(prop) = of.every.prop(name.name) else {
            self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
            if of.on.is_some() {
                self.unknown_property(&of.sig, name, &[]);
            }
            return;
        };
        self.c.index.refer(name.span, of.every.prop_defs[prop]);
        let ty = of.every.sig.params[prop].ty;
        let value = self.styled(name.name, raw, value, ty);
        if ["theme", "direction", "carry", COMMAND, COMMANDS].contains(&name.name.as_str()) {
            self.only_for_the_whole(name);
            return;
        }
        self.attrs(name.name, value, ranked);
    }

    /// The value of an argument about looks.
    pub(super) fn styled(
        &mut self,
        name: Symbol,
        raw: bool,
        value: &'a ast::Expr,
        ty: TyId,
    ) -> Code {
        let code = if name.as_str() == PropId::Exit.name() {
            self.when_leaving(|b| b.code(|b| b.check(value, ty)))
        } else {
            self.code(|b| b.check(value, ty))
        };
        if raw {
            self.c.notes.raw(value);
        } else {
            self.written_out(name, value, &code.expr);
        }
        code
    }

    /// The theme decides which templates there are, so nothing that depends on it can choose one. And what code reads as `direction` in a view
    /// has to be known where the view is written.
    fn only_for_the_whole(&mut self, name: Ident) {
        if self.is_template() {
            let what = match name.name.as_str() {
                "theme" => {
                    "a template can't set the theme, which decides what tokens and templates mean"
                }
                "carry" => "a template is about the look, and what a view carries is no part of it",
                COMMAND | COMMANDS => {
                    "a template is about the look, and what a view does is no part of it"
                }
                _ => "a template can't set the direction, which all code in the view reads",
            };
            self.report(
                Diagnostic::error("template.property", name.span, what).note(format!(
                    "give the view an argument `{}: …` where the template is used",
                    name.name
                )),
            );
        } else {
            self.not_in_rule(
                name,
                "is one for the whole view, so it can't depend on a condition",
            );
        }
    }

    fn not_in_rule(&mut self, name: Ident, why: &str) {
        self.report(Diagnostic::error(
            "style.rule_property",
            name.span,
            format!("`{}` {why}", name.name),
        ));
    }

    // Conditions

    /// The name of something that only the running program knows about a view, such as `hovered`.
    fn interaction(&mut self, name: Symbol) -> Option<Interaction> {
        let found = Interaction::from_name(name.as_str())?;
        (!self.is_near(name)).then_some(found)
    }

    /// What `hovered` and the like mean in a rule if the code around has the same name: what it is there, and what
    /// it would mean without it.
    fn own_name(&self, e: &ast::Expr) -> Option<(Interaction, String, &'static str)> {
        let name = match &e.kind {
            ast::ExprKind::Paren(inner) => return self.own_name(inner),
            ast::ExprKind::Name(name) => *name,
            _ => return None,
        };
        if !self.in_rule || !self.is_near(name) {
            return None;
        }
        let found = Interaction::from_name(name.as_str())?;
        let is_local = self.names.iter().any(|(n, _)| *n == name);
        let member = self.instance_name(name).filter(|_| !is_local);
        let what = match (member.map(|m| m.kind), self.comp()) {
            (Some(InstanceKind::Cell(cell, _)), Some(comp)) => {
                let of = self.c.comps[comp].name;
                match self.c.program.comps[comp].cells[cell].kind {
                    CellKind::State(_) => format!("a state of `{of}`"),
                    CellKind::Prop => format!("a property of `{of}`"),
                    _ => format!("a value of `{of}`"),
                }
            }
            _ => "a value of the code around".to_owned(),
        };
        let asked = match found {
            Interaction::Hovered => "whether the pointer is on this view",
            Interaction::Pressed => "whether this view is pressed",
            Interaction::Focused | Interaction::FocusVisible => "whether this view has the focus",
            Interaction::Disabled => "whether this view is disabled",
            Interaction::Selected => "whether this view is selected",
            Interaction::Checked => "whether this view is checked",
            Interaction::Carried => "whether this view is carried",
            Interaction::Targeted => "whether what is carried would go to this view",
        };
        Some((found, what, asked))
    }

    /// Warns about a `when hovered` that asks something else than the view.
    pub(in crate::body) fn not_the_view(&mut self, e: &ast::Expr) {
        let Some((found, what, asked)) = self.own_name(e) else {
            return;
        };
        // A component that is given `selected` nearly always means the same with it.
        if matches!(
            found,
            Interaction::Hovered | Interaction::Pressed | Interaction::Focused
        ) {
            let name = found.name();
            self.report(
                Diagnostic::warning(
                    "style.own_name",
                    e.span,
                    format!("`{name}` is {what} here, and not {asked}"),
                )
                .note(format!(
                    "if it has another name, such as `is_{name}`, `when {name}` asks the view"
                )),
            );
        }
    }

    /// Reports a `when selected` where `selected` isn't a `bool`, because it is something else than what the view knows.
    pub(in crate::body) fn own_in_rule(&mut self, e: &ast::Expr, ty: TyId) -> bool {
        let Some((found, what, asked)) = self.own_name(e) else {
            return false;
        };
        if !self.c.has_error(ty) {
            let (name, shown) = (found.name(), self.show(ty));
            self.report(
                Diagnostic::error(
                    "type.mismatch",
                    e.span,
                    format!("`{name}` is {what} here, a `{shown}`, and not {asked}"),
                )
                .note(format!(
                    "compare it with what this view shows, such as `when {name} == i`"
                ))
                .note(format!(
                    "if it has another name, `when {name}` asks the view"
                )),
            );
        }
        true
    }

    /// Whether a condition uses one of these names where it can.
    fn has_interaction(&mut self, e: &'a ast::Expr) -> bool {
        match &e.kind {
            ast::ExprKind::Paren(inner) | ast::ExprKind::Unary(ast::UnaryOp::Not, inner) => {
                self.has_interaction(inner)
            }
            ast::ExprKind::Binary(ast::BinaryOp::And | ast::BinaryOp::Or, a, b) => {
                self.has_interaction(a) || self.has_interaction(b)
            }
            ast::ExprKind::Name(name) => self.interaction(*name).is_some(),
            _ => self.compared(e).is_some(),
        }
    }

    /// The name in `hovered == false` or `hovered is true`, and whether it has to hold.
    fn compared(&mut self, e: &ast::Expr) -> Option<(Interaction, bool)> {
        let bool_of = |e: &ast::Expr| match e.kind {
            ast::ExprKind::Bool(value) => Some(value),
            _ => None,
        };
        let (name, value) = match &e.kind {
            ast::ExprKind::Binary(op @ (ast::BinaryOp::Eq | ast::BinaryOp::Ne), a, b) => {
                let (name, value) = match (bool_of(a), bool_of(b)) {
                    (None, Some(value)) => (a, value),
                    (Some(value), None) => (b, value),
                    _ => return None,
                };
                (name, value == (*op == ast::BinaryOp::Eq))
            }
            ast::ExprKind::Is(name, pattern) => match &pattern.kind {
                ast::PatternKind::Literal(value) => (name, bool_of(value)?),
                _ => return None,
            },
            _ => return None,
        };
        match name.kind {
            ast::ExprKind::Name(name) => Some((self.interaction(name)?, value)),
            _ => None,
        }
    }

    /// The condition of a rule.
    pub(super) fn style_cond(&mut self, e: &'a ast::Expr) -> StyleCond {
        if !self.has_interaction(e) {
            let outer = std::mem::replace(&mut self.in_rule, true);
            let reported = self.c.diagnostics.len();
            let code = self.code(|b| {
                let value = b.condition(e);
                b.assume(&value, true);
                value
            });
            self.in_rule = outer;
            // `hovered == pressed` is one mistake.
            let mut found = self.c.diagnostics.split_off(reported);
            let mut is_first = true;
            found.retain(|d| d.code != "style.condition" || std::mem::take(&mut is_first));
            self.c.diagnostics.append(&mut found);
            return self.c.native(self.here().0, code);
        }
        match &e.kind {
            ast::ExprKind::Paren(inner) => self.style_cond(inner),
            ast::ExprKind::Unary(_, inner) => StyleCond::Not(Box::new(self.style_cond(inner))),
            ast::ExprKind::Name(name) => {
                self.c.index.types.push((e.span, TypeTable::BOOL));
                match self.interaction(*name) {
                    Some(found) => StyleCond::Interaction(found),
                    None => StyleCond::All(Vec::new()),
                }
            }
            ast::ExprKind::Binary(op @ (ast::BinaryOp::And | ast::BinaryOp::Or), ..) => {
                let mut parts = Vec::new();
                operands(e, *op, &mut parts);
                // What isn't about the view stays together, because one part can rely on those before it.
                let mut all = Vec::new();
                let mut others = Vec::new();
                for part in parts {
                    if self.has_interaction(part) {
                        all.push(self.style_cond(part));
                    } else {
                        others.push(part);
                    }
                }
                let is_and = *op == ast::BinaryOp::And;
                if !others.is_empty() {
                    let before = self.flow.fork();
                    let outer = std::mem::replace(&mut self.in_rule, true);
                    let code = self.code(|b| b.joined_conditions(&others, is_and));
                    self.in_rule = outer;
                    if !is_and {
                        self.flow.back(before);
                    }
                    all.push(self.c.native(self.here().0, code));
                }
                if is_and {
                    StyleCond::All(all)
                } else {
                    StyleCond::Any(all)
                }
            }
            _ => {
                let Some((found, holds)) = self.compared(e) else {
                    return StyleCond::All(Vec::new());
                };
                let name = found.name();
                let new = if holds {
                    name.to_owned()
                } else {
                    format!("!{name}")
                };
                let message =
                    format!("`{name}` is a condition itself, and nothing can be compared with it");
                self.report(Diagnostic::error("style.condition", e.span, message).fix(
                    FixStatus::Certain,
                    format!("write `{new}`"),
                    e.span,
                    new,
                ));
                let cond = StyleCond::Interaction(found);
                if holds {
                    cond
                } else {
                    StyleCond::Not(Box::new(cond))
                }
            }
        }
    }

    fn joined_conditions(&mut self, parts: &[&'a ast::Expr], is_and: bool) -> Expr {
        let mut all: Option<Expr> = None;
        for part in parts {
            let value = self.condition(part);
            self.assume(&value, is_and);
            all = Some(match all {
                None => value,
                Some(before) => {
                    let span = before.span.to(value.span);
                    let (a, b) = (Box::new(before), Box::new(value));
                    let kind = match is_and {
                        true => ExprKind::And(a, b),
                        false => ExprKind::Or(a, b),
                    };
                    Expr::new(kind, TypeTable::BOOL, span)
                }
            });
        }
        all.unwrap_or_else(|| self.error(Span::default()))
    }

    /// A condition as code, for properties that the component has itself. `None` if only the running program knows it.
    pub(super) fn cond_value(
        &mut self,
        cond: &StyleCond,
        locals: &mut IndexVec<LocalId, Local>,
        span: Span,
    ) -> Option<Expr> {
        let (comp, _) = self.here();
        let bool_of = |kind| Expr::new(kind, TypeTable::BOOL, span);
        Some(match cond {
            StyleCond::Interaction(_) => return None,
            StyleCond::Dark => bool_of(ExprKind::Cell(self.c.fact_cell(comp, "dark"))),
            StyleCond::ReducedMotion => {
                bool_of(ExprKind::Cell(self.c.fact_cell(comp, "reduced_motion")))
            }
            StyleCond::CanHover => bool_of(ExprKind::Cell(self.c.fact_cell(comp, "can_hover"))),
            StyleCond::SelfWidth(from, below) => {
                let cell = self.c.fact_cell(comp, "self.width");
                in_range(cell, *from, *below, span)
            }
            StyleCond::WindowWidth(from, below) => {
                let cell = self.c.fact_cell(comp, "window.width");
                in_range(cell, *from, *below, span)
            }
            StyleCond::Code(code) => moved(&code.locals, code.expr.clone(), locals),
            StyleCond::Not(inner) => {
                let inner = self.cond_value(inner, locals, span)?;
                bool_of(ExprKind::Unary(UnaryOp::Not, Box::new(inner)))
            }
            StyleCond::All(parts) | StyleCond::Any(parts) => {
                let is_and = matches!(cond, StyleCond::All(_));
                let mut all: Option<Expr> = None;
                for part in parts {
                    let part = Box::new(self.cond_value(part, locals, span)?);
                    all = Some(match all {
                        None => *part,
                        Some(before) if is_and => bool_of(ExprKind::And(Box::new(before), part)),
                        Some(before) => bool_of(ExprKind::Or(Box::new(before), part)),
                    });
                }
                all.unwrap_or_else(|| bool_of(ExprKind::Const(Const::Bool(is_and))))
            }
        })
    }
}

/// A test whether a size is in a range.
pub(super) fn in_range(cell: CellId, from: Option<f64>, below: Option<f64>, span: Span) -> Expr {
    let test = |op, limit: f64| {
        let size = Expr::new(ExprKind::Cell(cell), TypeTable::PX, span);
        let limit = Expr::new(ExprKind::Const(Const::Float(limit)), TypeTable::PX, span);
        let kind = ExprKind::Binary(op, Box::new(size), Box::new(limit));
        Expr::new(kind, TypeTable::BOOL, span)
    };
    let from = from.map(|from| test(BinaryOp::Ge, from));
    let below = below.map(|below| test(BinaryOp::Lt, below));
    match (from, below) {
        (Some(a), Some(b)) => Expr::new(
            ExprKind::And(Box::new(a), Box::new(b)),
            TypeTable::BOOL,
            span,
        ),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => Expr::new(ExprKind::Const(Const::Bool(true)), TypeTable::BOOL, span),
    }
}

/// The parts of a chain of the same operator.
fn operands<'a>(e: &'a ast::Expr, op: ast::BinaryOp, out: &mut Vec<&'a ast::Expr>) {
    match &e.kind {
        ast::ExprKind::Paren(inner) => operands(inner, op, out),
        ast::ExprKind::Binary(found, a, b) if *found == op => {
            operands(a, op, out);
            operands(b, op, out);
        }
        _ => out.push(e),
    }
}
