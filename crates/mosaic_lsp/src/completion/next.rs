//! What a line that has begun can go on with, where only words of the language can stand.

use mosaic_syntax::ast::ItemKind;
use mosaic_syntax::token::{Token, TokenKind};

use super::place::Probe;

/// What has begun before a place, and goes on there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    /// `for x`
    For,
    /// `for x in all`, in a component.
    Key,
    /// `if a { … }`, on the same line.
    If {
        /// It gives a value in the middle of something.
        is_value: bool,
    },
    /// `async`
    Async,
    /// `const`
    Const,
    /// `static`
    Static,
    /// `func f() -> T`
    Signature,
    /// `service A` and `template A`
    Name,
    /// `render A()` and `test "a"`
    Rendered {
        /// Services can still be given. They stand before the size.
        with: bool,
        /// A size can be given.
        at: bool,
    },
    /// `budget a <= b`
    Budget,
    /// `keep`
    Keep,
    /// `forall x in all` and `type A = T`
    Where,
    /// `if a`
    Is,
    /// `case a => 1` and `case a { … }`, on the same line.
    Arm {
        /// What it gives can be asked for its case.
        is_named: bool,
    },
}

impl Probe {
    /// What the line so far can go on with, if only words of the language can.
    pub(super) fn next(&self) -> Option<Next> {
        let tokens = &self.parsed().tokens;
        let at = tokens.partition_point(|token| token.span.start < self.name.start);
        let before = &tokens[..at];
        let last = before.last()?.kind;
        match last {
            TokenKind::Async => return Some(Next::Async),
            TokenKind::Const => return Some(Next::Const),
            TokenKind::Static => return Some(Next::Static),
            TokenKind::Keep => return Some(Next::Keep),
            _ => {}
        }
        // `private` is a name, too, but a member goes on behind it.
        if self.around.starts_line || last == TokenKind::Private {
            return None;
        }
        let ends_value = last.is_name()
            || matches!(
                last,
                TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Number
                    | TokenKind::Str
                    | TokenKind::StrEnd
            );
        if last != TokenKind::RBrace && !ends_value {
            return None;
        }
        // Something with a name can be one of several cases. Words such as `assert` can be names as well, after a dot.
        let is_member = matches!(before, [.., dot, _] if dot.kind == TokenKind::Dot);
        let is_named = match last {
            TokenKind::Ident | TokenKind::RParen | TokenKind::RBracket => true,
            _ => last.is_name() && is_member,
        };
        let mut depth = 0;
        let (mut has_in, mut has_if) = (false, false);
        // What can still be given to something that is rendered: first services, then a size.
        let (mut with, mut at_size) = (true, true);
        for (i, token) in before.iter().enumerate().rev() {
            match token.kind {
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => depth += 1,
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket if depth > 0 => {
                    depth -= 1;
                }
                // `forall x in all { x ‸ }`
                TokenKind::LBrace if is_named && is_of_quantifier(&before[..i]) => {
                    return Some(Next::Is);
                }
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => return None,
                _ if depth > 0 => {}
                TokenKind::If if last == TokenKind::RBrace => {
                    let above = i.checked_sub(1).map(|i| before[i].kind);
                    if above != Some(TokenKind::Else) {
                        let is_first = token.newline_before
                            || matches!(above, None | Some(TokenKind::LBrace | TokenKind::Semi));
                        let is_value = !is_first;
                        return Some(Next::If { is_value });
                    }
                    has_if = true;
                }
                TokenKind::Else if !has_if => return None,
                // `type Weight = int`
                TokenKind::Eq if matches!(before[..i], [.., word, _] if word.kind == TokenKind::Type) =>
                {
                    return Some(Next::Where);
                }
                // `forall a, b`
                TokenKind::Comma if is_list_of_names(before, i) => {}
                TokenKind::FatArrow if is_of_arm(&before[..i]) => {
                    return Some(Next::Arm { is_named });
                }
                TokenKind::Case if last == TokenKind::RBrace => {
                    return Some(Next::Arm { is_named: false });
                }
                TokenKind::If
                | TokenKind::Assert
                | TokenKind::Expect
                | TokenKind::Return
                | TokenKind::Where
                | TokenKind::AmpAmp
                | TokenKind::PipePipe
                | TokenKind::Eq
                | TokenKind::FatArrow
                    if is_named =>
                {
                    return Some(Next::Is);
                }
                TokenKind::Semi
                | TokenKind::Comma
                | TokenKind::Where
                | TokenKind::Key
                | TokenKind::Eq
                | TokenKind::FatArrow
                | TokenKind::Needs => return None,
                // After the name come parentheses, and then this.
                TokenKind::Func if i + 2 < before.len() => return Some(Next::Signature),
                TokenKind::Service | TokenKind::Template if i + 2 == before.len() => {
                    return Some(Next::Name);
                }
                TokenKind::With => with = false,
                TokenKind::At => (with, at_size) = (false, false),
                TokenKind::Render if i + 1 < before.len() && (with || at_size) => {
                    return Some(Next::Rendered { with, at: at_size });
                }
                TokenKind::Test if i + 1 < before.len() && with => {
                    return Some(Next::Rendered { with, at: false });
                }
                TokenKind::Budget if i + 1 < before.len() => return Some(Next::Budget),
                TokenKind::In => has_in = true,
                TokenKind::For
                | TokenKind::Forall
                | TokenKind::Exists
                | TokenKind::Given
                | TokenKind::Vary
                | TokenKind::Across
                    if last == TokenKind::RBrace || i + 1 == before.len() =>
                {
                    return None;
                }
                TokenKind::For
                | TokenKind::Forall
                | TokenKind::Exists
                | TokenKind::Given
                | TokenKind::Vary
                | TokenKind::Across
                    if !has_in =>
                {
                    return Some(Next::For);
                }
                TokenKind::Forall | TokenKind::Exists => return Some(Next::Where),
                TokenKind::Given | TokenKind::Vary | TokenKind::Across => return None,
                TokenKind::For => {
                    let item = self.item_around();
                    let is_view = matches!(item, Some(ItemKind::Component(_)));
                    return is_view.then_some(Next::Key);
                }
                _ => {}
            }
            if depth == 0 && token.newline_before {
                // `forall x in all {`, with this on the next line.
                let is_said = match &before[..i] {
                    [above @ .., brace] => {
                        brace.kind == TokenKind::LBrace && is_of_quantifier(above)
                    }
                    [] => false,
                };
                return (is_named && is_said).then_some(Next::Is);
            }
        }
        None
    }
}

/// Whether the comma with a number separates names after `forall` or `exists`.
fn is_list_of_names(before: &[Token], comma: usize) -> bool {
    let names = before[..comma].iter().rev().map(|token| token.kind);
    let mut names = names.take_while(|kind| kind.is_name() || *kind == TokenKind::Comma);
    names.any(|kind| matches!(kind, TokenKind::Forall | TokenKind::Exists))
}

/// Whether braces after some tokens have what is said about each value of `forall` or `exists`.
fn is_of_quantifier(before: &[Token]) -> bool {
    let start = before.iter().rposition(|token| {
        token.newline_before || matches!(token.kind, TokenKind::LBrace | TokenKind::RBrace)
    });
    let line = &before[start.unwrap_or(0)..];
    line.iter()
        .any(|token| matches!(token.kind, TokenKind::Forall | TokenKind::Exists))
}

/// Whether an arrow after some tokens is that of an arm of a `match`.
fn is_of_arm(before: &[Token]) -> bool {
    let mut line = before.iter().rev().take_while(|token| {
        !matches!(
            token.kind,
            TokenKind::LBrace | TokenKind::Semi | TokenKind::FatArrow
        )
    });
    line.any(|token| token.kind == TokenKind::Case)
}
