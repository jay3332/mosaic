//! Walks over the tokens of a file and builds the document.
//!
//! The syntax tree says what comes next, but the text always comes from the tokens, in their order. Comments
//! are found on the way: before a token is added, every comment that precedes it is. So nothing can get lost.

use mosaic_base::Symbol;

use super::doc::{After, AssignStyle, Before, Doc};
use crate::ast::Expr;
use crate::token::{Comment, CommentKind, Token, TokenKind as T};

/// The bracket that can be broken when everything around it stays on one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Hug {
    /// Index of the operation that starts it.
    pub at: usize,
    /// It is a block of code or children, not a list of values.
    pub block: bool,
}

/// What surrounds an expression.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Context {
    /// Brackets in which a `-` on a new line continues an expression.
    pub joined: bool,
    /// A calculation with `+`, `*` and the like.
    pub calculation: bool,
    /// A sum in parentheses that has as much on each line as fits.
    pub filled: bool,
}

pub(super) struct Walker<'a> {
    pub src: &'a str,
    pub tokens: &'a [Token],
    pub comments: &'a [Comment],
    /// Index of the next token.
    pub at: usize,
    /// Index of the next comment.
    pub comment: usize,
    /// Where the next comment starts, or the largest number.
    pub comment_start: u32,
    /// End of the last token or comment added.
    pub prev_end: u32,
    /// The last token added or left out.
    pub prev: T,
    /// Nothing separates the last token from the next one.
    touching: bool,
    /// Nothing separates them unless the line breaks between them.
    soft: bool,
    /// The last thing added is a comment, and what follows has to go on the next line.
    line_ended: bool,
    pub doc: Doc<'a>,
    pub context: Context,
    /// Blocks and groups in braces so far, to tell whether something contains one.
    pub braces: u32,
    /// Suffixes and operators of the expressions being printed.
    pub stack: Vec<&'a Expr>,
    /// The events of the component around, except for those that share their name with something else in it.
    pub events: Vec<Symbol>,
    /// The tree and the tokens don't fit together, which would be a mistake in this module.
    pub lost: bool,
}

impl<'a> Walker<'a> {
    pub fn new(src: &'a str, tokens: &'a [Token], comments: &'a [Comment]) -> Self {
        Self {
            src,
            tokens,
            comments,
            at: 0,
            comment: 0,
            comment_start: comments.first().map_or(u32::MAX, |c| c.span.start),
            prev_end: 0,
            prev: T::Eof,
            touching: false,
            soft: false,
            line_ended: false,
            doc: Doc::default(),
            context: Context::default(),
            braces: 0,
            stack: Vec::new(),
            events: Vec::new(),
            lost: false,
        }
    }

    // Reading.

    /// The kind of the next token.
    #[inline]
    pub fn next(&self) -> T {
        self.nth(0)
    }

    pub fn next_span(&self) -> mosaic_base::Span {
        self.tokens
            .get(self.at)
            .map_or_else(Default::default, |t| t.span)
    }

    #[inline]
    pub fn nth(&self, n: usize) -> T {
        self.tokens.get(self.at + n).map_or(T::Eof, |t| t.kind)
    }

    /// Where token `n` after the next one starts.
    #[inline]
    pub fn start_of(&self, n: usize) -> u32 {
        self.tokens
            .get(self.at + n)
            .map_or(self.src.len() as u32, |t| t.span.start)
    }

    #[inline]
    pub fn next_start(&self) -> u32 {
        self.start_of(0)
    }

    /// True if the next token is on a line of its own in the source.
    pub fn next_is_on_new_line(&self) -> bool {
        self.tokens.get(self.at).is_some_and(|t| t.newline_before)
    }

    /// The number of line breaks in a part of the source, at most 2.
    pub fn breaks_between(&self, start: u32, end: u32) -> u8 {
        if start >= end {
            return 0;
        }
        let (mut breaks, mut most) = (0, 0);
        for byte in &self.src.as_bytes()[start as usize..end as usize] {
            match byte {
                b'\n' => {
                    breaks += 1;
                    most = breaks.max(most);
                    if most == 2 {
                        break;
                    }
                }
                // A line with nothing but a sign isn't empty.
                b',' | b';' => breaks = 0,
                _ => {}
            }
        }
        most
    }

    /// True if there is a comment before the next token.
    #[inline]
    pub fn has_comment(&self) -> bool {
        self.comment_start < self.next_start()
    }

    /// True if there is a comment before position `end`.
    pub fn has_comment_before(&self, end: u32) -> bool {
        self.comment_start < end
    }

    /// Where the brackets end that start at token `n` after the next one.
    pub fn end_of_braces(&self, n: usize) -> u32 {
        let mut depth = 0u32;
        for token in self.tokens.iter().skip(self.at + n) {
            match token.kind {
                T::LBrace | T::LParen | T::LBracket | T::StrOpen => depth += 1,
                T::RBrace | T::RParen | T::RBracket | T::StrClose => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return token.span.end;
                    }
                }
                _ => {}
            }
        }
        self.src.len() as u32
    }

    // Adding tokens.

    /// Adds the next token, whatever it is.
    #[inline]
    pub fn any(&mut self) {
        let Some(token) = self.tokens.get(self.at) else {
            self.lost = true;
            return;
        };
        let (kind, span) = (token.kind, token.span);
        self.before_token();
        self.at += 1;
        self.doc
            .text(&self.src[span.start as usize..span.end as usize]);
        self.prev_end = span.end;
        self.prev = kind;
        self.touching = true;
        self.soft = false;
        self.line_ended = false;
    }

    /// Adds the next token, which must be of this kind.
    #[inline]
    pub fn tok(&mut self, kind: T) {
        if self.expect(kind) {
            self.any();
        }
    }

    /// Adds the next token if it is of this kind.
    #[inline]
    pub fn opt(&mut self, kind: T) -> bool {
        let there = self.next() == kind;
        if there {
            self.any();
        }
        there
    }

    fn expect(&mut self, kind: T) -> bool {
        let next = self.next();
        if next != kind {
            debug_assert!(
                self.lost,
                "the formatter expects {kind:?} and not {next:?} at {} in:\n{}",
                self.next_start(),
                self.src
            );
            self.lost = true;
            // Ends all loops.
            self.at = self.tokens.len();
        }
        next == kind
    }

    /// Adds the next token in lower case.
    pub fn lower(&mut self) {
        let Some(token) = self.tokens.get(self.at) else {
            self.lost = true;
            return;
        };
        let text = &self.src[token.span.start as usize..token.span.end as usize];
        if text.bytes().any(|b| b.is_ascii_uppercase()) {
            self.before_token();
            self.doc.lower(text);
            self.took();
        } else {
            self.any();
        }
    }

    /// Prepares for text from the next token that is added in another way.
    #[inline]
    pub fn before_token(&mut self) {
        if self.has_comment() {
            self.settle();
            self.flush();
        }
        if self.touching && self.would_merge() {
            self.doc.space();
        }
    }

    /// Marks the next token as added.
    pub fn took(&mut self) {
        let Some(token) = self.tokens.get(self.at) else {
            self.lost = true;
            return;
        };
        self.at += 1;
        self.prev_end = token.span.end;
        self.prev = token.kind;
        self.touching = true;
        self.soft = false;
        self.line_ended = false;
    }

    /// True if the last token and the next would be read as something else without a space.
    fn would_merge(&self) -> bool {
        match self.prev {
            T::Question => matches!(
                self.next(),
                T::Dot
                    | T::DotDot
                    | T::DotDotLt
                    | T::Question
                    | T::QuestionDot
                    | T::QuestionQuestion
            ),
            T::DotDot => matches!(
                self.next(),
                T::Dot | T::DotDot | T::DotDotLt | T::Lt | T::Eq
            ),
            T::DotDotLt => matches!(self.next(), T::Eq | T::Lt),
            // `100 .0` is a member of a number. In `a.0.1` there is none.
            T::Number => {
                let is_member = self.at > 1 && self.tokens[self.at - 2].kind == T::Dot;
                !is_member && self.next() == T::Dot && self.nth(1) == T::Number
            }
            _ => false,
        }
    }

    /// Leaves out the next token. Comments around it stay.
    pub fn skip(&mut self, kind: T) {
        if self.expect(kind) {
            self.at += 1;
            // `{ ;` is the same as `{`.
            if kind != T::Semi || !is_opening(self.prev) {
                self.prev = kind;
            }
        }
    }

    /// Leaves out all `;`.
    pub fn skip_semis(&mut self) {
        while self.next() == T::Semi {
            self.settle_inside();
            self.skip(T::Semi);
        }
    }

    // Layout.

    #[inline]
    pub fn space(&mut self) {
        self.settle();
        self.touching = false;
        self.soft = false;
        self.doc.space();
    }

    /// A place to break the line; `flat` spaces if it isn't broken.
    #[inline]
    pub fn line(&mut self, flat: u8) {
        self.settle();
        let flat = if flat == 0 && self.touching && self.would_merge() {
            1
        } else {
            flat
        };
        self.touching = false;
        self.soft = flat == 0;
        self.line_ended = false;
        self.doc.line(flat, false);
    }

    /// A line break between two elements, which keeps one empty line between them.
    pub fn line_between(&mut self, flat: u8) {
        self.settle();
        self.touching = false;
        let blank = self.blank_line_ahead();
        self.doc.line(flat, blank);
    }

    /// True if an empty line follows in the source, not at an edge of a block.
    fn blank_line_ahead(&self) -> bool {
        let next = self.comment_start.min(self.next_start());
        !is_opening(self.prev) && self.breaks_between(self.prev_end, next) > 1
    }

    /// A line break only where the line is full.
    pub fn fill(&mut self) {
        self.settle();
        self.touching = false;
        self.doc.fill();
    }

    /// Starts a group with the next token. Comments before it are not part of it.
    #[inline]
    pub fn open(&mut self) -> usize {
        self.after_comment(T::LBrace);
        self.doc.open()
    }

    /// Adds the comments before the next token. If it is of the given kind, `{` or `else`, and has to go on the next
    /// line because of them, it goes below the start of the line before.
    #[inline]
    pub fn after_comment(&mut self, kind: T) {
        if self.has_comment() {
            self.settle();
            self.flush();
        }
        if self.line_ended && self.next() == kind {
            self.line(1);
        }
    }

    /// Starts the value after `=` or `=>`.
    pub fn assign(&mut self, style: AssignStyle) -> usize {
        self.settle();
        self.touching = false;
        let assign = self.doc.assign(style);
        if self.has_comment() {
            self.flush();
        }
        assign
    }

    // Comments.

    /// Adds the comments that belong to the last token: those after it on its line, unless code follows and they
    /// more likely belong to that.
    #[inline]
    pub fn settle(&mut self) {
        if self.has_comment() {
            self.settle_line(true);
        }
    }

    /// Adds the comments after the last token that have code after them on the same line. Those at the end of
    /// the line wait for the comma.
    pub fn settle_inside(&mut self) {
        if self.has_comment() {
            self.settle_line(false);
        }
    }

    #[cold]
    fn settle_line(&mut self, at_line_end: bool) {
        let is_below = self.breaks_between(self.prev_end, self.comment_start) > 0;
        // `, /// a` in a line of its own goes to the end of the line above.
        if self.prev == T::Eof || is_below && (self.line_ended || !self.is_behind_sign()) {
            return;
        }
        let (end, ends_line) = self.comments_on_line();
        let ends_part = || {
            let before_sign = matches!(self.next(), T::Comma | T::Semi) && !is_opening(self.prev);
            before_sign || ends_value(self.prev)
        };
        if ends_line && !at_line_end || !ends_line && !ends_part() {
            return;
        }
        while self.comment < end {
            let last = self.comment + 1 == end;
            let after = match (last && ends_line, self.breaks_after_comment()) {
                (false, _) => After::Code,
                (true, 2) => After::Blank,
                (true, _) => After::Line,
            };
            self.add_comment(Before::Code, after);
        }
    }

    /// The next comment and those after it on the same line: the index after them, and whether no code follows.
    fn comments_on_line(&self) -> (usize, bool) {
        let next = self.next_start();
        let mut end = self.comment;
        loop {
            let comment = self.comments[end];
            end += 1;
            let following = self
                .comments
                .get(end)
                .map_or(next, |c| c.span.start.min(next));
            if self.ends_line(comment, following) {
                return (end, true);
            }
            if following == next {
                return (end, false);
            }
        }
    }

    /// True if nothing follows the comment on its line. `following` is where the next thing starts.
    fn ends_line(&self, comment: Comment, following: u32) -> bool {
        comment.kind != CommentKind::Block
            || self.breaks_between(comment.span.end, following) > 0
            || self.src.len() as u32 == following
    }

    /// Line breaks after the next comment, at most 2; 1 before the end of a block.
    fn breaks_after_comment(&self) -> u8 {
        let comment = self.comments[self.comment];
        let next = self.next_start();
        let following = self
            .comments
            .get(self.comment + 1)
            .map_or(next, |c| c.span.start.min(next));
        let breaks = self.breaks_between(comment.span.end, following);
        if breaks > 1 && following == next && is_closing(self.next()) {
            1
        } else {
            breaks.max(u8::from(self.ends_line(comment, following)))
        }
    }

    /// Adds all comments before the next token.
    #[cold]
    pub fn flush(&mut self) {
        while self.has_comment() {
            let comment = self.comments[self.comment];
            let own_line = self.prev == T::Eof && self.comment == 0
                || self.breaks_between(self.prev_end, comment.span.start) > 0;
            let after = match self.breaks_after_comment() {
                0 => After::Code,
                1 => After::Line,
                _ => After::Blank,
            };
            let before = if own_line && self.comments_on_line().1 {
                Before::Line
            } else if (self.touching || self.soft) && ends_value(self.prev) {
                Before::Code
            } else {
                Before::Any
            };
            self.add_comment(before, after);
        }
    }

    fn add_comment(&mut self, mut before: Before, after: After) {
        let span = self.comments[self.comment].span;
        let is_first = before == Before::Line
            || self.line_ended
            || self.src[..self.prev_end as usize].ends_with('{');
        let documents = !self.context.joined && !is_closing(self.next());
        if is_first && documents && self.is_behind_sign() {
            // Without the `;` it would be about what follows.
            self.doc.space();
            self.doc.text(";");
            before = Before::Code;
        }
        // `raw .a` is not `raw.a`, and a comment is as good as a space. A line break is not.
        let is_last = self
            .comments
            .get(self.comment + 1)
            .is_none_or(|c| c.span.start > self.next_start());
        let after = if after == After::Code && is_last && self.is_member_of_prefix() {
            After::Line
        } else {
            after
        };
        self.doc.comment(self.src, span, before, after);
        self.touching = false;
        self.soft = false;
        self.line_ended = after != After::Code;
        self.pass_comment();
    }

    /// True if the next comment looks like documentation and is none, because a `,` or `;` stands in front of it.
    fn is_behind_sign(&self) -> bool {
        let comment = self.comments[self.comment];
        let before = &self.src[..comment.span.start as usize];
        comment.kind == CommentKind::Doc
            && before.trim_end_matches([' ', '\t']).ends_with([',', ';'])
    }

    /// True between a word such as `raw`, which can stand before a value, and a member of something with that name.
    fn is_member_of_prefix(&self) -> bool {
        matches!(self.prev, T::Raw | T::Bind | T::Expect | T::Watch | T::When)
            && self.next() == T::Dot
            && self.next_is_on_new_line()
    }

    /// Goes on after the next comment.
    pub fn pass_comment(&mut self) {
        self.prev_end = self.comments[self.comment].span.end;
        self.go_to_comment(self.comment + 1);
    }

    pub fn go_to_comment(&mut self, index: usize) {
        self.comment = index;
        self.comment_start = self.comments.get(index).map_or(u32::MAX, |c| c.span.start);
    }

    /// Adds the comments before a closing bracket. `flat` spaces precede them if they are on the same line.
    pub fn trail(&mut self, flat: u8) {
        self.settle();
        if self.has_comment() {
            self.line_between(flat);
            self.flush();
        }
    }

    /// Enters brackets and returns what surrounds them. Restore it before the closing bracket.
    pub fn enter(&mut self, joined: bool) -> Context {
        let inside = Context {
            joined,
            ..Context::default()
        };
        std::mem::replace(&mut self.context, inside)
    }

    // Lists.

    /// A comma between two elements.
    pub fn comma(&mut self) {
        self.settle_inside();
        self.doc.text(",");
        self.skip(T::Comma);
        self.touching = false;
    }

    /// After the last element: a comma only if the group is broken.
    fn last_comma(&mut self) {
        self.settle_inside();
        self.doc.if_broken(",");
        if self.next() == T::Comma {
            self.skip(T::Comma);
        }
        self.touching = false;
    }

    /// After a part in braces: parts on one line have `sign` between them, and parts on lines of their own don't.
    pub fn separate(&mut self, sign: &'static str, more: bool) {
        self.settle_inside();
        if more {
            self.doc.if_flat(sign);
        }
        if self.next() == T::Comma {
            self.skip(T::Comma);
        }
        self.touching = false;
        self.skip_semis();
    }

    /// True if token `at`, the first of an element, is on another line than the element before it.
    pub fn starts_row(&self, at: usize) -> bool {
        let breaks = |at: usize| self.tokens.get(at).is_some_and(|t| t.newline_before);
        breaks(at) || at > 0 && self.tokens[at - 1].kind == T::Comma && breaks(at - 1)
    }

    /// Elements in brackets, separated by commas. Returns the index of the group.
    pub fn list<I>(
        &mut self,
        open: T,
        close: T,
        items: &'a [I],
        item: impl FnMut(&mut Self, &'a I),
    ) -> usize {
        self.list_with(open, close, items, ListStyle::Lines, item)
    }

    pub fn list_with<I>(
        &mut self,
        open: T,
        close: T,
        items: &'a [I],
        style: ListStyle,
        mut item: impl FnMut(&mut Self, &'a I),
    ) -> usize {
        let edge = u8::from(open == T::LBrace);
        let group = self.open();
        self.tok(open);
        let context = self.enter(true);
        if items.is_empty() && !self.has_comment() {
            self.tok(close);
        } else {
            if style == ListStyle::Table {
                self.doc.force();
            }
            self.doc.indent(1);
            for (i, element) in items.iter().enumerate() {
                match style {
                    _ if i == 0 => self.line(edge),
                    ListStyle::Fill => self.fill(),
                    ListStyle::Table if !self.starts_row(self.at) => self.space(),
                    ListStyle::Table | ListStyle::Lines => self.line_between(1),
                }
                item(self, element);
                if i + 1 < items.len() {
                    self.comma();
                } else {
                    self.last_comma();
                }
            }
            self.trail(if items.is_empty() { edge } else { 1 });
            self.doc.dedent(1);
            self.line(edge);
            self.tok(close);
        }
        self.context = context;
        self.doc.close(group);
        group
    }
}

/// How the elements of a broken list are placed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ListStyle {
    /// One on each line.
    Lines,
    /// As many on a line as fit.
    Fill,
    /// In the rows of the source.
    Table,
}

/// True for brackets after which an empty line makes no sense.
fn is_opening(kind: T) -> bool {
    matches!(
        kind,
        T::LBrace | T::LParen | T::LBracket | T::StrOpen | T::Eof
    )
}

fn is_closing(kind: T) -> bool {
    matches!(
        kind,
        T::RBrace | T::RParen | T::RBracket | T::StrClose | T::Eof
    )
}

/// True if the token can be the last of a value or a name.
fn ends_value(kind: T) -> bool {
    kind.is_word()
        || matches!(
            kind,
            T::Underscore
                | T::Number
                | T::Char
                | T::Color
                | T::Str
                | T::StrEnd
                | T::RParen
                | T::RBracket
                | T::RBrace
                // `List<int>`
                | T::Gt
                | T::Question
                | T::QuestionQuestion
        )
}
