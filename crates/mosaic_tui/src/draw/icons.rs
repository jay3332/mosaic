//! Icons as characters.
//!
//! Only characters that fonts for terminals have, or that systems find in another font, one cell wide, and never an
//! emoji, whose colors and width nobody can tell. An icon without a good character gets [`UNKNOWN`], which says that
//! something is there, rather than a character that means something else.

/// For all others.
const UNKNOWN: &str = "▪";

/// Names and characters. Sorted.
#[rustfmt::skip]
static SYMBOLS: &[(&str, &str)] = &[
    ("a-arrow-down", "A↓"), ("a-arrow-up", "A↑"), ("a-large-small", "Aa"), ("activity", "∿"), ("ampersand", "&"),
    ("angle", "∠"), ("arrow-down", "↓"), ("arrow-down-left", "↙"), ("arrow-down-right", "↘"),
    ("arrow-down-to-line", "↓"), ("arrow-down-up", "↕"), ("arrow-left", "←"), ("arrow-left-right", "↔"),
    ("arrow-left-to-line", "⇤"), ("arrow-right", "→"), ("arrow-right-left", "↔"), ("arrow-right-to-line", "⇥"),
    ("arrow-up", "↑"), ("arrow-up-down", "↕"), ("arrow-up-left", "↖"), ("arrow-up-right", "↗"),
    ("arrow-up-to-line", "↑"), ("asterisk", "*"), ("asterism", "⁂"), ("at-sign", "@"), ("atom", "⚛"), ("ban", "⊘"),
    ("binary", "01"), ("biohazard", "☣"), ("bitcoin", "₿"), ("box", "▢"), ("braces", "{}"), ("brackets", "[]"),
    ("calendar", "▦"), ("calendar-days", "▦"), ("case-lower", "aa"), ("case-sensitive", "Aa"), ("case-upper", "AA"),
    ("chart-area", "▁▅"), ("chart-bar", "≡"), ("chart-column", "▃▇"), ("chart-column-big", "▃▇"),
    ("chart-column-decreasing", "▇▃"), ("chart-column-increasing", "▃▇"), ("chart-line", "⟋"),
    ("chart-no-axes-column", "▃▇"), ("chart-no-axes-column-increasing", "▃▇"), ("chart-pie", "◔"), ("check", "✓"),
    ("check-check", "✓✓"), ("check-line", "✓"), ("chess-bishop", "♗"), ("chess-king", "♔"), ("chess-knight", "♘"),
    ("chess-pawn", "♙"), ("chess-queen", "♕"), ("chess-rook", "♖"), ("chevron-down", "▾"), ("chevron-first", "«"),
    ("chevron-last", "»"), ("chevron-left", "◂"), ("chevron-right", "▸"), ("chevron-up", "▴"), ("chevrons-down", "▾"),
    ("chevrons-down-up", "↕"), ("chevrons-left", "«"), ("chevrons-left-right", "↔"), ("chevrons-right", "»"),
    ("chevrons-up", "▴"), ("chevrons-up-down", "↕"), ("circle", "○"), ("circle-dashed", "◌"), ("circle-dot", "◉"),
    ("circle-ellipsis", "…"), ("circle-exclamation-point", "!"), ("circle-minus", "⊖"), ("circle-off", "⊘"),
    ("circle-plus", "⊕"), ("circle-slash", "⊘"), ("circle-small", "•"), ("circle-stop", "◉"), ("circle-user", "☺"),
    ("circle-x", "✗"), ("clock", "◷"), ("cloud", "☁"), ("clover", "☘"), ("club", "♣"), ("code", "<>"),
    ("code-xml", "</"), ("cog", "⚙"), ("columns-2", "◫"), ("command", "⌘"), ("contact", "☺"), ("contrast", "◐"),
    ("copy", "❐"), ("copyleft", "©"), ("corner-down-left", "↵"), ("corner-down-right", "↳"),
    ("corner-left-down", "↲"), ("corner-left-up", "↰"), ("corner-right-up", "↱"), ("corner-up-left", "↰"),
    ("corner-up-right", "↱"), ("cross", "✝"), ("crown", "♛"), ("database", "≣"), ("delete", "⌫"), ("diameter", "∅"),
    ("diamond", "◇"), ("diamond-minus", "◇"), ("diamond-plus", "◇"), ("dice-1", "⚀"), ("dice-2", "⚁"),
    ("dice-3", "⚂"), ("dice-4", "⚃"), ("dice-5", "⚄"), ("dice-6", "⚅"), ("diff", "±"), ("disc", "◉"), ("divide", "÷"),
    ("dollar-sign", "$"), ("dot", "•"), ("download", "↓"), ("earth", "◍"), ("eighth-note", "♪"),
    ("eighth-notes", "♫"), ("ellipse", "○"), ("ellipsis", "…"), ("ellipsis-vertical", "⋮"), ("equal", "="),
    ("equal-approximately", "≈"), ("equal-not", "≠"), ("euro", "€"), ("exclamation-mark", "!"),
    ("external-link", "↗"), ("eye", "◉"), ("face-angry", "☹"), ("face-grinning", "☺"),
    ("face-slightly-frowning", "☹"), ("face-slightly-smiling", "☺"), ("fast-forward", "»"), ("file", "▯"),
    ("file-code", "<>"), ("file-text", "▤"), ("files", "❐"), ("flag", "⚑"), ("flower", "✿"), ("flower-2", "✿"),
    ("focus", "◎"), ("forward", "→"), ("funnel", "▽"), ("git-branch", "├╴"), ("git-commit-horizontal", "─○"),
    ("git-merge", "├╯"), ("globe", "◍"), ("grid-2x2", "⊞"), ("grid-3x3", "▦"), ("grip", "⠿"),
    ("grip-horizontal", "⠶"), ("grip-vertical", "⠿"), ("hammer", "⚒"), ("hash", "#"), ("heading-1", "H1"),
    ("heading-2", "H2"), ("heading-3", "H3"), ("heading-4", "H4"), ("heading-5", "H5"), ("heading-6", "H6"),
    ("heart", "♥"), ("history", "↺"), ("house", "⌂"), ("image", "▨"), ("indian-rupee", "₹"), ("infinity", "∞"),
    ("info", "i"), ("italic", "I"), ("japanese-yen", "¥"), ("keyboard", "⌨"), ("lambda", "λ"),
    ("layout-dashboard", "⊞"), ("layout-grid", "⊞"), ("layout-list", "≡"), ("link", "∞"), ("list", "≡"),
    ("list-checks", "✓≡"), ("list-collapse", "≡"), ("list-filter", "▽"), ("list-ordered", "1≡"), ("list-todo", "□≡"),
    ("list-tree", "├╴"), ("loader", "◌"), ("loader-circle", "◌"), ("loader-pinwheel", "◌"), ("locate", "◎"),
    ("locate-fixed", "◎"), ("log-in", "→"), ("log-out", "←"), ("mail", "✉"), ("mars", "♂"), ("maximize", "□"),
    ("maximize-2", "□"), ("menu", "≡"), ("minus", "−"), ("moon", "☾"), ("moon-star", "☾"), ("move", "✥"),
    ("move-down", "↓"), ("move-horizontal", "↔"), ("move-left", "←"), ("move-right", "→"), ("move-up", "↑"),
    ("move-vertical", "↕"), ("octagon-exclamation-point", "!"), ("octagon-x", "✗"), ("omega", "Ω"), ("option", "⌥"),
    ("panel-left", "◧"), ("panel-left-close", "◧"), ("panel-left-open", "◧"), ("panel-right", "◨"),
    ("panel-right-close", "◨"), ("panel-right-open", "◨"), ("parentheses", "()"), ("pause", "‖"), ("pen", "✎"),
    ("pen-line", "✎"), ("pen-tool", "✒"), ("pencil", "✎"), ("pencil-line", "✎"), ("percent", "%"), ("phi", "φ"),
    ("phone", "☎"), ("pi", "π"), ("pilcrow", "¶"), ("plane", "✈"), ("play", "►"), ("plus", "+"),
    ("pound-sterling", "£"), ("question-mark", "?"), ("quote", "”"), ("radiation", "☢"), ("radical", "√"),
    ("recycle", "♻"), ("redo", "↷"), ("redo-2", "↷"), ("refresh-ccw", "↺"), ("refresh-cw", "↻"), ("regex", ".*"),
    ("repeat", "↻"), ("reply", "↩"), ("rewind", "«"), ("rotate-ccw", "↺"), ("rotate-ccw-clock", "↺"),
    ("rotate-cw", "↻"), ("rows-2", "⊟"), ("russian-ruble", "₽"), ("scale", "⚖"), ("scissors", "✂"), ("search", "⌕"),
    ("search-x", "⌕"), ("section", "§"), ("send", "➤"), ("send-horizontal", "➤"), ("server", "≣"), ("settings", "⚙"),
    ("settings-2", "⚙"), ("sigma", "Σ"), ("signal", "▂▆"), ("skip-back", "«"), ("skip-forward", "»"), ("skull", "☠"),
    ("slash", "/"), ("sliders-horizontal", "⚙"), ("sliders-vertical", "⚙"), ("snowflake", "❄"), ("spade", "♠"),
    ("sparkle", "✦"), ("sparkles", "✦"), ("square", "□"), ("square-check", "☑"), ("square-check-big", "☑"),
    ("square-dashed", "▫"), ("square-minus", "⊟"), ("square-pen", "✎"), ("square-plus", "⊞"), ("square-stop", "■"),
    ("square-terminal", ">_"), ("square-x", "☒"), ("star", "★"), ("strikethrough", "S"), ("subscript", "x₂"),
    ("sun", "☼"), ("superscript", "x²"), ("swords", "⚔"), ("table", "▦"), ("table-2", "▦"), ("target", "◎"),
    ("terminal", ">_"), ("text-align-center", "≡"), ("text-align-end", "≡"), ("text-align-justify", "≡"),
    ("text-align-start", "≡"), ("text-cursor", "I"), ("timer", "◷"), ("toggle-left", "◐"), ("toggle-right", "◑"),
    ("trash", "⌫"), ("trending-down", "↘"), ("trending-up", "↗"), ("triangle", "△"),
    ("triangle-exclamation-point", "⚠"), ("type", "T"), ("umbrella", "☂"), ("underline", "U"), ("undo", "↶"),
    ("undo-2", "↶"), ("upload", "↑"), ("user", "☺"), ("user-round", "☺"), ("users", "☺☺"), ("users-round", "☺☺"),
    ("variable", "x"), ("venus", "♀"), ("watch", "◷"), ("x", "×"), ("zap", "↯"), ("zoom-in", "⊕"), ("zoom-out", "⊖"),
];

/// One round of something that turns.
static SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// What can point somewhere else when it is turned, clockwise from above.
static ARROWS: [&str; 8] = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
static CHEVRONS: [&str; 4] = ["▴", "▸", "▾", "◂"];

/// Frames around what matters, and variants that look nearly the same.
static AROUND: [&str; 4] = ["circle-", "square-", "octagon-", "badge-"];
static VARIANTS: [&str; 3] = ["-2", "-big", "-round"];

fn find(name: &str) -> Option<&'static str> {
    let at = SYMBOLS.binary_search_by_key(&name, |s| s.0).ok()?;
    Some(SYMBOLS[at].1)
}

/// One or two characters for an icon that is turned by some degrees.
pub(crate) fn symbol(name: &str, turn: f32) -> &'static str {
    if name.starts_with("loader") {
        let part = turn.rem_euclid(360.0) / 36.0;
        return SPINNER[part as usize % SPINNER.len()];
    }
    let around = AROUND.iter().find_map(|a| name.strip_prefix(a));
    let short = around.unwrap_or(name);
    if let Some([letter @ b'a'..=b'z']) = short.strip_prefix("letter-").map(str::as_bytes) {
        let at = usize::from(letter - b'a');
        return &"ABCDEFGHIJKLMNOPQRSTUVWXYZ"[at..=at];
    }
    let found = find(name).or_else(|| find(short)).or_else(|| {
        let plain = VARIANTS.iter().find_map(|v| short.strip_suffix(v))?;
        find(plain)
    });
    let Some(found) = found else {
        return UNKNOWN;
    };
    for all in [&ARROWS[..], &CHEVRONS[..]] {
        if let Some(at) = all.iter().position(|c| *c == found) {
            let steps = (turn.rem_euclid(360.0) / 360.0 * all.len() as f32).round() as usize;
            return all[(at + steps) % all.len()];
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_sorted() {
        assert!(SYMBOLS.is_sorted_by(|a, b| a.0 < b.0));
    }

    #[test]
    fn finds() {
        for (name, turn, letters) in [
            ("check", 0.0, "✓"),
            ("circle-check", 0.0, "✓"),
            ("square-arrow-up-right", 0.0, "↗"),
            ("circle-check-big", 0.0, "✓"),
            ("letter-q", 0.0, "Q"),
            ("circle-letter-z", 0.0, "Z"),
            ("chevron-right", 90.0, "▾"),
            ("chevron-down", -180.0, "▴"),
            ("arrow-up", 44.0, "↗"),
            ("loader-circle", 0.0, "⠋"),
            ("loader-circle", -36.0, "⠏"),
            ("bell-off", 0.0, "▪"),
            ("my-own", 0.0, "▪"),
            ("", 0.0, "▪"),
        ] {
            assert_eq!(symbol(name, turn), letters, "{name}");
        }
    }

    /// Two cells are what an icon has.
    #[test]
    fn is_small() {
        for (name, letters) in SYMBOLS {
            assert!((1..=2).contains(&letters.chars().count()), "{name}");
        }
    }
}
