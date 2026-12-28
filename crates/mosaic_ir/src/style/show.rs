//! Styles as text, for tests and tools.

use std::fmt::Write as _;

use mosaic_abi::PropId;

use super::{Cond, Layer, Source, StyleValue, Styles, Widths};
use crate::{CompId, Program, print};

impl Styles {
    /// A layer as text: its style, then its slots in order, then its events. `comp` is the component that its code belongs to.
    ///
    /// ```text
    /// background: color.accent
    /// when hovered && $0 { opacity: $1  width: Extent.px(80.0) }
    /// $0 = @open
    /// $1 as F32, some $2 = @faded
    /// on click hover
    /// ```
    pub fn show(&self, program: &Program, comp: Option<CompId>, layer: &Layer<'_>) -> String {
        let mut out = String::new();
        let style = &self[layer.style];
        for value in &style.base {
            entry(program, value, &mut out);
            out.push('\n');
        }
        for rule in &style.rules {
            out.push_str("when ");
            cond(&rule.cond, false, &mut out);
            out.push_str(" { ");
            for value in &rule.values {
                entry(program, value, &mut out);
                out.push_str("  ");
            }
            out.pop();
            out.push_str("}\n");
        }
        for slot in &layer.slots {
            let _ = write!(out, "${} as {:?}", slot.index, slot.kind);
            if let Some(some) = slot.some {
                let _ = write!(out, ", some ${some}");
            }
            out.push_str(" = ");
            match slot.source {
                Source::Code { code, expr } => {
                    out.push_str(&print::expr(program, comp, &code.locals, expr));
                }
                Source::SelfWidth(range) => widths("self", range, &mut out),
            }
            out.push('\n');
        }
        if !layer.events.is_empty() {
            out.push_str("on");
            for event in layer.events.iter() {
                let _ = write!(out, " {}", event.name());
            }
            out.push('\n');
        }
        out
    }
}

fn entry(program: &Program, (prop, value): &(PropId, StyleValue), out: &mut String) {
    let _ = write!(out, "{}: ", prop.name());
    match value {
        StyleValue::Const(c) => {
            out.push_str(&print::expr(program, None, &Default::default(), c.expr()));
        }
        StyleValue::Token(id) => out.push_str(program.tokens[*id].name.as_str()),
        StyleValue::Slot(index) => {
            let _ = write!(out, "${index}");
        }
    }
}

fn cond(c: &Cond, inside: bool, out: &mut String) {
    let mut list = |parts: &[Cond], op: &str, empty: &str| {
        if parts.is_empty() {
            out.push_str(empty);
            return;
        }
        if inside {
            out.push('(');
        }
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                out.push_str(op);
            }
            cond(part, true, out);
        }
        if inside {
            out.push(')');
        }
    };
    match c {
        Cond::All(parts) => list(parts, " && ", "true"),
        Cond::Any(parts) => list(parts, " || ", "false"),
        Cond::Interaction(what) => out.push_str(what.name()),
        Cond::Dark => out.push_str("dark"),
        Cond::ReducedMotion => out.push_str("reduced_motion"),
        Cond::CanHover => out.push_str("can_hover"),
        Cond::SelfWidth(range) => widths("self", *range, out),
        Cond::WindowWidth(range) => widths("window", *range, out),
        Cond::Slot(index) => {
            let _ = write!(out, "${index}");
        }
        Cond::Not(inner) => {
            out.push('!');
            cond(inner, true, out);
        }
    }
}

fn widths(of: &str, range: Widths, out: &mut String) {
    let _ = write!(out, "{of}.width in {}..<{}", range.from, range.below);
}
