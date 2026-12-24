//! Fonts that come with Mosaic, so that tests, headless rendering and `.exact` apps look the same everywhere.
//!
//! They cover Latin, Greek and Cyrillic with punctuation, arrows and box drawing, under the SIL Open Font License
//! (see `assets/fonts`). A program only contains the ones it mentions. `tools/subset_fonts.py` makes them.

macro_rules! font {
    ($(#[$meta:meta])* $name:ident = $file:literal) => {
        $(#[$meta])*
        pub static $name: &[u8] = include_bytes!(concat!("../../../assets/fonts/", $file));
    };
}

font!(
    /// Inter, upright. Weights 100 to 900, optical sizes 14 to 32.
    INTER = "Inter.ttf"
);
font!(
    /// Inter, italic. Weights 100 to 900, optical sizes 14 to 32.
    INTER_ITALIC = "Inter-Italic.ttf"
);
font!(
    /// JetBrains Mono, upright. Weights 100 to 800.
    JETBRAINS_MONO = "JetBrainsMono.ttf"
);
font!(
    /// JetBrains Mono, italic. Weights 100 to 800.
    JETBRAINS_MONO_ITALIC = "JetBrainsMono-Italic.ttf"
);
