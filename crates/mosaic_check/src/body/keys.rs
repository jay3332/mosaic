//! Keys as other languages ask for them, such as `e.key === "Enter"`, `e.ctrlKey` and `k == .enter`.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId};
use mosaic_syntax::ast::{self, BinaryOp as Op, ExprKind, Ident};

use super::Body;
use super::shortcuts::named_key;
use crate::checker::Checker;

/// How one asks for a key.
const KEY: &str = "`k.is(.enter)` asks for a key that has a name, `k.text` is what a key types, and `k.shortcut(\"s\")` is ⌘S or Ctrl+S";

/// How one asks for a key with the shortcut key.
const COMMAND: &str = "`k.command` is the shortcut key, Command on Apple's systems and Control elsewhere; `k.shortcut(\"s\")` asks for both keys, and `k.modifiers` has each one";

/// How one asks for a `Shortcut`.
pub(super) const FITS: &str = "a `Shortcut` is asked itself: `s.fits(k)`";

impl Checker<'_> {
    /// Whether a type is the `Key` of the library.
    pub(crate) fn is_key(&self, ty: TyId) -> bool {
        let key = self.lang.structs.get(&Symbol::new("Key"));
        matches!(self.kind(ty), Ty::Struct(id, _) if key == Some(id))
    }

    /// What a member that a `Key` doesn't have is called here. `key` is what stands before the `.`.
    pub(crate) fn meant_of_key(
        &self,
        diagnostic: &Diagnostic,
        key: Span,
        name: Ident,
    ) -> Option<Diagnostic> {
        let word = name.name.as_str().replace('_', "").to_lowercase();
        let word = word.strip_suffix("key").filter(|w| !w.is_empty());
        let word = word.map_or_else(|| name.name.as_str().to_lowercase(), str::to_owned);
        let written = match word.as_str() {
            "ctrl" | "control" | "meta" | "cmd" | "super" | "win" => "command",
            "shift" => "modifiers.shift",
            "alt" | "option" => "modifiers.alt",
            "key" | "code" | "keycode" | "key_code" | "which" | "char" | "character"
            | "characters" => return Some(self.compared_key(diagnostic, key, name, &word)),
            _ => return None,
        };
        let status = match written {
            "command" => FixStatus::Likely,
            _ => FixStatus::Certain,
        };
        let title = format!("use `{written}`");
        let diagnostic = diagnostic.clone().fix(status, title, name.span, written);
        Some(match written {
            "command" => diagnostic.note(COMMAND),
            _ => diagnostic,
        })
    }

    /// `e.key == "Enter"`, `e.key == .enter`, `match e.key` and `e.code == "KeyS"`.
    fn compared_key(
        &self,
        diagnostic: &Diagnostic,
        key: Span,
        name: Ident,
        word: &str,
    ) -> Diagnostic {
        let diagnostic = diagnostic.clone().note(KEY);
        let code = &self.project.sources.file(name.span.file).text;
        let rest = code.get(name.span.end as usize..);
        let Some((is_not, text, len)) = rest.and_then(compared_with) else {
            let before = code.get(..key.start as usize).unwrap_or_default();
            return match before.trim_end().ends_with("match") {
                true => diagnostic.fix(FixStatus::Likely, "use `named`", name.span, "named"),
                false => diagnostic,
            };
        };
        let object = self.text(key);
        let new = if let Some(named) = named_key(&text.replace('_', " ")) {
            let not = if is_not { "!" } else { "" };
            format!("{not}{object}.is(.{named})")
        } else {
            let is_place = matches!(word, "code" | "keycode" | "key_code");
            let typed = match is_place {
                true => ["Key", "Digit"]
                    .iter()
                    .find_map(|start| text.strip_prefix(start)),
                false => Some(text),
            };
            let Some(typed) = typed.filter(|typed| typed.chars().count() == 1) else {
                return diagnostic;
            };
            let op = if is_not { "!=" } else { "==" };
            match is_place {
                true => format!("{object}.base {op} \"{}\"", typed.to_lowercase()),
                false => format!("{object}.text {op} \"{typed}\""),
            }
        };
        let whole = Span::new(key.file, key.start, name.span.end + len);
        diagnostic.fix(FixStatus::Likely, format!("write `{new}`"), whole, new)
    }
}

/// Reads ` == "Enter"` or ` == .enter`: whether it is a `!=`, the text or the name, and how long all of it is.
fn compared_with(rest: &str) -> Option<(bool, &str, u32)> {
    let after = rest.trim_start_matches(' ');
    let is_not = after.starts_with("!=");
    let after = after.strip_prefix(if is_not { "!=" } else { "==" })?;
    let after = after.trim_start_matches(' ');
    if let Some(after) = after.strip_prefix('.') {
        let len = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let (name, after) = after.split_at(len.unwrap_or(after.len()));
        return Some((is_not, name, (rest.len() - after.len()) as u32));
    }
    let after = after.strip_prefix('"')?;
    let (text, after) = after.split_once('"')?;
    let is_plain = !text.contains(['\\', '$', '\n']);
    is_plain.then_some((is_not, text, (rest.len() - after.len()) as u32))
}

impl<'a> Body<'_, 'a> {
    /// `k == .enter`: the name of a key beside the key, after which `reported` was said about the name.
    pub(super) fn is_named_key(
        &mut self,
        op: Op,
        key: (TyId, &'a ast::Expr),
        name: &'a ast::Expr,
        reported: usize,
    ) {
        let ExprKind::Implied(written) = name.kind else {
            return;
        };
        let Some(diagnostic) = self.c.diagnostics.get(reported) else {
            return;
        };
        if !self.c.is_key(key.0) || diagnostic.code != "type.unknown_implied" {
            return;
        }
        let Some(named) = named_key(&written.name.as_str().replace('_', " ")) else {
            return;
        };
        let new = self.key_question(op, key.1.span, &named);
        let whole = key.1.span.to(name.span);
        let diagnostic = &mut self.c.diagnostics[reported];
        let title = format!("write `{new}`");
        diagnostic.notes =
            vec!["`.enter` is the name of a key, and a `Key` also has what is held with it".into()];
        diagnostic.fixes.clear();
        *diagnostic = diagnostic.clone().fix(FixStatus::Likely, title, whole, new);
    }

    /// `k == "a"` and `k == "Enter"`.
    pub(super) fn key_beside_text(
        &self,
        op: Op,
        key: (TyId, Span),
        text: &ast::Expr,
        diagnostic: &Diagnostic,
    ) -> Option<Diagnostic> {
        if !self.c.is_key(key.0) || !matches!(op, Op::Eq | Op::Ne) {
            return None;
        }
        let diagnostic = diagnostic.clone().note(KEY);
        let written = self.c.text(text.span).strip_prefix('"');
        let written = written
            .and_then(|text| text.strip_suffix('"'))
            .unwrap_or("");
        if let Some(named) = named_key(written) {
            let new = self.key_question(op, key.1, &named);
            let title = format!("write `{new}`");
            let whole = key.1.to(text.span);
            return Some(diagnostic.fix(FixStatus::Likely, title, whole, new));
        }
        Some(match written.chars().count() {
            1 => diagnostic.fix(FixStatus::Likely, "use `.text`", key.1.at_end(), ".text"),
            _ => diagnostic,
        })
    }

    /// `k.is(.enter)`
    fn key_question(&self, op: Op, key: Span, named: &str) -> String {
        let not = if op == Op::Ne { "!" } else { "" };
        format!("{not}{}.is(.{named})", self.as_object(key))
    }

    /// Where a `key` handler does something with the key, and `return true` is missing. False if that can't be told.
    pub(super) fn where_key_is_used(&self, block: &ast::Block, out: &mut Vec<Edit>) -> bool {
        let Some(last) = block.stmts.last() else {
            return true;
        };
        match &last.kind {
            ast::StmtKind::Expr(e) => match &e.kind {
                ExprKind::If(chosen) => {
                    let or_else = chosen.or_else.as_ref();
                    return self.where_key_is_used(&chosen.then, out)
                        && or_else.is_none_or(|block| self.where_key_is_used(block, out));
                }
                ExprKind::Match(_) => return false,
                _ => {}
            },
            ast::StmtKind::Return(_)
            | ast::StmtKind::Break
            | ast::StmtKind::Continue
            | ast::StmtKind::Go(_) => {
                return false;
            }
            _ => {}
        }
        let file = &self.c.project.sources.file(last.span.file).text;
        let before = &file[..last.span.start as usize];
        let line = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
        let text = match line.chars().all(char::is_whitespace) {
            true => format!("\n{line}return true"),
            false => "; return true".into(),
        };
        out.push(Edit {
            span: last.span.at_end(),
            text,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::compared_with;

    #[test]
    fn a_comparison_is_read_from_the_text() {
        assert_eq!(compared_with(" == \"Enter\" {"), Some((false, "Enter", 11)));
        assert_eq!(compared_with("!=\"a\""), Some((true, "a", 5)));
        assert_eq!(compared_with(" == other"), None);
        assert_eq!(compared_with(" == \"$name\""), None);
        assert_eq!(compared_with(")"), None);
    }
}
