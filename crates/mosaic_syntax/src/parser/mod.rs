//! Tokens → tree.
//!
//! Recursive descent, with precedence climbing for operators. The parser looks ahead but never goes back, so
//! its time is linear. It always gives a tree: see [`recover`] for how it continues after a mistake.

mod annotation;
mod args;
mod component;
mod condition;
mod data;
mod expr;
mod foreign;
mod func;
mod items;
mod jsx;
mod lambda;
mod letters;
mod naming;
mod numbered;
mod pattern;
mod pools;
mod postfix;
mod primary;
pub(crate) mod recover;
mod sign;
mod stmt;
mod style;
mod system;
mod types;

use mosaic_base::{Diagnostic, FileId, Severity, Span, Symbol};

pub use self::args::handler_like_property;
pub use self::primary::block_as_argument;
use crate::ast::{Annotation, Block, Expr, ExprKind, Ident, Module, Type, TypeKind};
use crate::lexer::{BraceInString, Lexed, lex};
use crate::token::{Comment, CommentKind, Token, TokenKind as T};

/// How deep expressions, blocks, types and patterns may nest. Every tree is at most this deep per item, so that
/// recursive code can walk it on an ordinary stack.
///
/// The parser itself needs up to 1.2 MB of stack at this depth when optimized, 1.5 MB in the development profile of
/// this workspace and more than 4 MB without any optimization. Ordinary files need a few dozen KB.
pub const MAX_DEPTH: u32 = 256;

/// What [`parse`] gives.
#[derive(Clone, Debug)]
pub struct Parsed {
    /// The tree, complete even when there are errors.
    pub module: Module,
    /// Every token of the file, ending with [`T::Eof`].
    pub tokens: Vec<Token>,
    /// Every comment, in order.
    pub comments: Vec<Comment>,
    /// Problems, in order of position.
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    /// True when nothing is wrong enough to reject the file.
    pub fn is_ok(&self) -> bool {
        self.diagnostics
            .iter()
            .all(|d| d.severity != Severity::Error)
    }
}

/// Parses a file.
pub fn parse(file: FileId, text: &str) -> Parsed {
    let mut parser = Parser::new(file, text);
    let docs = parser.module_docs();
    let items = parser.items();
    let mut annotations = std::mem::take(&mut parser.annotations);
    annotations.sort_by_key(|annotation| annotation.span.start);
    let has_fixed = parser.has_fixed;
    parser.finish(Module {
        items,
        docs,
        annotations,
        has_fixed,
    })
}

/// Parses one expression, for tools such as `mosaic eval` and watch windows.
pub fn parse_expr(file: FileId, text: &str) -> (Expr, Vec<Diagnostic>) {
    let mut parser = Parser::new(file, text);
    let expr = parser.expr();
    parser.expect_end();
    (expr, parser.finish(Module::default()).diagnostics)
}

/// Parses one type.
pub fn parse_type(file: FileId, text: &str) -> (Type, Vec<Diagnostic>) {
    let mut parser = Parser::new(file, text);
    let ty = parser.ty();
    parser.expect_end();
    (ty, parser.finish(Module::default()).diagnostics)
}

/// What the surroundings of an expression allow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Ctx {
    /// In the head of `if`, `for` and the like, where `{` starts the body and never a children block.
    head: bool,
    /// Inside parentheses or brackets, where a line break ends nothing.
    free: bool,
    /// In the guard of a match arm, where `=>` starts the arm's body and never a lambda's.
    guard: bool,
    /// Where a `:` ends the key of a map.
    key: bool,
    /// In the pattern of `s.reaches(.failed(_))`, which is read like the arguments of any other call.
    pattern: bool,
    /// On the line of the `:` that opens a block in Python, where `else` ends it.
    colon: bool,
}

impl Ctx {
    const BLOCK: Self = Self {
        head: false,
        free: false,
        guard: false,
        key: false,
        pattern: false,
        colon: false,
    };
    const PAREN: Self = Self {
        free: true,
        ..Self::BLOCK
    };
}

struct Parser<'a> {
    file: FileId,
    text: &'a str,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    diagnostics: Vec<Diagnostic>,
    braces_in_strings: Vec<BraceInString>,
    names_beyond_ascii: Vec<Span>,
    /// Index of the current token.
    pos: usize,
    /// The current token, never [`T::Error`].
    tok: Token,
    /// The last token consumed; an empty one at the start of the file.
    prev: Token,
    /// The first comment not yet passed.
    comment: usize,
    annotations: Vec<Annotation>,
    has_fixed: bool,
    /// The `///` lines above the annotations of what is read next.
    kept_docs: Option<String>,
    ctx: Ctx,
    /// In the block of a `test`.
    in_test: bool,
    /// In the braces of a struct, an enum, a trait or an `extend`.
    in_type: bool,
    /// Levels of nesting around the current position.
    depth: u32,
    /// Levels of nesting inside what the current function has parsed so far.
    height: u32,
    recovery: recover::State,
    naming: naming::State,
    /// The `{` that comes next is an argument, which can be views.
    may_be_views: bool,
    /// Inside of an `extern` block, where `count:` and `free:` can stand behind a type.
    is_foreign: bool,
    names: NameCache<'a>,
    pools: pools::Pools,
}

impl<'a> Parser<'a> {
    fn new(file: FileId, text: &'a str) -> Self {
        let Lexed {
            tokens,
            comments,
            diagnostics,
            braces_in_strings,
            names_beyond_ascii,
        } = lex(file, text);
        let mut parser = Self {
            file,
            text,
            pos: 0,
            tok: tokens[0],
            prev: Token {
                kind: T::Eof,
                newline_before: true,
                broken: false,
                span: Span::new(file, 0, 0),
            },
            tokens,
            comments,
            diagnostics,
            braces_in_strings,
            names_beyond_ascii,
            comment: 0,
            annotations: Vec::new(),
            has_fixed: false,
            kept_docs: None,
            in_test: false,
            in_type: false,
            ctx: Ctx::BLOCK,
            depth: 0,
            height: 0,
            recovery: recover::State::default(),
            naming: naming::State::default(),
            may_be_views: false,
            is_foreign: false,
            names: NameCache::new(),
            pools: pools::Pools::default(),
        };
        parser.expect_lexed();
        parser.pass_errors();
        parser
    }

    fn finish(mut self, module: Module) -> Parsed {
        self.report_strays();
        self.report_names();
        self.restore_keywords();
        self.report_braces_in_strings();
        self.report_late_module_docs();
        self.restore_split_tokens();
        self.report_letters(&module);
        self.doubt_fixes();
        self.sort_diagnostics();
        Parsed {
            module,
            tokens: self.tokens,
            comments: self.comments,
            diagnostics: self.diagnostics,
        }
    }

    // Reading tokens.

    /// The kind of the token `n` after the current one.
    #[inline]
    fn nth(&self, n: usize) -> T {
        self.tokens.get(self.pos + n).map_or(T::Eof, |t| t.kind)
    }

    /// The token `n` after the current one, or the last.
    #[inline]
    fn nth_token(&self, n: usize) -> Token {
        *self
            .tokens
            .get(self.pos + n)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }

    #[inline]
    fn at(&self, kind: T) -> bool {
        self.tok.kind == kind
    }

    /// True when the current token is on the same line as the previous one.
    #[inline]
    fn same_line(&self) -> bool {
        !self.tok.newline_before
    }

    /// True when nothing separates the current token from the previous one.
    #[inline]
    fn touching(&self) -> bool {
        self.tok.span.start == self.prev.span.end
    }

    #[inline]
    fn bump(&mut self) {
        self.prev = self.tok;
        if self.tok.kind != T::Eof {
            self.pos += 1;
            self.tok = self.tokens[self.pos];
            if self.tok.kind == T::Error {
                self.pass_errors();
            }
        }
    }

    /// Error tokens have been reported, so they are passed over, and what follows from them is not reported.
    #[cold]
    fn pass_errors(&mut self) {
        let mut newline = false;
        while self.tok.kind == T::Error {
            newline |= self.tok.newline_before;
            self.pos += 1;
            self.tok = self.tokens[self.pos];
            self.recovery.error_at = Some(self.pos);
        }
        self.tok.newline_before |= newline;
    }

    #[inline]
    fn eat(&mut self, kind: T) -> bool {
        let found = self.tok.kind == kind;
        if found {
            self.bump();
        }
        found
    }

    fn slice(&self, span: Span) -> &'a str {
        &self.text[span.start as usize..span.end as usize]
    }

    /// The text of the current token.
    #[inline]
    fn word(&self) -> &'a str {
        self.slice(self.tok.span)
    }

    /// The text of the token `n` after the current one.
    fn nth_word(&self, n: usize) -> &'a str {
        self.slice(self.nth_token(n).span)
    }

    // Making nodes.

    /// From `start` to the end of the last token consumed.
    #[inline]
    fn span_from(&self, start: u32) -> Span {
        Span::new(self.file, start, self.prev.span.end.max(start))
    }

    /// Where something is missing: right after the last token.
    fn missing(&self) -> Span {
        self.prev.span.at_end()
    }

    /// Turns the current token into a name.
    #[inline]
    fn ident(&mut self) -> Ident {
        let span = self.tok.span;
        let name = self.names.get(self.slice(span));
        self.bump();
        Ident { name, span }
    }

    fn missing_ident(&self) -> Ident {
        Ident {
            name: Symbol::EMPTY,
            span: self.missing(),
        }
    }

    fn missing_expr(&self) -> Expr {
        Expr {
            span: self.missing(),
            kind: ExprKind::Error,
        }
    }

    fn missing_type(&self) -> Type {
        Type {
            span: self.missing(),
            kind: TypeKind::Error,
        }
    }

    fn missing_block(&self) -> Block {
        Block {
            span: self.missing(),
            stmts: Vec::new(),
        }
    }

    // Context and depth.

    #[inline]
    fn within<R>(&mut self, ctx: Ctx, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.ctx, ctx);
        let result = f(self);
        self.ctx = outer;
        result
    }

    /// Parses the head of a statement with a body.
    fn head<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let ctx = Ctx {
            head: true,
            guard: false,
            key: false,
            ..self.ctx
        };
        self.within(ctx, f)
    }

    /// Runs `f` one level deeper, or gives up with `None` at the limit.
    #[inline]
    fn deeper<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if self.depth >= MAX_DEPTH {
            self.too_deep();
            return None;
        }
        self.depth += 1;
        let outer = std::mem::replace(&mut self.height, 0);
        let result = f(self);
        self.depth -= 1;
        self.height = outer.max(self.height + 1);
        Some(result)
    }

    /// Runs `f` with its own count of [`Self::height`], for one of several parts side by side.
    #[inline]
    fn beside<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.height, 0);
        let result = f(self);
        self.height = outer.max(self.height);
        result
    }

    /// Called before wrapping what was just parsed in another node; false when that would be too deep.
    #[inline]
    fn wrap(&mut self) -> bool {
        if self.depth + self.height >= MAX_DEPTH {
            self.report_too_deep();
            return false;
        }
        self.height += 1;
        true
    }

    // Comments.

    fn module_docs(&mut self) -> Option<String> {
        let mut docs = None;
        let first = self.tok.span.start;
        for comment in &self.comments {
            if comment.span.start >= first {
                break;
            }
            if comment.kind == CommentKind::ModuleDoc {
                add_doc_line(&mut docs, self.slice(comment.span));
            }
        }
        docs
    }

    /// The `///` lines between the previous token and the current one.
    fn docs(&mut self) -> Option<String> {
        let mut docs = self.kept_docs.take();
        // Where the comment before ends. With one on the same line, `///` documents nothing.
        let mut before = None;
        while let Some(comment) = self.comments.get(self.comment)
            && comment.span.start < self.tok.span.start
        {
            if comment.kind == CommentKind::Doc
                && comment.span.start >= self.prev.span.end
                && (comment.newline_before || self.prev.kind == T::LBrace)
                && before.is_none_or(|end| {
                    let between = Span {
                        start: end,
                        end: comment.span.start,
                        ..comment.span
                    };
                    self.slice(between).contains(['\n', '\r'])
                })
            {
                add_doc_line(&mut docs, self.slice(comment.span));
            }
            if comment.span.start >= self.prev.span.end {
                before = Some(comment.span.end);
            }
            self.comment += 1;
        }
        docs
    }
}

/// Adds a `///` or `//!` line, without its marker and the space after it.
fn add_doc_line(docs: &mut Option<String>, comment: &str) {
    let text = &comment[3..];
    let text = text.strip_prefix(' ').unwrap_or(text);
    match docs {
        None => *docs = Some(text.to_owned()),
        Some(docs) => {
            docs.push('\n');
            docs.push_str(text);
        }
    }
}

/// Remembers recent names, so that most don't go through the shared symbol table.
struct NameCache<'a> {
    slots: Vec<(&'a str, Symbol)>,
}

impl<'a> NameCache<'a> {
    const LEN: usize = 1024;

    fn new() -> Self {
        Self {
            slots: vec![("", Symbol::EMPTY); Self::LEN],
        }
    }

    #[inline]
    fn get(&mut self, text: &'a str) -> Symbol {
        let bytes = text.as_bytes();
        let mut hash = bytes.len() as u32;
        for b in bytes {
            hash = (hash.rotate_left(5) ^ u32::from(*b)).wrapping_mul(0x9e37_79b9);
        }
        let slot = &mut self.slots[(hash >> 22) as usize % Self::LEN];
        if slot.0 != text {
            *slot = (text, Symbol::new(text));
        }
        slot.1
    }
}
