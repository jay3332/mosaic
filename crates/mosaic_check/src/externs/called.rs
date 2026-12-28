//! What C goes on using after a call, and functions of the program that it calls: `keep`, and parameters of a function type.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{ExternId, FuncBody, FuncId, StructId, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::border::At;
use super::{Head, Lang, word_at};
use crate::checker::Checker;

impl<'a> Checker<'a> {
    /// Checks what the functions give that C gets. A stop or a cancel lets C go on, with a 0 in the place of the result.
    pub(super) fn functions_for_c(&mut self, library: ExternId, head: &Head<'a>) {
        if self.externs[library].lang != Some(Lang::C) {
            return;
        }
        for (param, ty) in head.ast.params.iter().zip(&head.params) {
            let Ty::Func { ret, .. } = self.kind(self.underlying(*ty)) else {
                continue;
            };
            let ret = *ret;
            if ret == TypeTable::VOID || self.underlying(ret) == TypeTable::ERROR {
                continue;
            }
            let name = param.name.name;
            let at = param.ty.as_ref().map_or(param.name.span, |ty| ty.span);
            let has_nothing = match self.kind(self.underlying(ret)) {
                Ty::Bool | Ty::Char | Ty::Color | Ty::Dim(_) => true,
                Ty::Int(_) | Ty::Float | Ty::Float32 => true,
                Ty::Optional(inner) => {
                    let known = Some(self.externs[library].known());
                    let inner = self.underlying(*inner);
                    matches!(self.kind(inner), Ty::Opaque(_))
                        && self.crosses(Lang::C, inner, At::Result, known).is_ok()
                }
                _ => false,
            };
            let (message, note) = if !has_nothing {
                (
                    format!("`{name}` can't give C a `{}`", self.show(ret)),
                    "a function for C gives nothing, a number, `bool`, `char` or a handle with `?`",
                )
            } else if param.is_kept {
                (
                    format!("C keeps `{name}`, so it can't give C anything"),
                    "C can call it at any time, and the program doesn't answer in the middle of something else",
                )
            } else if head.ast.is_async {
                (
                    format!("`{name}` is called on another thread, so it can't give C anything"),
                    "a function that isn't `async` calls it on the thread of the program",
                )
            } else {
                continue;
            };
            self.report(Diagnostic::error("extern.callback_result", at, message).note(note));
        }
    }

    /// Checks `keep`, and gives which parameters have it.
    pub(super) fn kept_params(&mut self, library: ExternId, head: &Head<'a>) -> Vec<bool> {
        let ast = head.ast;
        let Some(lang) = self.externs[library].lang else {
            return Vec::new();
        };
        if !ast.params.iter().any(|param| param.is_kept) {
            return Vec::new();
        }
        let given = head.gives.iter().map(|(ty, ..)| *ty);
        let all: Vec<TyId> = head.params.iter().copied().chain(given).collect();
        let has_handle = all.iter().any(|ty| self.has_handle(*ty, &mut Vec::new()));
        for (param, ty) in ast.params.iter().zip(&head.params) {
            if !param.is_kept {
                continue;
            }
            let word = self.keep_word(param);
            if lang != Lang::C {
                let message = format!(
                    "only C needs this, and the function is written in {}",
                    lang.name()
                );
                let whole = Span::new(word.file, word.start, param.name.span.start);
                self.report(
                    Diagnostic::error("extern.keep", word, message)
                        .note("the other languages know by themselves what they go on using")
                        .fix(FixStatus::Likely, "remove `keep`", whole, ""),
                );
                continue;
            }
            let ty = self.underlying(*ty);
            let is_text = |ty: TyId| *self.kind(self.underlying(ty)) == Ty::Str;
            let (is_memory, is_handle) = match self.kind(ty) {
                Ty::Error | Ty::List(_) | Ty::Func { .. } => (true, false),
                Ty::Optional(inner) => (is_text(*inner), self.has_handle(ty, &mut Vec::new())),
                _ => (is_text(ty), self.has_handle(ty, &mut Vec::new())),
            };
            if !is_memory {
                let message = format!(
                    "a `{}` is no memory that C could go on using",
                    self.show(ty)
                );
                let note = match is_handle {
                    true => {
                        "a handle that a call gives keeps those open that the call was given, without a word for it"
                    }
                    false => "`keep` is for texts, `Bytes`, lists of numbers and functions",
                };
                self.report(Diagnostic::error("extern.keep", word, message).note(note));
            } else if !has_handle {
                let name = param.name.name;
                let message =
                    format!("nothing says how long `{name}` is needed: the call has no handle");
                self.report(
                    Diagnostic::error("extern.keep", word, message).note(
                        "it is held until the handle is closed that the call gives, or else the first one that it gets. A function that needs memory for ever can get it from C, in `sources`",
                    ),
                );
            }
        }
        match lang {
            Lang::C => ast.params.iter().map(|param| param.is_kept).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether there is a handle in a value that crosses the border to C.
    fn has_handle(&self, ty: TyId, inside: &mut Vec<StructId>) -> bool {
        match self.kind(self.underlying(ty)) {
            Ty::Opaque(_) => true,
            Ty::Optional(inner) => self.has_handle(*inner, inside),
            Ty::Struct(id, _) if !inside.contains(id) => {
                inside.push(*id);
                let fields = &self.program.structs[*id].fields;
                fields.iter().any(|field| self.has_handle(field.ty, inside))
            }
            _ => false,
        }
    }

    /// `keep` before a parameter.
    fn keep_word(&self, param: &ast::Param) -> Span {
        let name = param.name.span;
        let text = &self.project.sources.file(name.file).text;
        let before = text[..name.start as usize].trim_end();
        let start = before.len().saturating_sub(4);
        word_at(Span::new(name.file, start as u32, name.end), "keep")
    }

    /// Reports `keep` outside of an `extern` block.
    pub fn no_keep(&mut self, param: &'a ast::Param) {
        let word = self.keep_word(param);
        let whole = Span::new(word.file, word.start, param.name.span.start);
        self.report(
            Diagnostic::error(
                "extern.keep",
                word,
                "`keep` is for functions of C that go on using what they get, in an `extern c` block",
            )
            .note("in a program, every value is there for as long as something uses it")
            .fix(FixStatus::Likely, "remove `keep`", whole, ""),
        );
    }

    /// Whether only the program itself calls this, when nobody waits any more for what a call gives.
    pub fn is_for_cancelling(&self, func: FuncId) -> bool {
        matches!(self.program.funcs[func].body, FuncBody::Extern(..))
            && (self.program.opaques.iter()).any(|opaque| opaque.cancel == Some(func))
    }
}
