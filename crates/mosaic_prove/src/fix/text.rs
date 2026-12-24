//! Changes calls of views in the source, by their tokens.

use mosaic_base::{Edit, SourceMap, Span};
use mosaic_syntax::lexer::lex;
use mosaic_syntax::token::{Token, TokenKind};

/// A view as it is written: a call such as `Row(gap: 8px) { … }`, or a string.
pub(super) struct Written<'a> {
    span: Span,
    text: &'a str,
    /// Their places count from the start of `text`.
    tokens: Vec<Token>,
    /// The parts between the parentheses.
    args: Vec<Arg>,
    /// Where the parentheses are, as numbers of tokens.
    parens: Option<(usize, usize)>,
}

/// An argument, as numbers of its first and last token.
#[derive(Clone, Copy)]
struct Arg {
    first: usize,
    last: usize,
    /// It starts with a name and a colon.
    is_named: bool,
    /// `on …`, `when …` or `use …`
    is_rule: bool,
}

impl<'a> Written<'a> {
    /// `None` if there is no call or string at this place.
    pub(super) fn new(sources: &'a SourceMap, span: Span) -> Option<Self> {
        let text = sources.slice(span);
        let mut tokens = lex(span.file, text).tokens;
        tokens.retain(|token| token.kind != TokenKind::Eof);
        let mut this = Self {
            span,
            text,
            tokens,
            args: Vec::new(),
            parens: None,
        };
        match this.tokens.first()?.kind {
            TokenKind::Ident => this.find_args()?,
            TokenKind::Str | TokenKind::StrStart => {}
            _ => return None,
        }
        Some(this)
    }

    fn find_args(&mut self) -> Option<()> {
        let mut at = 1;
        while self.kind(at) == Some(TokenKind::Dot) {
            at += 2;
        }
        if self.kind(at) != Some(TokenKind::LParen) {
            // Without arguments. `Table<Person> { … }` isn't worth the trouble.
            let is_plain = matches!(self.kind(at), None | Some(TokenKind::LBrace));
            return is_plain.then_some(());
        }
        let open = at;
        let mut depth = 0;
        let mut first = open + 1;
        loop {
            let kind = self.kind(at)?;
            match kind {
                TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LBracket
                | TokenKind::StrOpen => depth += 1,
                TokenKind::RParen
                | TokenKind::RBrace
                | TokenKind::RBracket
                | TokenKind::StrClose => depth -= 1,
                _ => {}
            }
            let is_end = depth == 0;
            if is_end || depth == 1 && kind == TokenKind::Comma {
                if first < at {
                    self.args.push(Arg {
                        first,
                        last: at - 1,
                        is_named: self.kind(first + 1) == Some(TokenKind::Colon),
                        is_rule: ["on", "when", "use"].contains(&self.token(first)),
                    });
                }
                first = at + 1;
            }
            if is_end {
                self.parens = Some((open, at));
                return Some(());
            }
            at += 1;
        }
    }

    fn kind(&self, at: usize) -> Option<TokenKind> {
        self.tokens.get(at).map(|token| token.kind)
    }

    fn token(&self, at: usize) -> &'a str {
        let span = self.tokens[at].span;
        &self.text[span.start as usize..span.end as usize]
    }

    /// A place in the file, from the start of a token to the end of another one.
    fn place(&self, first: usize, last: usize) -> Span {
        Span {
            start: self.span.start + self.tokens[first].span.start,
            end: self.span.start + self.tokens[last].span.end,
            ..self.span
        }
    }

    fn after(&self, at: usize) -> Span {
        let span = self.place(at, at);
        Span {
            start: span.end,
            ..span
        }
    }

    /// Whether it is only a string.
    pub(super) fn is_string(&self) -> bool {
        self.tokens[0].kind != TokenKind::Ident
    }

    /// What is called, if that is a single name.
    pub(super) fn callee(&self) -> Option<&'a str> {
        let is_name = !self.is_string() && self.kind(1) != Some(TokenKind::Dot);
        is_name.then(|| self.token(0))
    }

    fn named(&self, name: &str) -> Option<Arg> {
        let mut args = self.args.iter();
        let is_it = |arg: &&Arg| arg.is_named && self.token(arg.first) == name;
        args.find(is_it).copied()
    }

    /// The code of an argument.
    pub(super) fn value(&self, name: &str) -> Option<&'a str> {
        let arg = self.named(name)?;
        let (first, last) = (
            self.tokens.get(arg.first + 2)?.span,
            self.tokens[arg.last].span,
        );
        Some(&self.text[first.start as usize..last.end as usize])
    }

    /// Gives an argument a value, instead of the one that it has if there is one.
    pub(super) fn set(&self, name: &str, value: &str) -> Edit {
        let text = format!("{name}: {value}");
        let insert = |span: Span, text: String| Edit { span, text };
        if self.is_string() {
            let text = format!("Text({}, {text})", self.text);
            return insert(self.span, text);
        }
        if let Some(arg) = self.named(name)
            && arg.first + 2 <= arg.last
        {
            return insert(self.place(arg.first + 2, arg.last), value.into());
        }
        let Some((open, _)) = self.parens else {
            let name_ends = self.tokens.iter().position(|t| t.kind == TokenKind::LBrace);
            let last = name_ends.unwrap_or(self.tokens.len()) - 1;
            return insert(self.after(last), format!("({text})"));
        };
        // Rules and handlers stay at the end.
        if let Some(last) = self.args.iter().rfind(|arg| !arg.is_rule) {
            let place = self.after(last.last);
            return insert(place, format!(",{}{text}", self.space_before(*last)));
        }
        match self.args.first() {
            Some(first) => {
                let place = self.place(first.first, first.first);
                let start = Span {
                    end: place.start,
                    ..place
                };
                insert(start, format!("{text},{}", self.space_before(*first)))
            }
            None => insert(self.after(open), text),
        }
    }

    /// What separates an argument from the one before: a line break with the same indentation if it has a line of its own.
    fn space_before(&self, arg: Arg) -> String {
        let token = &self.tokens[arg.first];
        if !token.newline_before {
            return " ".into();
        }
        let before = &self.text[..token.span.start as usize];
        let line = before.rfind('\n').map_or("", |at| &before[at..]);
        line.into()
    }

    /// Gives an argument another name.
    pub(super) fn rename(&self, name: &str, new: &str) -> Option<Edit> {
        let arg = self.named(name)?;
        Some(Edit {
            span: self.place(arg.first, arg.first),
            text: new.into(),
        })
    }

    /// Calls something else with the same arguments.
    pub(super) fn call(&self, new: &str) -> Option<Edit> {
        self.callee()?;
        Some(Edit {
            span: self.place(0, 0),
            text: new.into(),
        })
    }

    /// Puts code before and after it.
    pub(super) fn wrap(&self, before: &str, after: &str) -> Vec<Edit> {
        let [start, end] = [self.span.start, self.span.end].map(|at| Span {
            start: at,
            end: at,
            ..self.span
        });
        vec![
            Edit {
                span: start,
                text: before.into(),
            },
            Edit {
                span: end,
                text: after.into(),
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(source: &str, change: impl Fn(&Written<'_>) -> Vec<Edit>) -> String {
        let mut sources = SourceMap::new();
        let text = format!("  {source}\n");
        let file = sources.add("a.mos", text.clone());
        let span = Span {
            file,
            start: 2,
            end: 2 + source.len() as u32,
        };
        let written = Written::new(&sources, span).expect("a view");
        let mut edits = change(&written);
        edits.sort_by_key(|edit| edit.span.start);
        let mut out = text;
        for edit in edits.iter().rev() {
            out.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
        }
        out.trim().to_owned()
    }

    #[test]
    fn arguments_are_added_and_replaced() {
        let set = |source| changed(source, |w| vec![w.set("gap", "4px")]);
        assert_eq!(set("Row"), "Row(gap: 4px)");
        assert_eq!(set("Row { a }"), "Row(gap: 4px) { a }");
        assert_eq!(set("Row() { a }"), "Row(gap: 4px) { a }");
        assert_eq!(set("Row(gap: 8px, pad: 2px)"), "Row(gap: 4px, pad: 2px)");
        assert_eq!(
            set("Row(pad: f(gap: 1, 2))"),
            "Row(pad: f(gap: 1, 2), gap: 4px)"
        );
        assert_eq!(
            set("Text(\"a ${f(x, y)}\", when hovered { set pad = 1px }, on click => a())"),
            "Text(\"a ${f(x, y)}\", gap: 4px, when hovered { set pad = 1px }, on click => a())"
        );
        assert_eq!(
            set("Row(on click => a())"),
            "Row(gap: 4px, on click => a())"
        );
        assert_eq!(
            set("Row(\n    pad: 2px,\n    on click => a(),\n  )"),
            "Row(\n    pad: 2px,\n    gap: 4px,\n    on click => a(),\n  )"
        );
        assert_eq!(set("\"a $b\""), "Text(\"a $b\", gap: 4px)");
    }

    #[test]
    fn calls_are_replaced() {
        let source = "Row(width: 40px) { a }";
        let renamed = changed(source, |w| vec![w.rename("width", "max_width").unwrap()]);
        assert_eq!(renamed, "Row(max_width: 40px) { a }");
        let called = changed(source, |w| vec![w.call("Flow").unwrap()]);
        assert_eq!(called, "Flow(width: 40px) { a }");
        assert_eq!(
            changed(source, |w| w.wrap("Scroll { ", " }")),
            "Scroll { Row(width: 40px) { a } }"
        );
    }
}
