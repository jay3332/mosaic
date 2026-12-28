//! Types, patterns, and what stands between the name of a function and its body.

use super::doc::AssignStyle;
use super::walk::Walker;
use crate::ast::{
    Func, FuncBody, Generic, Given, Ident, Param, Pattern, PatternKind, Type, TypeKind,
};
use crate::token::TokenKind as T;

impl<'a> Walker<'a> {
    // Types.

    pub fn ty(&mut self, ty: &'a Type) {
        let mut inner = ty;
        let mut counts = 0;
        loop {
            inner = match &inner.kind {
                TypeKind::Optional(of) => of,
                TypeKind::Fixed(of) => {
                    counts += 1;
                    &of.item
                }
                _ => break,
            };
        }
        let mut open = self.open_parens(inner.span.start);
        self.plain_type(inner);
        // `T??` is one token for two levels, and there can be parentheses between levels.
        loop {
            match self.next() {
                T::Question | T::QuestionQuestion => self.any(),
                // `[4]` stands right behind its type.
                T::LBracket if counts > 0 => {
                    counts -= 1;
                    self.any();
                    self.any();
                    self.tok(T::RBracket);
                }
                T::RParen if open > 0 => {
                    self.close_parens(1);
                    open -= 1;
                }
                _ => break,
            }
        }
        self.close_parens(open);
    }

    fn plain_type(&mut self, ty: &'a Type) {
        match &ty.kind {
            TypeKind::Named(path, args) => {
                self.path(path.parts.len());
                self.type_args(args);
            }
            TypeKind::Tuple(parts) => {
                self.list(T::LParen, T::RParen, parts, Self::ty);
            }
            TypeKind::Func {
                is_async,
                params,
                names,
                ret,
            } => {
                if *is_async {
                    self.tok(T::Async);
                    self.space();
                }
                let mut names = names.iter();
                self.list(T::LParen, T::RParen, params, |w, ty| {
                    if let Some(Some(_)) = names.next() {
                        w.any();
                        w.tok(T::Colon);
                        w.space();
                    }
                    w.ty(ty);
                });
                self.space();
                self.tok(T::Arrow);
                self.space();
                self.ty(ret);
            }
            TypeKind::Given(_, ty) => {
                self.any();
                self.space();
                self.tok(T::Eq);
                self.space();
                self.ty(ty);
            }
            TypeKind::Asked(_, bounds) => {
                self.any();
                self.bounds(bounds);
            }
            TypeKind::Optional(_) | TypeKind::Fixed(_) | TypeKind::Error => self.lost = true,
        }
    }

    /// Parentheses that only group, before something that starts at `start`. The tree doesn't have them.
    fn open_parens(&mut self, start: u32) -> usize {
        let mut count = 0;
        while self.next() == T::LParen && self.next_start() < start {
            self.any();
            count += 1;
        }
        count
    }

    fn close_parens(&mut self, count: usize) {
        for _ in 0..count {
            if self.next() == T::Comma {
                self.skip(T::Comma);
            }
            self.trail(1);
            self.tok(T::RParen);
        }
    }

    /// `<A, B>` after a name.
    pub fn type_args(&mut self, args: &'a [Type]) {
        if args.is_empty() {
            return;
        }
        self.tok(T::Lt);
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                self.comma();
                self.space();
            }
            self.ty(arg);
        }
        self.tok(T::Gt);
    }

    /// `a.b.c`, with this many parts.
    pub fn path(&mut self, parts: usize) {
        for i in 0..parts {
            if i > 0 {
                self.tok(T::Dot);
            }
            self.any();
        }
    }

    /// `: T` if there is a type.
    pub fn type_note(&mut self, ty: Option<&'a Type>) {
        if let Some(ty) = ty {
            self.tok(T::Colon);
            self.space();
            self.ty(ty);
        }
    }

    /// `<T: A + B>` after the name of a declaration.
    pub fn generics(&mut self, generics: &'a [Generic]) {
        if generics.is_empty() {
            return;
        }
        self.tok(T::Lt);
        for (i, generic) in generics.iter().enumerate() {
            if i > 0 {
                self.comma();
                self.space();
            }
            self.any();
            self.bounds(&generic.bounds);
            if let Some(default) = &generic.default {
                self.space();
                self.tok(T::Eq);
                self.space();
                self.ty(default);
            }
        }
        self.tok(T::Gt);
    }

    /// `: A + B` behind a name, if there are any.
    pub fn bounds(&mut self, bounds: &'a [Type]) {
        for (n, bound) in bounds.iter().enumerate() {
            if n == 0 {
                self.tok(T::Colon);
            } else {
                self.space();
                self.tok(T::Plus);
            }
            self.space();
            self.ty(bound);
        }
    }

    // Patterns.

    pub fn pattern(&mut self, pattern: &'a Pattern) {
        let groups = match &pattern.kind {
            // `(a) | b` starts with a parenthesis that belongs to the first part.
            PatternKind::Or(parts) if self.next() == T::LParen => {
                let second = parts.get(1).map_or(0, |p| p.span.start);
                let mut count = 0;
                while self.next() == T::LParen && self.end_of_braces(0) > second {
                    self.any();
                    count += 1;
                }
                count
            }
            _ => self.open_parens(pattern.span.start),
        };
        match &pattern.kind {
            PatternKind::Any | PatternKind::Name(_) => self.any(),
            PatternKind::Case { path, args, .. } => {
                if let Some(path) = path {
                    self.path(path.parts.len());
                }
                if self.next() == T::Dot {
                    self.any();
                }
                self.any();
                if let Some(args) = args {
                    self.patterns(args);
                }
            }
            PatternKind::Literal(value) => {
                self.expr(value);
            }
            PatternKind::Range { start, end, .. } => {
                self.expr(start);
                self.any();
                self.expr(end);
            }
            PatternKind::Tuple(parts) => self.patterns(parts),
            PatternKind::Or(parts) => {
                let group = self.open();
                self.doc.indent(2);
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        self.line(1);
                        self.tok(T::Pipe);
                        self.space();
                    }
                    self.pattern(part);
                }
                self.doc.dedent(2);
                self.doc.close(group);
            }
            PatternKind::Error => self.lost = true,
        }
        self.close_parens(groups);
    }

    fn patterns(&mut self, parts: &'a [Pattern]) {
        self.list(T::LParen, T::RParen, parts, Self::pattern);
    }

    // Functions.

    pub fn params(&mut self, params: &'a [Param]) {
        self.list(T::LParen, T::RParen, params, Self::param);
    }

    pub fn param(&mut self, param: &'a Param) {
        if param.is_out {
            self.tok(T::Out);
            self.space();
        }
        if param.is_kept {
            self.tok(T::Keep);
            self.space();
        }
        if param.is_mutating {
            self.tok(T::Mutating);
            self.space();
        }
        self.any();
        self.type_note(param.ty.as_ref());
        self.given(param.given.as_deref());
        if let Some(default) = &param.default {
            self.space();
            self.tok(T::Eq);
            self.space();
            self.expr(default);
        }
    }

    /// The words before `func` or `computed`, in the order of the fields of [`Func`].
    pub fn modifiers(&mut self) {
        const ORDER: [T; 6] = [
            T::Async,
            T::Static,
            T::Const,
            T::Mutating,
            T::Pure,
            T::Intrinsic,
        ];
        let rank = |kind: T| ORDER.iter().position(|k| *k == kind);
        let mut count = 0;
        let mut sorted = true;
        while let Some(here) = rank(self.nth(count)) {
            sorted &= count == 0 || rank(self.nth(count - 1)) < Some(here);
            count += 1;
        }
        if sorted || self.has_comment_before(self.start_of(count)) {
            for _ in 0..count {
                self.any();
                self.space();
            }
            return;
        }
        let first = self.at;
        for kind in ORDER {
            if self.tokens[first..first + count]
                .iter()
                .any(|t| t.kind == kind)
            {
                self.doc.text(kind.text().unwrap_or_default());
                self.doc.space();
            }
        }
        for _ in 0..count {
            self.took();
        }
        self.space();
        // Only one space separates them from what follows.
    }

    /// Everything of a function but its body.
    pub fn signature(&mut self, func: &'a Func) {
        self.private(func.is_private);
        self.modifiers();
        self.tok(T::Func);
        self.space();
        self.any();
        self.generics(&func.generics);
        self.params(&func.params);
        self.result(func.ret.as_ref(), func.given.as_deref(), &func.needs);
    }

    /// ` count: size free: "pack_free"`, as it is written.
    fn given(&mut self, given: Option<&'a Given>) {
        let Some(given) = given else { return };
        while !self.lost && self.start_of(0) < given.span.end {
            let is_count = self.src[self.start_of(0) as usize..].starts_with("count");
            self.space();
            self.any();
            self.tok(T::Colon);
            self.space();
            match &given.count {
                Some(count) if is_count => {
                    self.expr(count);
                }
                _ => {
                    self.plain_string();
                }
            }
        }
    }

    /// `-> T needs { a, b }`, in this order.
    fn result(&mut self, ret: Option<&'a Type>, given: Option<&'a Given>, mut needs: &'a [Ident]) {
        if self.next() == T::Needs
            && let Some(ret) = ret
        {
            let first = self.at;
            let end = self.end_of_braces(1);
            let arrow = self.tokens[first..]
                .iter()
                .position(|t| t.span.start >= end)
                .map_or(first, |n| first + n);
            if !self.has_comment_before(ret.span.end) && self.tokens[arrow].kind == T::Arrow {
                self.at = arrow;
                self.result_type(ret);
                self.given(given);
                let (after, prev_end) = (self.at, self.prev_end);
                self.at = first;
                let rest = self.needs(needs);
                self.at = after;
                self.prev_end = prev_end;
                needs = rest;
            } else {
                needs = self.needs(needs);
                self.result_type(ret);
                self.given(given);
            }
        } else if let Some(ret) = ret {
            self.result_type(ret);
            self.given(given);
        }
        while self.next() == T::Needs {
            needs = self.needs(needs);
        }
    }

    fn result_type(&mut self, ret: &'a Type) {
        self.space();
        self.tok(T::Arrow);
        self.space();
        self.ty(ret);
    }

    /// ` needs { a, b }` with the first of these names. Returns the rest, which another list after it has.
    pub fn needs(&mut self, names: &'a [Ident]) -> &'a [Ident] {
        let end = self.end_of_braces(1);
        let count = names.iter().take_while(|n| n.span.start < end).count();
        self.space();
        self.tok(T::Needs);
        self.space();
        self.list(T::LBrace, T::RBrace, &names[..count], |w, _| w.any());
        &names[count..]
    }

    pub fn func_body(&mut self, body: &'a FuncBody) {
        self.space();
        match body {
            FuncBody::Expr(value) => {
                self.tok(T::Eq);
                self.func_value(value);
            }
            FuncBody::Block(block) => {
                self.block(block);
            }
        }
    }

    /// `= "name"`
    pub fn foreign_name(&mut self) {
        self.space();
        self.tok(T::Eq);
        let assign = self.assign(AssignStyle::Start);
        self.plain_string();
        self.doc.assigned(assign, None);
    }
}
