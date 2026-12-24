//! Values for the look of a view that are written as in CSS, such as `border: 1px`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Dim, Ty, TyId};

use super::Body;
use crate::members::TypeOrName;
use crate::text::similar;

/// What belongs in the place of a value.
struct Instead {
    note: String,
    /// The title of the fix, and the text for it.
    fix: Option<(String, String)>,
}

impl Body<'_, '_> {
    /// Says what a border, a shadow, corners, an icon or a picture is written like, if one of them is expected.
    pub(super) fn with_look(
        &mut self,
        diagnostic: Diagnostic,
        from: TyId,
        target: TyId,
        span: Span,
    ) -> Result<Diagnostic, Diagnostic> {
        let name = match self.c.kind(target) {
            Ty::Struct(id, _) => {
                let of = &self.c.program.structs[*id];
                if !self.c.project.is_std(of.span.file) {
                    return Err(diagnostic);
                }
                of.name.as_str()
            }
            Ty::Opaque(id) => self.c.program.opaques[*id].name.as_str(),
            _ => return Err(diagnostic),
        };
        let instead = match name {
            "Border" => Some(self.border(from, span)),
            "Shadow" => Some(self.shadow(from, span)),
            "Corners" => self.corners(from, span),
            "IconData" => self.icon(from, target, span),
            "image" => self.picture(from, span),
            _ => None,
        };
        let Some(instead) = instead else {
            return Err(diagnostic);
        };
        let diagnostic = diagnostic.note(instead.note);
        Ok(match instead.fix {
            Some((title, new)) => diagnostic.fix(FixStatus::Likely, title, span, new),
            None => diagnostic,
        })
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
            let names = self.c.member_names(target, false, &self.env);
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
