//! Values and tokens for looks, under the names that they have in CSS, SwiftUI, Flutter and design systems.

use super::same_words;

/// A name from elsewhere, and what it can mean, by the type or group of tokens that is asked for.
type Look = (&'static str, &'static [&'static str]);

/// After a `.`, where the place says which type it has: `justify: .space_between`.
const VALUES: &[Look] = &[
    ("flex_start", &["start"]),
    ("flex_end", &["end"]),
    ("leading", &["start"]),
    ("trailing", &["end"]),
    ("left", &["start"]),
    ("right", &["end"]),
    ("top_leading", &["top_start"]),
    ("top_trailing", &["top_end"]),
    ("bottom_leading", &["bottom_start"]),
    ("bottom_trailing", &["bottom_end"]),
    ("top_left", &["top_start"]),
    ("top_right", &["top_end"]),
    ("bottom_left", &["bottom_start"]),
    ("bottom_right", &["bottom_end"]),
    ("middle", &["center"]),
    ("space_between", &["between"]),
    ("space_around", &["around"]),
    ("space_evenly", &["evenly"]),
    ("justified", &["justify"]),
    ("first_baseline", &["baseline"]),
    ("hidden", &["clip", "off"]),
    ("clipped", &["clip"]),
    ("truncate", &["ellipsis"]),
    ("tail", &["ellipsis"]),
    ("word_wrap", &["wrap"]),
    ("max_content", &["hug"]),
    ("fit_content", &["hug"]),
    ("wrap_content", &["hug"]),
    ("intrinsic", &["hug"]),
    ("match_parent", &["fill"]),
    ("infinity", &["fill"]),
    ("max", &["fill"]),
    ("full", &["fill"]),
    ("stretch", &["fill"]),
    ("grow", &["fill"]),
    ("none", &["off", "clear", "instant"]),
    ("transparent", &["clear"]),
    ("zero", &["off"]),
    ("default", &["auto", "arrow", "normal", "base"]),
    ("infinite", &["forever"]),
    ("alternate", &["back_and_forth"]),
    ("autoreverse", &["back_and_forth"]),
    ("ltr", &["left_to_right"]),
    ("rtl", &["right_to_left"]),
    ("vertical", &["y", "vertical"]),
    ("horizontal", &["x", "horizontal"]),
    ("numeric", &["number"]),
    ("tel", &["phone"]),
    ("textbox", &["text_field"]),
    ("row", &["table_row"]),
    ("input", &["text_field"]),
    ("text_input", &["text_field"]),
    ("select", &["combo_box", "view"]),
    ("dropdown", &["combo_box"]),
    ("list_item", &["option"]),
    ("spinner", &["progress"]),
    ("searchbox", &["search_field"]),
    ("toggle", &["switch"]),
    ("radio_button", &["radio"]),
    ("img", &["image"]),
    ("header", &["banner"]),
    ("nav", &["navigation"]),
    ("progress_bar", &["progress"]),
    ("active", &["on"]),
    ("indeterminate", &["mixed"]),
    ("spin_button", &["stepper"]),
    // Buttons of gamepads, as their makers call them
    ("start", &["menu"]),
    ("options", &["menu"]),
    ("plus", &["menu"]),
    ("back", &["view"]),
    ("share", &["view"]),
    ("create", &["view"]),
    ("minus", &["view"]),
    ("guide", &["home"]),
    ("cross", &["south"]),
    ("circle", &["east"]),
    ("square", &["west"]),
    ("triangle", &["north"]),
    ("l1", &["left_shoulder"]),
    ("r1", &["right_shoulder"]),
    ("left_bumper", &["left_shoulder"]),
    ("right_bumper", &["right_shoulder"]),
    ("l2", &["left_trigger"]),
    ("r2", &["right_trigger"]),
    ("dpad_up", &["up"]),
    ("dpad_down", &["down"]),
    ("dpad_left", &["left"]),
    ("dpad_right", &["right"]),
];

/// Names of tokens: `color.primary`, `space.medium`.
const TOKENS: &[Look] = &[
    ("primary", &["accent"]),
    ("on_primary", &["on_accent"]),
    ("primary_foreground", &["on_accent"]),
    ("brand", &["accent"]),
    ("tint", &["accent"]),
    ("primary_container", &["accent_soft"]),
    ("foreground", &["text"]),
    ("on_surface", &["text"]),
    ("on_background", &["text"]),
    ("label", &["text"]),
    ("background", &["surface"]),
    ("bg", &["surface"]),
    ("canvas", &["surface"]),
    ("card", &["surface_raised"]),
    ("popover", &["surface_raised"]),
    ("surface_variant", &["surface_sunken"]),
    ("surface_container", &["surface_raised"]),
    ("muted", &["text_muted"]),
    ("secondary", &["text_muted"]),
    ("secondary_label", &["text_muted"]),
    ("text_secondary", &["text_muted"]),
    ("text_primary", &["text"]),
    ("muted_foreground", &["text_muted"]),
    ("subtle", &["text_muted"]),
    ("link", &["text_accent"]),
    ("border", &["line"]),
    ("divider", &["line"]),
    ("separator", &["line"]),
    ("outline", &["line_strong"]),
    ("ring", &["focus"]),
    ("error", &["danger"]),
    ("destructive", &["danger"]),
    ("critical", &["danger"]),
    ("negative", &["danger"]),
    ("on_error", &["on_danger"]),
    ("positive", &["success"]),
    ("caution", &["warning"]),
    ("red", &["danger"]),
    ("green", &["success"]),
    ("yellow", &["warning"]),
    ("orange", &["warning"]),
    ("blue", &["accent"]),
    ("gray", &["text_muted"]),
    ("grey", &["text_muted"]),
    ("black", &["text"]),
    ("white", &["surface"]),
    ("overlay", &["scrim"]),
    ("backdrop", &["scrim"]),
    ("extra_small", &["xs"]),
    ("small", &["sm"]),
    ("medium", &["md"]),
    ("large", &["lg"]),
    ("extra_large", &["xl"]),
    ("s", &["sm"]),
    ("m", &["md"]),
    ("base", &["md", "body"]),
    ("l", &["lg"]),
    ("round", &["full"]),
    ("pill", &["full"]),
    ("circle", &["full"]),
    ("headline", &["heading"]),
    ("large_title", &["display"]),
    ("footnote", &["caption"]),
    ("mono", &["code"]),
    ("monospace", &["code"]),
    ("fast", &["quick"]),
    ("normal", &["settle"]),
    ("spring", &["settle"]),
];

/// What designs call the groups of tokens.
const GROUPS: &[(&str, &[&str])] = &[
    ("colour", &["color"]),
    ("colours", &["color"]),
    ("colors", &["color"]),
    ("palette", &["color"]),
    ("spacing", &["space"]),
    ("spaces", &["space"]),
    ("padding", &["space"]),
    ("gap", &["space"]),
    ("typography", &["font"]),
    ("text", &["font"]),
    ("type", &["font"]),
    ("fonts", &["font"]),
    ("font_size", &["font"]),
    ("radii", &["radius"]),
    ("rounded", &["radius"]),
    ("corners", &["radius"]),
    ("border_radius", &["radius"]),
    ("shadows", &["shadow"]),
    ("elevation", &["shadow"]),
    ("animation", &["motion"]),
    ("transition", &["motion"]),
    ("duration", &["motion"]),
];

fn find(all: &'static [Look], name: &str, known: impl Fn(&str) -> bool) -> Option<&'static str> {
    let (_, meant) = all.iter().find(|(other, _)| same_words(other, name))?;
    meant
        .iter()
        .copied()
        .find(|meant| *meant != name && known(meant))
}

/// What a value of an enum or a constant of a type is called here, if the type has it.
pub fn look_value(name: &str, known: impl Fn(&str) -> bool) -> Option<&'static str> {
    find(VALUES, name, known)
}

/// What a token is called here, if the group has it.
pub fn look_token(name: &str, known: impl Fn(&str) -> bool) -> Option<&'static str> {
    find(TOKENS, name, known)
}

/// What a group of tokens is called here.
pub fn look_group(name: &str, known: impl Fn(&str) -> bool) -> Option<&'static str> {
    find(GROUPS, name, known)
}

/// The number for `.bold` and the other names of weights.
pub fn font_weight(name: &str) -> Option<&'static str> {
    Some(match name {
        "thin" => "100",
        "light" => "300",
        "regular" | "normal" => "400",
        "medium" => "500",
        "semibold" | "semiBold" | "semi_bold" => "600",
        "bold" => "700",
        "heavy" | "extrabold" | "extraBold" => "800",
        "black" => "900",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_means_what_the_type_has() {
        let border = |name: &str| name == "off";
        assert_eq!(look_value("none", border), Some("off"));
        assert_eq!(look_value("none", |name| name == "clear"), Some("clear"));
        assert_eq!(look_value("spaceBetween", |_| true), Some("between"));
        assert_eq!(look_value("space-between", |_| true), Some("between"));
        assert_eq!(look_value("left", border), None);
        assert_eq!(look_token("destructive", |_| true), Some("danger"));
    }

    #[test]
    fn every_name_stands_there_once() {
        for all in [VALUES, TOKENS] {
            for (i, (name, _)) in all.iter().enumerate() {
                let again = all[..i].iter().any(|(other, _)| same_words(other, name));
                assert!(!again, "{name}");
            }
        }
    }
}
