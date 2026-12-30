//! The size of text that a person has chosen for all programs.
//!
//! Programs follow it in steps, unless their `app` says `text_scale = 1`, because native programs have the values of their themes for each of them
//! written down. The interpreter takes the same steps, so that a program looks the same in both.

/// How much larger text is in each step. The first one is the usual size.
pub const TEXT_SIZES: [f64; 6] = [1.0, 1.15, 1.3, 1.5, 1.75, 2.0];

/// Added to a step of [`TEXT_SIZES`] if the person has asked the system for more contrast too. Themes then have `look.high_contrast = true`.
pub const MORE_CONTRAST: u8 = TEXT_SIZES.len() as u8;

/// The step that is nearest to what the system says. Smaller text than usual stays usual, and nothing gets larger than twice that.
pub fn text_step(scale: f32) -> u8 {
    let far = |step: &usize| (TEXT_SIZES[*step] - f64::from(scale)).abs();
    let nearest = (0..TEXT_SIZES.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.unwrap_or(0) as u8
}

/// A length of a control in a step, in halves of a px. In the first one, each stays as it is.
pub fn sized(length: f64, step: u8) -> f64 {
    match TEXT_SIZES.get(usize::from(step % MORE_CONTRAST)) {
        None | Some(1.0) => length,
        Some(scale) => in_halves(length * scale),
    }
}

/// Up to this size, in px, a font is for text to read, and grows as much as the person wants.
const TO_READ: f64 = 16.0;

/// How much larger a font of this size gets, with its lines, where text to read gets `scale` times as large. What is above [`TO_READ`] counts by half,
/// because titles can be read already, and at twice their size a phone has no room for a long word. Phones do the same. No font gets smaller than
/// it was, and one that is larger than another one stays so, or gets as large.
pub fn font_scale(size: f64, scale: f64) -> f64 {
    if scale <= 1.0 || size <= TO_READ || size.is_nan() {
        return scale;
    }
    (TO_READ * scale + (size - TO_READ) / 2.0).max(size) / size
}

/// The size or the lines of a font in a step, in halves of a px, where `size` is its usual size.
pub fn font_sized(length: f64, size: f64, step: u8) -> f64 {
    match TEXT_SIZES.get(usize::from(step % MORE_CONTRAST)) {
        None | Some(1.0) => length,
        Some(scale) => in_halves(length * font_scale(size, *scale)),
    }
}

fn in_halves(length: f64) -> f64 {
    ((length * 2.0 + 0.5) as i64) as f64 / 2.0
}

/// Whether the system of a target tells programs a size of text. Browsers make everything larger by themselves, a terminal has one size, and macOS and
/// chips have no such setting.
pub fn has_text_sizes(target: &str) -> bool {
    !matches!(target, "web" | "terminal" | "macos" | "device")
}

/// Whether the system of a target tells programs that a person wants more contrast. Terminals have colors of their own.
pub fn has_contrast(target: &str) -> bool {
    !matches!(target, "terminal" | "device")
}

/// Whether a token follows the size of text: the fonts, and the sizes of controls, which have text in them.
pub fn follows_text(token: &str) -> bool {
    token.starts_with("font.") || token.starts_with("control.")
}

/// Where the value of a token is in the row of a theme of a native program: the tokens from `first_sized` on are `sized` further on, because what the
/// size of text changes can have rows of its own.
pub const fn token_at(token: u16, first_sized: u16, sized: u16) -> usize {
    let more = if token < first_sized { 0 } else { sized };
    token as usize + more as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_near() {
        // What an iPhone says from "extra small" to the largest one, as parts of 17 px.
        let sizes = [
            14.0, 15.0, 16.0, 17.0, 19.0, 21.0, 23.0, 28.0, 33.0, 40.0, 53.0,
        ];
        let steps = sizes.map(|size: f32| text_step(size / 17.0));
        assert_eq!(steps, [0, 0, 0, 0, 1, 2, 2, 4, 5, 5, 5]);
        assert_eq!(text_step(f32::NAN), 0);
    }

    #[test]
    fn lengths_in_steps() {
        assert_eq!(
            [0, 1, 2, 5].map(|step| sized(36.0, step)),
            [36.0, 41.5, 47.0, 72.0]
        );
        assert_eq!(sized(15.0, 1), 17.5);
        // More contrast changes no size.
        assert_eq!(sized(36.0, MORE_CONTRAST), 36.0);
        assert_eq!(sized(36.0, MORE_CONTRAST + 5), 72.0);
        assert_eq!(sized(0.3, 0), 0.3);
        // Text to read is twice as large, and titles are a bit larger.
        let fonts = [(12.0, 16.0), (16.0, 24.0), (20.0, 28.0), (28.0, 34.0)];
        let twice =
            fonts.map(|(size, line)| (font_sized(size, size, 5), font_sized(line, size, 5)));
        assert_eq!(
            twice,
            [(24.0, 32.0), (32.0, 48.0), (34.0, 47.5), (38.0, 46.0)]
        );
        assert_eq!(
            [1, 3, 5].map(|step| font_sized(52.0, 52.0, step)),
            [52.0; 3]
        );
        assert_eq!(font_sized(28.3, 28.3, 0), 28.3);
        assert!(follows_text("font.body") && follows_text("control.height"));
        assert!(!follows_text("space.md") && !follows_text("look.font"));
    }
}
