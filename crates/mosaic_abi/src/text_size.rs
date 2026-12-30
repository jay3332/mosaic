//! The size of text that a person has chosen for all programs.
//!
//! Programs follow it in steps, unless their `app` says `text_scale = 1`, because native programs have the values of their themes for each of them
//! written down. The interpreter takes the same steps, so that a program looks the same in both.

/// How much larger text is in each step. The first one is the usual size.
pub const TEXT_SIZES: [f64; 6] = [1.0, 1.15, 1.3, 1.5, 1.75, 2.0];

/// The step that is nearest to what the system says. Smaller text than usual stays usual, and nothing gets larger than twice that.
pub fn text_step(scale: f32) -> u8 {
    let far = |step: &usize| (TEXT_SIZES[*step] - f64::from(scale)).abs();
    let nearest = (0..TEXT_SIZES.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.unwrap_or(0) as u8
}

/// A length in a step, in halves of a px. In the first one, each stays as it is.
pub fn sized(length: f64, step: u8) -> f64 {
    match TEXT_SIZES.get(usize::from(step)) {
        None | Some(1.0) => length,
        Some(scale) => ((length * scale * 2.0 + 0.5) as i64) as f64 / 2.0,
    }
}

/// Whether the system of a target tells programs a size of text. Browsers make everything larger by themselves, a terminal has one size, and macOS and
/// chips have no such setting.
pub fn has_text_sizes(target: &str) -> bool {
    !matches!(target, "web" | "terminal" | "macos" | "device")
}

/// Whether a token follows the size of text: the fonts, and the sizes of controls, which have text in them.
pub fn follows_text(token: &str) -> bool {
    token.starts_with("font.") || token.starts_with("control.")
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
        assert_eq!(sized(0.3, 0), 0.3);
        assert!(follows_text("font.body") && follows_text("control.height"));
        assert!(!follows_text("space.md") && !follows_text("look.font"));
    }
}
