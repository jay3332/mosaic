//! Values for the look of a view that are written as in CSS, such as `border: 1px`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Dim, Ty, TyId};

use super::Body;
use crate::members::{TypeOrName, Written};
use crate::text::similar;

/// What belongs in the place of a value.
pub(super) struct Instead {
    note: String,
    /// The title of the fix, and the text for it.
    fix: Option<(String, String)>,
}

impl Instead {
    /// Adds it to a message about the value.
    pub(super) fn say(self, diagnostic: Diagnostic, span: Span) -> Diagnostic {
        let diagnostic = diagnostic.note(self.note);
        match self.fix {
            Some((title, new)) => diagnostic.fix(FixStatus::Likely, title, span, new),
            None => diagnostic,
        }
    }
}

impl Body<'_, '_> {
    /// What a border, a shadow, corners, an icon or a picture is written like, if one of them is expected.
    pub(super) fn look_of(&mut self, from: TyId, target: TyId, span: Span) -> Option<Instead> {
        let name = match self.c.kind(target) {
            Ty::Enum(id, _) => match self.c.program.enums[*id].name.as_str() {
                "Motion" => "Motion",
                "Role" => "Role",
                _ => return None,
            },
            Ty::Struct(id, _) => {
                let of = &self.c.program.structs[*id];
                if !self.c.project.is_std(of.span.file) {
                    return None;
                }
                of.name.as_str()
            }
            Ty::Opaque(id) => self.c.program.opaques[*id].name.as_str(),
            _ => return None,
        };
        match name {
            "Border" => Some(self.border(from, span)),
            "Shadow" => Some(self.shadow(from, span)),
            "Corners" => self
                .edges(from, "Corners", span)
                .or_else(|| self.corners(from, span)),
            "Insets" => self.edges(from, "Insets", span),
            "Font" => self.font(from, span),
            "Motion" => Some(self.motion(from, span)),
            "Role" => self.role(from, target, span),
            "IconData" => self.icon(from, target, span),
            "image" => self.picture(from, span),
            _ => None,
        }
    }

    /// `color.line`, if the theme has it.
    fn token_text(&self, group: &str, name: &str) -> Option<String> {
        let tokens = self.c.tokens.groups.get(&Symbol::new(group))?;
        tokens
            .contains_key(&Symbol::new(name))
            .then(|| format!("{group}.{name}"))
    }

    /// The token in `"md"`.
    fn quoted(&self, group: &str, span: Span) -> Option<(String, String)> {
        let name = self.c.text(span).trim_matches('"');
        let new = self.token_text(group, name)?;
        Some((format!("write `{new}`"), new))
    }

    /// For `true`, `false` and other conditions.
    fn switched(&self, from: TyId, span: Span, on: Option<String>) -> Option<(String, String)> {
        let on = on?;
        if *self.c.kind(from) != Ty::Bool {
            return None;
        }
        let new = match self.c.text(span) {
            "true" => on,
            "false" => ".off".into(),
            cond => format!("if {cond} {{ {on} }} else {{ .off }}"),
        };
        Some((format!("write `{new}`"), new))
    }

    fn border(&self, from: TyId, span: Span) -> Instead {
        let text = self.c.text(span);
        let line = self.token_text("color", "line");
        let with_width = |line: String| match text {
            "0px" => (".off".to_string(), ".off".to_string()),
            "1px" => (line.clone(), line),
            _ => {
                let new = format!("Border({line}, {text})");
                (new.clone(), new)
            }
        };
        let fix = match self.c.kind(from) {
            Ty::Dim(Dim::Px) => line.map(with_width),
            _ => {
                return Instead {
                    note: BORDER.into(),
                    fix: self.switched(from, span, line),
                };
            }
        };
        Instead {
            note: BORDER.into(),
            fix: fix.map(|(title, new)| (format!("write `{title}`"), new)),
        }
    }

    fn shadow(&self, from: TyId, span: Span) -> Instead {
        let on = self.token_text("shadow", "md");
        Instead {
            note: self.tokens_of("shadow", "a shadow comes from the theme"),
            fix: self
                .switched(from, span, on)
                .or_else(|| self.quoted("shadow", span)),
        }
    }

    fn font(&self, from: TyId, span: Span) -> Option<Instead> {
        let text = self.c.text(span);
        // A theme says what its fonts are, and everything else takes them from there.
        let with = |part: &str| match self.theme.is_some() {
            true => format!("Font({part}: {text})"),
            false => format!("font.body.with({part}: {text})"),
        };
        let new = match self.c.kind(from) {
            Ty::Dim(Dim::Px) => with("size"),
            Ty::Int(_) => with("weight"),
            Ty::Str if matches!(text, "\"bold\"" | "\"semibold\"" | "\"medium\"") => {
                format!("font.body.{}", text.trim_matches('"'))
            }
            Ty::Str if text.starts_with('"') && !text.contains([' ', ',']) => with("family"),
            _ => return None,
        };
        let note = "a font has a family, a size, a weight and a height of its lines, and the theme has those that are used often: `font.body`, `font.heading`";
        Some(Instead {
            note: note.into(),
            fix: Some((format!("write `{new}`"), new)),
        })
    }

    fn motion(&self, from: TyId, span: Span) -> Instead {
        let text = self.c.text(span);
        let fix = match self.c.kind(from) {
            Ty::Dim(Dim::Duration) => {
                // Nothing is `raw` where a theme says what its values are.
                let new = match self.theme.is_some() {
                    true => format!("ease({text})"),
                    false => format!("raw ease({text})"),
                };
                Some((format!("write `{new}`"), new))
            }
            _ if matches!(text, "false" | "none") => {
                Some(("write `.instant`".into(), ".instant".into()))
            }
            Ty::Bool if text == "true" => {
                let quick = self.token_text("motion", "quick");
                quick.map(|new| (format!("write `{new}`"), new))
            }
            _ => None,
        };
        let what = "how something moves comes from the theme";
        Instead {
            note: self.tokens_of("motion", what),
            fix,
        }
    }

    /// `v.find("#save")` and `v.find("Save")`, which look for something else than a role.
    fn role(&mut self, from: TyId, target: TyId, span: Span) -> Option<Instead> {
        let text = self.c.text(span);
        let is_text = *self.c.kind(from) == Ty::Str && text.starts_with('"');
        if !is_text || self.constant_in_quotes(target, text).is_some() {
            return None;
        }
        Some(Instead {
            note: match text.strip_prefix("\"#") {
                Some(id) => format!(
                    "a role is what a view is for, such as `.button`, and `by_id(\"{id})` finds the view with this `id`"
                ),
                None => format!(
                    "a role is what a view is for, such as `.button`, and its label can follow: `.button, {text}`"
                ),
            },
            fix: None,
        })
    }

    /// `(8px, 16px)` and `[8px, 8px, 0px, 0px]`, in the order of CSS.
    fn edges(&self, from: TyId, target: &str, span: Span) -> Option<Instead> {
        let is_length = |ty: &TyId| *self.c.kind(*ty) == Ty::Dim(Dim::Px);
        let is_group = match self.c.kind(from) {
            Ty::Tuple(parts) => parts.iter().all(is_length),
            Ty::List(of) => is_length(of),
            _ => false,
        };
        let text = self.c.text(span);
        if !is_group || !text.starts_with(['(', '[']) {
            return None;
        }
        let inner = &text[1..text.len() - 1];
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let (note, new) = match (&parts[..], target) {
            _ if inner.contains(['(', '[']) => return None,
            ([y, x], "Insets") => (
                "`Insets.xy(x: …, y: …)` has one distance for the start and end, and one for the top and bottom",
                format!("Insets.xy(x: {x}, y: {y})"),
            ),
            ([_, _, _, _], "Insets") => (
                "`Insets` has a distance for the top, end, bottom and start, in this order",
                format!("Insets({inner})"),
            ),
            ([_, _, _, _], _) => (
                "`Corners` has a radius for each corner, from `top_start` to `top_end`, `bottom_end` and `bottom_start`",
                format!("Corners({inner})"),
            ),
            _ => return None,
        };
        Some(Instead {
            note: note.into(),
            fix: Some((format!("write `{new}`"), new)),
        })
    }

    fn corners(&self, from: TyId, span: Span) -> Option<Instead> {
        let text = self.c.text(span);
        let write = |new: String| (format!("write `{new}`"), new);
        let fix = match self.c.kind(from) {
            Ty::Dim(Dim::Ratio) => self.token_text("radius", "full").map(write),
            Ty::Bool if text == "true" => self.token_text("radius", "md").map(write),
            Ty::Bool => None,
            // `"8px"` only has to lose its quotes.
            Ty::Str if !text.contains(|c: char| c.is_ascii_digit()) => self.quoted("radius", span),
            _ => return None,
        };
        Some(Instead {
            note: self.tokens_of(
                "radius",
                "how round corners are is a size, which comes from the theme",
            ),
            fix,
        })
    }

    /// `a shadow comes from the theme: …`
    fn tokens_of(&self, group: &str, what: &str) -> String {
        let Some(tokens) = self.c.tokens.groups.get(&Symbol::new(group)) else {
            return what.into();
        };
        let mut all: Vec<_> = tokens.iter().collect();
        all.sort_by_key(|(_, id)| **id);
        let names: Vec<String> = all
            .iter()
            .map(|(name, _)| format!("`{group}.{name}`"))
            .collect();
        format!("{what}: {}", names.join(", "))
    }

    fn icon(&mut self, from: TyId, target: TyId, span: Span) -> Option<Instead> {
        if *self.c.kind(from) != Ty::Str {
            return None;
        }
        let note = "an icon isn't a text, and has a name after a dot, such as `.check`";
        let text = self.c.text(span);
        let written = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        let Some(written) = written else {
            return Some(Instead {
                note: note.into(),
                fix: None,
            });
        };
        let name = written.replace([' ', '-'], "_").to_lowercase();
        let mut has = |name: &str| {
            let of = TypeOrName::Type(target);
            !self
                .c
                .type_members(of, Symbol::new(name), &self.env)
                .is_empty()
        };
        let found = if has(&name) {
            Some(name)
        } else {
            let names = self
                .c
                .member_names(target, false, Written::Dotted, &self.env);
            similar(&name, names.iter().map(|n| n.as_str())).map(str::to_owned)
        };
        Some(Instead {
            note: note.into(),
            fix: found.map(|name| (format!("use the icon `.{name}`"), format!(".{name}"))),
        })
    }

    fn picture(&self, from: TyId, span: Span) -> Option<Instead> {
        let text = self.c.text(span);
        let address = format!("image.url({text})");
        (*self.c.kind(from) == Ty::Str).then(|| Instead {
            note: "a picture that belongs to the program is `asset(\"cover.jpg\")`, and one from the network `image.url(\"https://…\")`".into(),
            fix: text
                .starts_with("\"http")
                .then(|| ("load it from there".into(), address)),
        })
    }
}

const BORDER: &str = "a border is a color, `color.line`, and another width than 1px stands beside it: `Border(color.line, 2px)`";
