//! Tokens that are written without their group: `.accent`, `"accent"` and `accent` for `color.accent`.

use mosaic_base::{FixStatus, Symbol};
use mosaic_ir::{Dim, Ty, TyId, TypeTable};

use super::Body;
use super::meant::is_color_name;
use crate::suggest::{font_weight, look_token};

impl Body<'_, '_> {
    /// The group of tokens that values of a type usually come from, and whether they hardly come from anywhere else.
    fn group_of(&self, ty: TyId) -> Option<(&'static str, bool)> {
        let (name, file) = match self.c.kind(ty) {
            Ty::Dim(Dim::Px) => return Some(("space", false)),
            _ if ty == TypeTable::COLOR => return Some(("color", true)),
            Ty::Enum(id, _) => {
                let of = &self.c.program.enums[*id];
                (of.name, of.span.file)
            }
            Ty::Struct(id, _) => {
                let of = &self.c.program.structs[*id];
                (of.name, of.span.file)
            }
            _ => return None,
        };
        if !self.c.project.is_std(file) {
            return None;
        }
        let group = match name.as_str() {
            "Paint" | "Border" => "color",
            "Font" => "font",
            "Shadow" => "shadow",
            "Motion" | "Motions" => "motion",
            "Corners" => "radius",
            "Insets" => "space",
            _ => return None,
        };
        Some((group, true))
    }

    /// `color.accent` for the word `accent` where a color is expected, and how sure it is that it is meant.
    pub(super) fn token_for(&mut self, ty: TyId, word: &str) -> Option<(String, FixStatus)> {
        let has_none = self.is_constant && self.theme.is_none() || self.is_service();
        let ty = self.c.below_optionals(ty);
        if has_none || self.c.has_error(ty) || self.c.is_open(ty) {
            return None;
        }
        let (group, is_sure) = self.group_of(ty)?;
        let (module, of) = (self.env.module, Symbol::new(group));
        let has = |name: &str| {
            let token = self.c.known_token(module, of, Symbol::new(name));
            token.is_some_and(|id| Some(id) != self.c.tokens.made)
        };
        if has(word) {
            let status = match is_sure {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            return Some((format!("{group}.{word}"), status));
        }
        // `red` is a color of its own, and not the one for danger.
        if group == "color" && is_color_name(word) {
            return None;
        }
        if group == "font"
            && self.theme.is_none()
            && has("body")
            && let Some(weight) = font_weight(word)
        {
            let part = match word {
                "medium" | "semibold" | "bold" => word.to_owned(),
                _ => format!("with(weight: {weight})"),
            };
            return Some((format!("font.body.{part}"), FixStatus::Likely));
        }
        let like = look_token(word, has)?;
        Some((format!("{group}.{like}"), FixStatus::Likely))
    }
}
