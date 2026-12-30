//! Arguments as CSS and other languages write them.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::super::Parser;
use crate::ast::{Arg, ArgKind, ArgMode, Expr, ExprKind, Ident, Stmt, StmtKind};
use crate::token::TokenKind as T;

/// Arguments that have several values in CSS.
const SEVERAL: &[&str] = &[
    "size",
    "pad",
    "padding",
    "margin",
    "gap",
    "radius",
    "border_radius",
    "border",
    "shadow",
    "box_shadow",
];

impl Parser<'_> {
    // Values.

    /// Behind the value of `name: …`, which has one: whether another follows, as in `pad: 8px 4px`.
    #[cold]
    pub(in super::super) fn at_second_value(&self, name: Ident) -> bool {
        SEVERAL.contains(&name.name.as_str()) && self.at_css_value() && !self.quiet()
    }

    fn at_css_value(&self) -> bool {
        self.same_line()
            && match self.tok.kind {
                T::Number | T::Color => true,
                T::Ident if self.nth(1) == T::LParen => {
                    matches!(self.word(), "rgb" | "rgba" | "hsl" | "oklch")
                }
                T::Ident => !matches!(self.nth(1), T::Colon | T::Eq),
                _ => false,
            }
    }

    /// `pad: 8px 4px`, `size: 10px 20px` and `border: 1px solid red`, from CSS, at the second value.
    #[cold]
    pub(in super::super) fn several_values(
        &mut self,
        name: Ident,
        mode: ArgMode,
        first: Expr,
    ) -> Expr {
        let second = self.tok.span;
        let message = format!(
            "`{}` has one value, but {} follows it",
            name.name,
            self.found_text()
        );
        let mut values = vec![first];
        while self.at_css_value() {
            values.push(self.beside(Self::postfix));
        }
        let span = values[0].span.to(self.prev.span);
        let (mut lengths, mut color, mut style) = (Vec::new(), None, "");
        for value in &values {
            match self.slice(value.span) {
                "0" => lengths.push("0px"),
                "solid" => {}
                "dashed" => style = ", .dashed",
                "dotted" => style = ", .dotted",
                text if text.starts_with(|c: char| c.is_ascii_digit()) => lengths.push(text),
                text if text.contains('.') && !text.starts_with("color.") => lengths.push(text),
                text => color = Some(text),
            }
        }
        // CSS leaves out what is the same on the other side.
        let sides = match lengths[..] {
            [a, b] => Some([a, b, a, b].join(", ")),
            [a, b, c] => Some([a, b, c, b].join(", ")),
            [_, _, _, _] => Some(lengths.join(", ")),
            _ => None,
        };
        let raw = if mode == ArgMode::Raw { "raw " } else { "" };
        let (note, new) = match (name.name.as_str(), &lengths[..], color) {
            ("size", [width, height], _) => (
                "The width and the height are two arguments.",
                Some(format!("width: {raw}{width}, height: {raw}{height}")),
            ),
            ("pad" | "padding", [y, x], _) => (
                "`Insets.xy` has one distance for the start and end, and one for the top and bottom.",
                Some(format!("Insets.xy(x: {x}, y: {y})")),
            ),
            ("pad" | "padding", ..) => (
                "`Insets` has a distance for the top, end, bottom and start, in this order.",
                sides.map(|sides| format!("Insets({sides})")),
            ),
            ("radius" | "border_radius", ..) => (
                "`Corners` has a radius for each corner, from `top_start` to `top_end`, `bottom_end` and `bottom_start`.",
                sides.map(|sides| format!("Corners({sides})")),
            ),
            ("border", [width], Some(color)) => (
                "`Border` has a color and a width.",
                Some(format!("Border({color}, {width}{style})")),
            ),
            ("shadow" | "box_shadow", ["0px", y, blur], Some(color)) => (
                "`Shadow.soft` makes a shadow from its parts.",
                Some(format!("Shadow.soft(y: {y}, blur: {blur}, color: {color})")),
            ),
            _ => ("", None),
        };
        let mut diagnostic = Diagnostic::error("syntax.argument", second, message);
        if !note.is_empty() {
            diagnostic = diagnostic.note(note);
        }
        if let Some(new) = new {
            let whole = match name.name == "size" {
                true => name.span.to(span),
                false => span,
            };
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("write `{new}`"), whole, new);
        }
        self.report(diagnostic);
        Expr {
            span,
            kind: ExprKind::Error,
        }
    }

    // Places.

    /// `set width = 4px` between arguments, at `set`.
    #[cold]
    pub(in super::super) fn set_among_args(&mut self) -> Arg {
        let set = self.tok.span;
        self.bump();
        let name = self.ident();
        let equals = self.tok.span;
        self.bump();
        let mode = self.arg_mode();
        let value = self.expr_after("`=`");
        let edits = vec![
            self.edit(set.start, name.span.start, ""),
            self.edit(name.span.end, equals.end, ":"),
        ];
        let message = format!(
            "`set` stands in templates and in the braces of `when`; an argument is written `{}: …`",
            name.name
        );
        self.report(Diagnostic::error("syntax.set", set, message).fix_edits(
            FixStatus::Certain,
            "write it as an argument",
            edits,
        ));
        Arg {
            span: self.span_from(set.start),
            kind: ArgKind::Value {
                name: Some(name),
                mode,
                value,
            },
        }
    }

    /// `on click { … }` behind `Text("a")`, and `footer: { … }` behind `Card { … }`: they belong to the view that ended on
    /// this line, and not to the one around it. False where none did.
    pub(super) fn args_behind_view(&mut self) -> bool {
        let end = self.prev.span.end;
        let Some((name, callee, parens)) = self.last_view(end) else {
            return false;
        };
        let mut args = Vec::new();
        let mut texts = Vec::new();
        let first = self.tok.span;
        while self.same_line() && self.at_stray_arg() {
            let Some((_, arg, text)) = self.loose_arg() else {
                break;
            };
            args.push(arg);
            texts.push(text);
            if self.at(T::Comma) {
                self.bump();
            }
        }
        let text = texts.join(", ");
        let insert = match parens {
            Some(parens) => {
                let before =
                    self.text[parens.start as usize + 1..parens.end as usize - 1].trim_end();
                let is_first = before.is_empty() || before.ends_with(',');
                let text = if is_first { text } else { format!(", {text}") };
                self.edit(parens.end - 1, parens.end - 1, text)
            }
            None => self.edit(callee, callee, format!("({text})")),
        };
        let removed = self.edit(end, self.prev.span.end, "");
        let message = format!(
            "what belongs to `{}` stands in its parentheses, and not behind it",
            self.slice(name)
        );
        let mut diagnostic = Diagnostic::error("syntax.argument", first, message);
        let is_closed = parens.is_none_or(|parens| self.slice(parens).ends_with(')'));
        if is_closed && !args.is_empty() && self.rest_of_line().is_none() {
            let edits = vec![insert, removed];
            diagnostic =
                diagnostic.fix_edits(FixStatus::Certain, "move it into the parentheses", edits);
        }
        self.report(diagnostic);
        if let Some(Stmt { kind, span }) = self.pool::<Stmt>().last_mut()
            && let StmtKind::Expr(view) = kind
            && let ExprKind::Call(call) = &mut view.kind
            && let Some(last) = args.last()
        {
            (span.end, view.span.end) = (last.span.end, last.span.end);
            call.args.get_or_insert_default().extend(args);
        }
        true
    }

    /// The name of the view that ended at `end`, where its parentheses could begin, and these if it has them.
    fn last_view(&mut self, end: u32) -> Option<(Span, u32, Option<Span>)> {
        let StmtKind::Expr(view) = &self.pool::<Stmt>().last()?.kind else {
            return None;
        };
        let ExprKind::Call(call) = &view.kind else {
            return None;
        };
        let name = match &call.callee.kind {
            ExprKind::Name(_) => call.callee.span,
            ExprKind::Member { name, .. } => name.span,
            _ => return None,
        };
        let (ends, parens) = (view.span.end, call.args_span);
        let children = call.children.as_ref().map(|c| c.span.start);
        let before = &self.text[..children.unwrap_or(ends) as usize];
        let is_view = ends == end && self.slice(name).starts_with(char::is_uppercase);
        is_view.then_some((name, before.trim_end().len() as u32, parens))
    }
}
