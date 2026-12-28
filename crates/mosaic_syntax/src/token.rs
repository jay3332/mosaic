//! Tokens and comments.

use mosaic_base::Span;

macro_rules! token_kinds {
    (
        plain { $($plain:ident $plain_text:literal,)* }
        symbols { $($symbol:ident $symbol_text:literal,)* }
        keywords { $($keyword:ident $keyword_text:literal,)* }
        words { $($word:ident $word_text:literal,)* }
    ) => {
        /// What a token is.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
        #[repr(u8)]
        pub enum TokenKind {
            $(#[doc = $plain_text] $plain,)*
            $(#[doc = concat!("`", $symbol_text, "`")] $symbol,)*
            $(#[doc = concat!("`", $keyword_text, "`, a keyword everywhere")] $keyword,)*
            $(#[doc = concat!("`", $word_text, "`, a keyword only where the grammar expects it")] $word,)*
        }

        impl TokenKind {
            /// The exact text of symbols and keywords; `None` for kinds whose text varies.
            pub const fn text(self) -> Option<&'static str> {
                match self {
                    $(Self::$symbol => Some($symbol_text),)*
                    $(Self::$keyword => Some($keyword_text),)*
                    $(Self::$word => Some($word_text),)*
                    _ => None,
                }
            }

            /// A phrase for messages: `` `{` ``, ``a name``.
            pub const fn describe(self) -> &'static str {
                match self {
                    $(Self::$plain => $plain_text,)*
                    $(Self::$symbol => concat!("`", $symbol_text, "`"),)*
                    $(Self::$keyword => concat!("`", $keyword_text, "`"),)*
                    $(Self::$word => concat!("`", $word_text, "`"),)*
                }
            }
        }

        /// Every keyword and contextual keyword.
        const WORDS: &[(&str, TokenKind)] = &[
            $(($keyword_text, TokenKind::$keyword),)*
            $(($word_text, TokenKind::$word),)*
        ];
    };
}

token_kinds! {
    plain {
        Eof "the end of the file",
        Error "something unreadable",
        Ident "a name",
        Underscore "`_`",
        Number "a number",
        Char "a character",
        Color "a color",
        Str "a string",
        StrStart "a string",
        StrText "string text",
        StrName "`$` with a name",
        StrOpen "`${`",
        StrClose "the end of `${…}`",
        StrEnd "the end of a string",
    }
    symbols {
        LParen "(",
        RParen ")",
        LBrace "{",
        RBrace "}",
        LBracket "[",
        RBracket "]",
        Comma ",",
        Semi ";",
        Colon ":",
        Dot ".",
        DotDot "..",
        DotDotLt "..<",
        Question "?",
        QuestionDot "?.",
        QuestionQuestion "??",
        Eq "=",
        EqEq "==",
        FatArrow "=>",
        Not "!",
        NotEq "!=",
        Lt "<",
        Le "<=",
        Shl "<<",
        ShlEq "<<=",
        Gt ">",
        Ge ">=",
        Plus "+",
        PlusEq "+=",
        Minus "-",
        MinusEq "-=",
        Arrow "->",
        Star "*",
        StarEq "*=",
        Slash "/",
        SlashEq "/=",
        Percent "%",
        PercentEq "%=",
        Amp "&",
        AmpEq "&=",
        AmpAmp "&&",
        Pipe "|",
        PipeEq "|=",
        PipePipe "||",
        Caret "^",
        CaretEq "^=",
        AtSign "@",
        Dollar "$",
    }
    keywords {
        Let "let",
        Var "var",
        Func "func",
        Return "return",
        If "if",
        Else "else",
        Match "match",
        Case "case",
        For "for",
        In "in",
        While "while",
        Break "break",
        Continue "continue",
        Import "import",
        Export "export",
        Struct "struct",
        Enum "enum",
        Trait "trait",
        Extend "extend",
        Const "const",
        True "true",
        False "false",
        None "none",
        Async "async",
        Await "await",
        Defer "defer",
        Is "is",
        Spawn "spawn",
    }
    words {
        Component "component",
        Property "property",
        Event "event",
        State "state",
        Computed "computed",
        Consume "consume",
        Watch "watch",
        Mount "mount",
        Semantics "semantics",
        Page "page",
        Spec "spec",
        Given "given",
        Assert "assert",
        Budget "budget",
        Provide "provide",
        Template "template",
        Theme "theme",
        Context "context",
        Service "service",
        Layout "layout",
        Draw "draw",
        Gesture "gesture",
        Platform "platform",
        Extern "extern",
        Kernel "kernel",
        Test "test",
        Explore "explore",
        App "app",
        Type "type",
        Where "where",
        Needs "needs",
        Key "key",
        On "on",
        Use "use",
        When "when",
        Set "set",
        Bind "bind",
        Raw "raw",
        Go "go",
        Expect "expect",
        Render "render",
        With "with",
        Reference "reference",
        Impl "impl",
        Verify "verify",
        Keep "keep",
        Vary "vary",
        Across "across",
        Judge "judge",
        Route "route",
        Window "window",
        Targets "targets",
        Forall "forall",
        Exists "exists",
        SelfWord "self",
        Pure "pure",
        Version "version",
        Intrinsic "intrinsic",
        Static "static",
        Mutating "mutating",
        Private "private",
        As "as",
        At "at",
        Out "out",
        Close "close",
    }
}

const TABLE_LEN: usize = 512;
const LONGEST: usize = 9;

const fn slot(bytes: &[u8]) -> usize {
    let len = bytes.len();
    let (a, b, c) = (
        bytes[0] as usize,
        bytes[len - 1] as usize,
        bytes[len / 2] as usize,
    );
    (a.wrapping_mul(31) ^ b.wrapping_mul(173) ^ c.wrapping_mul(7) ^ (len << 5)) % TABLE_LEN
}

/// Open addressing; an entry is an index into [`WORDS`] plus one.
static TABLE: [u8; TABLE_LEN] = {
    let mut table = [0u8; TABLE_LEN];
    let mut i = 0;
    while i < WORDS.len() {
        assert!(WORDS[i].0.len() <= LONGEST);
        let mut at = slot(WORDS[i].0.as_bytes());
        while table[at] != 0 {
            at = (at + 1) % TABLE_LEN;
        }
        table[at] = i as u8 + 1;
        i += 1;
    }
    table
};

impl TokenKind {
    /// The kind of a word that starts with an ASCII letter: a keyword, a contextual keyword or [`TokenKind::Ident`].
    pub fn of_word(word: &str) -> Self {
        let bytes = word.as_bytes();
        if bytes.len() < 2 || bytes.len() > LONGEST || !bytes[0].is_ascii_lowercase() {
            return Self::Ident;
        }
        let mut at = slot(bytes);
        loop {
            match TABLE[at] {
                0 => return Self::Ident,
                i => {
                    let (text, kind) = WORDS[i as usize - 1];
                    if text == word {
                        return kind;
                    }
                }
            }
            at = (at + 1) % TABLE_LEN;
        }
    }

    /// Whether it gives a place a new value: `=`, `+=` and the like. `>>=` is two tokens.
    pub const fn assigns(self) -> bool {
        matches!(
            self,
            Self::Eq
                | Self::PlusEq
                | Self::MinusEq
                | Self::StarEq
                | Self::SlashEq
                | Self::PercentEq
                | Self::AmpEq
                | Self::PipeEq
                | Self::CaretEq
                | Self::ShlEq
        )
    }

    /// True for words that can be used as names: identifiers and contextual keywords.
    pub const fn is_name(self) -> bool {
        self as u8 >= Self::Component as u8 || self as u8 == Self::Ident as u8
    }

    /// True for words that can never be names.
    pub const fn is_keyword(self) -> bool {
        self as u8 >= Self::Let as u8 && self as u8 <= Self::Spawn as u8
    }

    /// True for words that are keywords only in certain places.
    pub const fn is_contextual(self) -> bool {
        self as u8 >= Self::Component as u8
    }

    /// True for any word, which `_` alone isn't.
    pub const fn is_word(self) -> bool {
        self.is_name() || self.is_keyword()
    }
}

/// One token. Together, tokens, comments and white space cover the whole file.
///
/// A string without interpolation is one [`TokenKind::Str`]. Any other string is a sequence:
/// `StrStart (StrText | StrName | StrOpen … StrClose)* StrEnd`, which is always properly nested: when the source
/// lacks a closing part, the lexer adds an empty token for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Token {
    /// What it is.
    pub kind: TokenKind,
    /// True when there is a line break between the previous token and this one, and for the first token.
    pub newline_before: bool,
    /// The literal is not closed, and a diagnostic says so.
    pub broken: bool,
    /// Where it is.
    pub span: Span,
}

/// What a comment is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CommentKind {
    /// `// …`
    Line,
    /// `/* … */`
    Block,
    /// `/// …`, about the next declaration.
    Doc,
    /// `//! …`, about the file.
    ModuleDoc,
}

/// One comment, without the line break after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Comment {
    /// Which kind.
    pub kind: CommentKind,
    /// True when nothing but white space precedes it on its line.
    pub newline_before: bool,
    /// Where it is, with its markers.
    pub span: Span,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        for (text, kind) in WORDS {
            assert_eq!(TokenKind::of_word(text), *kind);
            assert_eq!(kind.text(), Some(*text));
        }
        for text in [
            "x",
            "lets",
            "Let",
            "componen",
            "components",
            "matching",
            "zz",
        ] {
            assert_eq!(TokenKind::of_word(text), TokenKind::Ident, "{text}");
        }
        assert!(TokenKind::Key.is_name() && TokenKind::Ident.is_name());
        assert!(!TokenKind::Is.is_name() && TokenKind::Is.is_keyword());
        assert!(!TokenKind::Dollar.is_keyword() && !TokenKind::Component.is_keyword());
        assert_eq!(size_of::<Token>(), 16);
    }
}
