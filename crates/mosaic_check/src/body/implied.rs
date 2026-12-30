//! `.name`, where the type that is expected says what has the name.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::Ident;

use super::meant::{COLORS, ICON, WEIGHT, is_color_name};
use super::members::Target;
use super::shortcuts::named_key;
use super::{Body, Want};
use crate::members::{TypeOrName, Written};
use crate::suggest::{DIRECTION, Use, font_weight, foreign, look_value, nearest_first};
use crate::syms::sym;
use crate::text::{list_of_names, similar};

impl<'a> Body<'_, 'a> {
    /// `.name`, a member of the type that is expected.
    pub(super) fn implied(&mut self, name: Ident, want: Want) -> Target<'a> {
        if name.name == Symbol::EMPTY {
            return Target::Error;
        }
        let Some(want) = want else {
            if !self.quiet_implied {
                let diagnostic = Diagnostic::error(
                    "type.unknown",
                    name.span,
                    format!("nothing here says which type `.{}` belongs to", name.name),
                );
                let diagnostic = self.with_type_before(diagnostic, name);
                self.report(diagnostic);
            }
            return Target::Error;
        };
        let ty = self.c.below_optionals(want);
        if self.c.has_error(ty) {
            return Target::Error;
        }
        if self.c.is_open(ty) && self.c.head(ty).is_none() {
            return self.implied(name, None);
        }
        if let Ty::Refined(id) = *self.c.kind(ty) {
            // Every refinement type has these itself.
            if name.name == sym().from || name.name == sym().clamp {
                return self.type_member(TypeOrName::Type(ty), name);
            }
            let own = self
                .c
                .type_members(TypeOrName::Type(ty), name.name, &self.env);
            if own.is_empty() {
                let base = self.c.program.refined[id].base;
                return self.implied(name, Some(base));
            }
        }
        if self.c.is_app_window(ty) {
            let window = self.c.app_window(name, ty, self.env.module);
            return window.map_or(Target::Error, Target::Value);
        }
        self.type_members_here(name.span, TypeOrName::Type(ty));
        let found = self
            .c
            .type_members(TypeOrName::Type(ty), name.name, &self.env);
        if found.is_empty() {
            self.unknown_implied(ty, name);
            return Target::Error;
        }
        self.type_candidates(&found, name, TypeOrName::Type(ty))
    }

    fn unknown_implied(&mut self, ty: TyId, name: Ident) {
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "type.unknown_implied",
            name.span,
            format!("`{shown}` has nothing named `.{}`", name.name),
        );
        let names = self.c.member_names(ty, false, Written::Dotted, &self.env);
        let mut names: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
        // The list of all cases isn't one of them.
        if matches!(self.c.kind(ty), Ty::Enum(..)) {
            names.retain(|name| *name != "cases");
        }
        let text = name.name.as_str();
        if let Some((token, status)) = self.token_for(ty, text) {
            let whole = Span::new(name.span.file, name.span.start - 1, name.span.end);
            self.report(diagnostic.fix(status, format!("use `{token}`"), whole, token));
            return;
        }
        if matches!(self.c.kind(ty), Ty::Int(_))
            && let Some(weight) = font_weight(text)
        {
            let whole = Span::new(name.span.file, name.span.start - 1, name.span.end);
            let title = format!("write `{weight}`");
            self.report(
                diagnostic
                    .note(WEIGHT)
                    .fix(FixStatus::Likely, title, whole, weight),
            );
            return;
        }
        if shown == "NamedKey"
            && let Some(named) = named_key(&text.replace('_', " "))
        {
            // `.arrow_up`
            let title = format!("use `.{named}`");
            self.report(diagnostic.fix(FixStatus::Certain, title, name.span, named));
            return;
        }
        // `.window_top_left`, which looks more like `window_top_end` than what it means
        if let Some(entry) = foreign(text, Use::Member)
            && let Some(status) = entry.fix
            && names.contains(&entry.write)
        {
            let title = format!("use `.{}`", entry.write);
            self.report(diagnostic.fix(status, title, name.span, entry.write));
            return;
        }
        let gone = match shown.as_str() {
            "Color" | "Paint" | "Border" => is_color_name(text).then_some(COLORS),
            // `direction: .column`
            "TextDirection" => {
                let ways = ["row", "column", "horizontal", "vertical"];
                ways.contains(&text).then_some(DIRECTION)
            }
            _ => None,
        };
        let icons = match shown == ICON {
            true => self.icons_for(text),
            false => Vec::new(),
        };
        if let Some(gone) = gone {
            diagnostic = diagnostic.note(gone);
        } else if let Some((better, note)) = self.icon_with_old_name(&shown, text) {
            diagnostic = diagnostic.note(note).fix(
                FixStatus::Likely,
                format!("use `.{better}`"),
                name.span,
                better,
            );
        } else if let [first, others @ ..] = &icons[..] {
            diagnostic = match others {
                [] => diagnostic.fix(
                    FixStatus::Likely,
                    format!("use `.{first}`, which shows it"),
                    name.span,
                    *first,
                ),
                _ => {
                    let shown = icons.iter().take(4).map(|icon| format!(".{icon}"));
                    let shown = list_of_names(shown).replace(" and ", " or ");
                    let command = text.replace('_', " ");
                    diagnostic.note(format!(
                        "for this there is {shown}; `mosaic icons {command}` shows them all"
                    ))
                }
            };
        } else if let Some(better) = look_value(text, |meant| names.contains(&meant))
            .or_else(|| similar(text, names.iter().copied()))
        {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `.{better}`"),
                name.span,
                better,
            );
        } else if let Some((other, how)) = self.implied_of_similar_type(ty, name) {
            // `.white` where a `Paint` is expected.
            diagnostic = diagnostic
                .note(format!(
                    "`{other}` has it, and becomes a `{shown}` by itself{how}"
                ))
                .fix(
                    FixStatus::Certain,
                    format!("use `{other}.{}`", name.name),
                    Span::new(name.span.file, name.span.start - 1, name.span.start),
                    format!("{other}."),
                );
        } else if shown == ICON {
            diagnostic = diagnostic.note(format!(
                "`mosaic icons {}` looks for icons by what they show or mean",
                text.replace('_', " ")
            ));
        } else if ty == TypeTable::STR {
            // `system.platform() == .web`
            let whole = Span::new(name.span.file, name.span.start - 1, name.span.end);
            let title = "texts stand in quotes";
            diagnostic = diagnostic.fix(FixStatus::Likely, title, whole, format!("\"{text}\""));
        } else if let Ty::Func { params, .. } = self.c.kind(ty)
            && params.is_empty()
        {
            // `system.platform == .web`
            diagnostic = diagnostic.note("a function without `()` after it isn't called");
        } else if names.is_empty() {
            diagnostic = diagnostic.note(match self.part_with_case(ty, name.name) {
                Some(part) => part,
                None => format!("a `{shown}` has no cases or constants"),
            });
        } else {
            let more = names.len() > 12;
            nearest_first(text, &mut names);
            names.truncate(12);
            let list = crate::text::list_of_names(names.iter().map(|n| format!(".{n}")));
            diagnostic = diagnostic.note(if more {
                format!("some of what it has: {list}")
            } else {
                format!("it has {list}")
            });
        }
        self.report(diagnostic);
    }

    /// A type that converts to the expected one and has the member.
    fn implied_of_similar_type(&mut self, ty: TyId, name: Ident) -> Option<(String, String)> {
        let from = match self.show(ty).as_str() {
            "Paint" | "Border" => vec![TypeTable::COLOR],
            _ => return None,
        };
        for from in from {
            let found = self
                .c
                .type_members(TypeOrName::Type(from), name.name, &self.env);
            if !found.is_empty() {
                return Some((self.show(from), String::new()));
            }
        }
        None
    }
}
