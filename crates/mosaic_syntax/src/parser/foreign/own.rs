//! Words of other languages that are names in this file.
//!
//! Every word that isn't a hard keyword can be a name. A file that declares or imports something called `switch` means
//! that with it, wherever it stands.

use super::super::Parser;
use crate::token::TokenKind as T;

/// The words that are asked for.
const WORDS: &[&str] = &[
    "None",
    "Some",
    "True",
    "False",
    "assert",
    "elif",
    "elseif",
    "elsif",
    "enumerate",
    "foreach",
    "guard",
    "move",
    "new",
    "nil",
    "not",
    "null",
    "nullptr",
    "raise",
    "range",
    "switch",
    "throw",
    "try",
    "undefined",
    "unless",
];

/// Those that stand for a value, which is what they mean in a pattern.
const VALUES: &[&str] = &[
    "None",
    "Some",
    "True",
    "False",
    "nil",
    "null",
    "nullptr",
    "undefined",
];

/// Keywords in front of a name that they declare.
pub(in super::super) const DECLARING: &[T] = &[
    T::Let,
    T::Var,
    T::For,
    T::Func,
    T::Const,
    T::Struct,
    T::Enum,
    T::Trait,
    T::Type,
    T::Component,
    T::Property,
    T::Event,
    T::State,
    T::Computed,
    T::Consume,
    T::Template,
    T::Theme,
    T::Context,
    T::Service,
    T::Layout,
    T::Draw,
    T::Gesture,
    T::Platform,
    T::Kernel,
    T::Forall,
    T::Exists,
    T::Out,
];

/// What an open bracket holds.
enum List {
    /// Parameters, or the parts of a pair behind `let` and `for`.
    Names,
    /// Parameters if `=>` follows it. The number is that of the words that were found before.
    Perhaps(usize),
    /// The names of an import.
    Import,
    Other,
}

impl Parser<'_> {
    /// Whether the file declares or imports something called `word`, one of [`WORDS`].
    #[cold]
    pub(in super::super) fn is_own(&self, word: &str) -> bool {
        debug_assert!(WORDS.contains(&word), "nobody looks for `{word}`");
        let own = self.recovery.own_words.get_or_init(|| self.own_words());
        own.contains(&word)
    }

    /// The words that the file declares or imports. Only the tokens can tell: what comes later isn't parsed yet.
    fn own_words(&self) -> Vec<&'static str> {
        let kind = |at: usize| self.tokens.get(at).map_or(T::Eof, |t| t.kind);
        let mut own = Vec::new();
        let mut perhaps = Vec::new();
        let mut lists = Vec::new();
        let mut in_pattern = false;
        for (at, token) in self.tokens.iter().enumerate() {
            let before = at.checked_sub(1).map_or(T::Eof, kind);
            let next = kind(at + 1);
            in_pattern &= !token.newline_before
                && !matches!(
                    token.kind,
                    T::FatArrow | T::If | T::LBrace | T::AmpAmp | T::PipePipe
                );
            match token.kind {
                T::Case | T::Is => in_pattern = true,
                T::LParen => lists.push(if self.declares_names(at) {
                    List::Names
                } else if before.is_name() || matches!(before, T::RParen | T::RBracket | T::Gt) {
                    List::Other
                } else {
                    List::Perhaps(perhaps.len())
                }),
                T::LBrace if before == T::Dot => lists.push(List::Import),
                T::LBrace | T::LBracket | T::StrOpen => lists.push(List::Other),
                T::RParen | T::RBrace | T::RBracket | T::StrClose => {
                    if let Some(List::Perhaps(first)) = lists.pop() {
                        let names = perhaps.drain(first..);
                        if next == T::FatArrow {
                            own.extend(names);
                        }
                    }
                }
                _ => {}
            }
            if !token.kind.is_name() {
                continue;
            }
            let text = self.slice(token.span);
            let Some(word) = WORDS.iter().copied().find(|w| *w == text) else {
                continue;
            };
            // `case None =>` tests for it.
            let is_value = in_pattern && VALUES.contains(&word);
            let is_part = matches!(before, T::LParen | T::Comma | T::Out)
                && matches!(next, T::Colon | T::Comma | T::RParen | T::Eq);
            let is_declared = match lists.last() {
                _ if is_value => false,
                _ if before == T::Case => true,
                // `let mut x` declares `x`.
                _ if self.is_behind_declaring(at) => {
                    !next.is_name() || self.tokens[at + 1].newline_before
                }
                _ if in_pattern => {
                    before != T::Dot
                        && matches!(next, T::Comma | T::RParen | T::Pipe | T::FatArrow | T::If)
                }
                _ if next == T::FatArrow => !matches!(before, T::Dot | T::EqEq | T::NotEq),
                Some(List::Names) => is_part,
                Some(List::Import) => next != T::As,
                Some(List::Perhaps(_)) => {
                    if is_part {
                        perhaps.push(word);
                    }
                    false
                }
                _ => false,
            };
            if is_declared {
                own.push(word);
            }
        }
        own
    }

    /// Whether one of these keywords stands in front of `name` somewhere in the file.
    #[cold]
    pub(in super::super) fn is_declared(&self, by: &[T], name: &str) -> bool {
        let mut pairs = self.tokens.windows(2);
        pairs.any(|pair| by.contains(&pair[0].kind) && self.slice(pair[1].span) == name)
    }

    /// Whether the token before `at` declares a name, also in another language: its fix writes `func`.
    fn is_behind_declaring(&self, at: usize) -> bool {
        let Some(before) = at.checked_sub(1).map(|at| self.tokens[at]) else {
            return false;
        };
        DECLARING.contains(&before.kind)
            || before.kind == T::Ident
                && matches!(
                    self.slice(before.span),
                    "fn" | "fun" | "function" | "def" | "val"
                )
    }

    /// At a `(`: whether it holds parameters, or the names behind `let` and `for`.
    fn declares_names(&self, open: usize) -> bool {
        let kind = |at: usize| self.tokens[at].kind;
        let Some(mut at) = open.checked_sub(1) else {
            return false;
        };
        if matches!(kind(at), T::Let | T::Var | T::For) {
            return true;
        }
        // `func f<T: A<B>>(…)`
        let mut depth = 0u32;
        while matches!(kind(at), T::Gt | T::Lt) || depth > 0 {
            match kind(at) {
                T::Gt => depth += 1,
                T::Lt => depth = depth.saturating_sub(1),
                T::LBrace | T::RBrace | T::LParen | T::RParen => return false,
                _ => {}
            }
            let Some(before) = at.checked_sub(1) else {
                return false;
            };
            at = before;
        }
        kind(at).is_word() && at > 0 && (kind(at - 1) == T::On || self.is_behind_declaring(at))
    }
}
