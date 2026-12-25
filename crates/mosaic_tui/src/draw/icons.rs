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
    ("a-arrow-down", "A↓"), ("a-arrow-up", "A↑"), ("a-large-small", "Aa"), ("activity", "∿"), ("air-vent", "≈"),
    ("ampersand", "&"), ("angle", "∠"), ("archive", "⊟"), ("arrow-back", "←"), ("arrow-down", "↓"),
    ("arrow-down-left", "↙"), ("arrow-down-right", "↘"), ("arrow-down-to-line", "↓"), ("arrow-down-up", "↕"),
    ("arrow-forward", "→"), ("arrow-left", "←"), ("arrow-left-right", "↔"), ("arrow-left-to-line", "⇤"),
    ("arrow-right", "→"), ("arrow-right-left", "↔"), ("arrow-right-to-line", "⇥"), ("arrow-up", "↑"),
    ("arrow-up-down", "↕"), ("arrow-up-left", "↖"), ("arrow-up-right", "↗"), ("arrow-up-to-line", "↑"),
    ("asterisk", "*"), ("asterism", "⁂"), ("at-sign", "@"), ("atom", "⚛"), ("audio-lines", "≋"),
    ("audio-waveform", "∿"), ("ban", "⊘"), ("bell", "♪"), ("binary", "01"), ("biohazard", "☣"), ("bitcoin", "₿"),
    ("book", "▥"), ("bookmark", "⚑"), ("box", "▢"), ("braces", "{}"), ("brackets", "[]"), ("building", "▥"),
    ("calendar", "▦"), ("calendar-days", "▦"), ("camera", "◙"), ("case-lower", "aa"), ("case-sensitive", "Aa"),
    ("case-upper", "AA"), ("chart-area", "▁▅"), ("chart-bar", "≡"), ("chart-column", "▃▇"), ("chart-column-big", "▃▇"),
    ("chart-column-decreasing", "▇▃"), ("chart-column-increasing", "▃▇"), ("chart-line", "⟋"),
    ("chart-no-axes-column", "▃▇"), ("chart-no-axes-column-increasing", "▃▇"), ("chart-pie", "◔"), ("check", "✓"),
    ("check-check", "✓✓"), ("check-line", "✓"), ("chess-bishop", "♗"), ("chess-king", "♔"), ("chess-knight", "♘"),
    ("chess-pawn", "♙"), ("chess-queen", "♕"), ("chess-rook", "♖"), ("chevron-back", "◂"), ("chevron-down", "▾"),
    ("chevron-first", "«"), ("chevron-forward", "▸"), ("chevron-last", "»"), ("chevron-left", "◂"),
    ("chevron-right", "▸"), ("chevron-up", "▴"), ("chevrons-down", "▾"), ("chevrons-down-up", "↕"),
    ("chevrons-left", "«"), ("chevrons-left-right", "↔"), ("chevrons-right", "»"), ("chevrons-up", "▴"),
    ("chevrons-up-down", "↕"), ("circle", "○"), ("circle-dashed", "◌"), ("circle-dot", "◉"), ("circle-ellipsis", "…"),
    ("circle-exclamation-point", "!"), ("circle-minus", "⊖"), ("circle-off", "⊘"), ("circle-plus", "⊕"),
    ("circle-slash", "⊘"), ("circle-small", "•"), ("circle-stop", "◉"), ("circle-user", "☺"), ("circle-x", "✗"),
    ("clock", "◷"), ("cloud", "☁"), ("clover", "☘"), ("club", "♣"), ("code", "<>"), ("code-xml", "</"), ("cog", "⚙"),
    ("columns-2", "◫"), ("command", "⌘"), ("compass", "◈"), ("contact", "☺"), ("contrast", "◐"), ("copy", "❐"),
    ("copyleft", "©"), ("corner-down-left", "↵"), ("corner-down-right", "↳"), ("corner-left-down", "↲"),
    ("corner-left-up", "↰"), ("corner-right-up", "↱"), ("corner-up-left", "↰"), ("corner-up-right", "↱"),
    ("cross", "✝"), ("crown", "♛"), ("database", "≣"), ("delete", "⌫"), ("diameter", "∅"), ("diamond", "◇"),
    ("diamond-minus", "◇"), ("diamond-plus", "◇"), ("dice-1", "⚀"), ("dice-2", "⚁"), ("dice-3", "⚂"), ("dice-4", "⚃"),
    ("dice-5", "⚄"), ("dice-6", "⚅"), ("diff", "±"), ("disc", "◉"), ("disc-3", "◉"), ("divide", "÷"),
    ("dollar-sign", "$"), ("dot", "•"), ("download", "↓"), ("drum", "♫"), ("earth", "◍"), ("eighth-note", "♪"),
    ("eighth-notes", "♫"), ("ellipse", "○"), ("ellipsis", "…"), ("ellipsis-vertical", "⋮"), ("equal", "="),
    ("equal-approximately", "≈"), ("equal-not", "≠"), ("eraser", "▱"), ("euro", "€"), ("exclamation-mark", "!"),
    ("external-link", "↗"), ("eye", "◉"), ("eye-off", "◌"), ("face-angry", "☹"), ("face-grinning", "☺"),
    ("face-slightly-frowning", "☹"), ("face-slightly-smiling", "☺"), ("fast-forward", "»"), ("file", "▯"),
    ("file-code", "<>"), ("file-text", "▤"), ("files", "❐"), ("flag", "⚑"), ("flower", "✿"), ("flower-2", "✿"),
    ("focus", "◎"), ("folder", "▰"), ("folder-open", "▱"), ("forward", "→"), ("frame", "#"), ("function", "ƒ"),
    ("funnel", "▽"), ("gauge", "◔"), ("gem", "◆"), ("git-branch", "├╴"), ("git-commit-horizontal", "─○"),
    ("git-merge", "├╯"), ("globe", "◍"), ("grid-2x2", "⊞"), ("grid-3x3", "▦"), ("grip", "⠿"), ("grip-horizontal", "⠶"),
    ("grip-vertical", "⠿"), ("guitar", "♫"), ("hammer", "⚒"), ("hand", "☞"), ("hash", "#"), ("heading-1", "H1"),
    ("heading-2", "H2"), ("heading-3", "H3"), ("heading-4", "H4"), ("heading-5", "H5"), ("heading-6", "H6"),
    ("headphones", "Ω"), ("heart", "♥"), ("history", "↺"), ("hourglass", "◷"), ("house", "⌂"), ("image", "▨"),
    ("inbox", "↧"), ("indian-rupee", "₹"), ("infinity", "∞"), ("info", "i"), ("italic", "I"), ("japanese-yen", "¥"),
    ("keyboard", "⌨"), ("keyboard-music", "♫"), ("lambda", "λ"), ("landmark", "⌂"), ("layers", "≣"),
    ("layout-dashboard", "⊞"), ("layout-grid", "⊞"), ("layout-list", "≡"), ("library", "▥"), ("lightbulb", "☼"),
    ("link", "∞"), ("list", "≡"), ("list-checks", "✓≡"), ("list-collapse", "≡"), ("list-filter", "▽"),
    ("list-music", "♫"), ("list-ordered", "1≡"), ("list-todo", "□≡"), ("list-tree", "├╴"), ("loader", "◌"),
    ("loader-circle", "◌"), ("loader-pinwheel", "◌"), ("locate", "◎"), ("locate-fixed", "◎"), ("lock", "⚿"),
    ("lock-open", "▫"), ("log-in", "→"), ("log-out", "←"), ("magnet", "∩"), ("mail", "✉"), ("map", "▨"),
    ("map-pin", "◎"), ("map-pinned", "◎"), ("mars", "♂"), ("maximize", "□"), ("maximize-2", "□"), ("megaphone", "◁"),
    ("menu", "≡"), ("message-circle", "”"), ("message-square", "”"), ("messages-square", "”"), ("metronome", "◭"),
    ("mic", "◉"), ("minus", "−"), ("moon", "☾"), ("moon-star", "☾"), ("mountain", "▲"), ("mouse-pointer", "↖"),
    ("move", "✥"), ("move-down", "↓"), ("move-horizontal", "↔"), ("move-left", "←"), ("move-right", "→"),
    ("move-up", "↑"), ("move-vertical", "↕"), ("music", "♫"), ("notebook", "▥"), ("notebook-pen", "✎"),
    ("octagon-exclamation-point", "!"), ("octagon-x", "✗"), ("omega", "Ω"), ("option", "⌥"), ("package", "▢"),
    ("palette", "◑"), ("panel-left", "◧"), ("panel-left-close", "◧"), ("panel-left-open", "◧"), ("panel-right", "◨"),
    ("panel-right-close", "◨"), ("panel-right-open", "◨"), ("panels-top-left", "◰"), ("parentheses", "()"),
    ("party-popper", "✺"), ("pause", "‖"), ("pen", "✎"), ("pen-line", "✎"), ("pen-tool", "✒"), ("pencil", "✎"),
    ("pencil-line", "✎"), ("pentagon", "⬠"), ("percent", "%"), ("phi", "φ"), ("phone", "☎"), ("pi", "π"),
    ("piano", "♫"), ("pilcrow", "¶"), ("pin", "◆"), ("plane", "✈"), ("play", "►"), ("plus", "+"), ("pointer", "☞"),
    ("pound-sterling", "£"), ("question-mark", "?"), ("quote", "”"), ("radar", "◎"), ("radiation", "☢"),
    ("radical", "√"), ("recycle", "♻"), ("redo", "↷"), ("redo-2", "↷"), ("refresh-ccw", "↺"), ("refresh-cw", "↻"),
    ("regex", ".*"), ("repeat", "↻"), ("repeat-1", "↻1"), ("reply", "↩"), ("rewind", "«"), ("rotate-ccw", "↺"),
    ("rotate-ccw-clock", "↺"), ("rotate-cw", "↻"), ("route", "↝"), ("rows-2", "⊟"), ("russian-ruble", "₽"),
    ("save", "▣"), ("scale", "⚖"), ("scissors", "✂"), ("search", "⌕"), ("search-x", "⌕"), ("section", "§"),
    ("send", "➤"), ("send-horizontal", "➤"), ("server", "≣"), ("settings", "⚙"), ("settings-2", "⚙"), ("share", "↗"),
    ("shopping-bag", "⊔"), ("shopping-basket", "⊔"), ("shopping-cart", "⊔"), ("shuffle", "⇄"), ("sigma", "Σ"),
    ("signal", "▂▆"), ("skip-back", "«"), ("skip-forward", "»"), ("skull", "☠"), ("slash", "/"),
    ("sliders-horizontal", "⚙"), ("sliders-vertical", "⚙"), ("snowflake", "❄"), ("spade", "♠"), ("sparkle", "✦"),
    ("sparkles", "✦"), ("spline", "⌒"), ("square", "□"), ("square-check", "☑"), ("square-check-big", "☑"),
    ("square-dashed", "▫"), ("square-dashed-mouse-pointer", "▫"), ("square-function", "ƒx"), ("square-minus", "⊟"),
    ("square-pen", "✎"), ("square-plus", "⊞"), ("square-stop", "■"), ("square-terminal", ">_"), ("square-x", "☒"),
    ("star", "★"), ("strikethrough", "S"), ("subscript", "x₂"), ("sun", "☼"), ("superscript", "x²"), ("swords", "⚔"),
    ("table", "▦"), ("table-2", "▦"), ("tag", "◊"), ("target", "◎"), ("tent", "△"), ("terminal", ">_"),
    ("text-align-center", "≡"), ("text-align-end", "≡"), ("text-align-justify", "≡"), ("text-align-start", "≡"),
    ("text-cursor", "I"), ("timer", "◷"), ("toggle-left", "◐"), ("toggle-right", "◑"), ("trash", "⌫"),
    ("tree-deciduous", "♣"), ("tree-pine", "♠"), ("trees", "♣"), ("trending-down", "↘"), ("trending-up", "↗"),
    ("triangle", "△"), ("triangle-exclamation-point", "⚠"), ("type", "T"), ("umbrella", "☂"), ("underline", "U"),
    ("undo", "↶"), ("undo-2", "↶"), ("upload", "↑"), ("user", "☺"), ("user-round", "☺"), ("users", "☺☺"),
    ("users-round", "☺☺"), ("variable", "x"), ("venus", "♀"), ("video", "►"), ("volume", "◂)"), ("volume-off", "◂×"),
    ("volume-x", "◂×"), ("watch", "◷"), ("waves", "≈"), ("wind", "≈"), ("wrench", "⚒"), ("x", "×"), ("zap", "↯"),
    ("zoom-in", "⊕"), ("zoom-out", "⊖"),
];

/// One round of something that turns.
static SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

/// What can point somewhere else when it is turned, clockwise from above.
static ARROWS: [&str; 8] = ["↑", "↗", "→", "↘", "↓", "↙", "←", "↖"];
static CHEVRONS: [&str; 4] = ["▴", "▸", "▾", "◂"];

/// Others of which one is the other way round of the other.
static PAIRS: [[&str; 2]; 2] = [["«", "»"], ["⇤", "⇥"]];

/// What says that something isn't there, so that the character for it would mean the opposite.
static WITHOUT: [&str; 4] = ["off", "x", "slash", "minus"];

/// Frames around what matters, and variants that look nearly the same.
static AROUND: [&str; 4] = ["circle-", "square-", "octagon-", "badge-"];
static VARIANTS: [&str; 3] = ["-2", "-big", "-round"];

fn find(name: &str) -> Option<&'static str> {
    let at = SYMBOLS.binary_search_by_key(&name, |s| s.0).ok()?;
    Some(SYMBOLS[at].1)
}

/// The character of what an icon is a special case of: `file-heart` is a file.
fn find_general(name: &str) -> Option<&'static str> {
    let (general, special) = name.rsplit_once('-')?;
    let is_shape = matches!(
        general,
        "circle" | "square" | "diamond" | "triangle" | "octagon" | "badge"
    );
    if is_shape || WITHOUT.contains(&special) {
        return None;
    }
    find(general).or_else(|| find_general(general))
}

/// One or two characters for an icon that is turned by some degrees, and then shown the other way round if it is
/// `mirrored`.
pub(crate) fn symbol(name: &str, mirrored: bool, turn: f32) -> &'static str {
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
    let found = found.or_else(|| find_general(name));
    let Some(found) = found else {
        return UNKNOWN;
    };
    for all in [&ARROWS[..], &CHEVRONS[..]] {
        if let Some(at) = all.iter().position(|c| *c == found) {
            let steps = (turn.rem_euclid(360.0) / 360.0 * all.len() as f32).round() as usize;
            let at = (at + steps) % all.len();
            // The first one points up, and stays.
            return all[if mirrored { all.len() - at } else { at } % all.len()];
        }
    }
    let pair = PAIRS.iter().find(|pair| mirrored && pair.contains(&found));
    pair.map_or(found, |[a, b]| if *a == found { b } else { a })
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
            ("eye-off", 0.0, "◌"),
            ("volume-2", 0.0, "◂)"),
            ("volume-x", 0.0, "◂×"),
            ("guitar-electric", 0.0, "♫"),
            ("file-heart", 0.0, "▯"),
            ("arrow-down-a-z", 90.0, "←"),
            ("circle-parking", 0.0, "▪"),
            ("my-own", 0.0, "▪"),
            ("", 0.0, "▪"),
        ] {
            assert_eq!(symbol(name, false, turn), letters, "{name}");
        }
    }

    #[test]
    fn the_other_way_round() {
        for (name, turn, letters) in [
            ("arrow-right", 0.0, "←"),
            ("arrow-back", 0.0, "→"),
            ("chevron-forward", 0.0, "◂"),
            ("arrow-up", 0.0, "↑"),
            ("arrow-down-left", 0.0, "↘"),
            ("chevron-left", 0.0, "▸"),
            ("chevron-right", 90.0, "▾"),
            ("chevrons-right", 0.0, "«"),
            ("arrow-left-to-line", 0.0, "⇥"),
            ("check", 0.0, "✓"),
        ] {
            assert_eq!(symbol(name, true, turn), letters, "{name}");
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
