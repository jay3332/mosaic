//! Names that the language gives a meaning, interned once.

use std::sync::LazyLock;

use mosaic_base::Symbol;

macro_rules! symbols {
    ($($name:ident = $text:literal,)*) => {
        /// The names.
        #[allow(missing_docs, non_snake_case)]
        pub(crate) struct Symbols {
            $(pub $name: Symbol,)*
        }
        static SYMBOLS: LazyLock<Symbols> = LazyLock::new(|| Symbols {
            $($name: Symbol::new($text),)*
        });
    };
}

symbols! {
    self_ = "self",
    self_type = "Self",
    with = "with",
    cases = "cases",
    name = "name",
    from = "from",
    panic = "panic",
    print = "print",
    json = "json",
    encode = "encode",
    decode = "decode",
    compare = "compare",
    describe = "describe",
    clamp = "clamp",
    min = "min",
    max = "max",
    abs = "abs",
    count = "count",
    enumerated = "enumerated",
    underscore = "_",
    image = "image",
    comparable = "Comparable",
    describable = "Describable",
}

/// The names that the language gives a meaning.
pub(crate) fn sym() -> &'static Symbols {
    &SYMBOLS
}
