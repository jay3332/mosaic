//! A value that is compared with `none`, and then used as if that had taken the `?` from its type.
//!
//! In other languages it does. Here, `if let` and `let … else` give the value inside a name. Each use is a mistake of
//! its own, so this looks at what was reported after a test, and says there how the test is written.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_syntax::ast::{self, BinaryOp, ExprKind};

use super::Body;

const NAME_IT: &str = "give the value a name where it is tested";
const LEAVE_THERE: &str = "leave where the value gets its name";

/// `value != none` or `value == none`
struct Test<'a> {
    value: &'a ast::Expr,
    whole: Span,
}

impl Body<'_, '_> {
    /// `if x != none { … x … }`. What is new since `from` was reported in this `if`.
    pub(super) fn after_test(&mut self, i: &ast::If, from: usize) {
        if !self.c.diagnostics[from..].iter().any(is_about_none) {
            return;
        }
        let mut tests = Vec::new();
        for part in &i.cond.parts {
            if let ast::ConditionPart::Expr(e) = part {
                conjuncts(e, &mut tests);
            }
        }
        for test in tests {
            let text = self.c.text(test.value.span).to_owned();
            let after = Span::new(test.whole.file, test.whole.end, i.then.span.end);
            let fix = simple_name(test.value)
                .and_then(|name| self.as_let(test.whole, format!("let {name} = {name}")))
                .map(|(span, new)| (NAME_IT, span, new));
            let name = last_word(&text);
            let better = format!("`if let {name} = {text} {{ … }}` gives the value itself a name");
            self.explain(from, after, &test, &better, fix);
        }
    }

    /// `if x == none { return }` and `… x …` in a statement after it.
    pub(super) fn after_guards(&mut self, stmts: &[ast::Stmt], from: usize) {
        if !self.c.diagnostics[from..].iter().any(is_about_none) {
            return;
        }
        let Some(end) = stmts.last().map(|s| s.span.end) else {
            return;
        };
        for (at, stmt) in stmts.iter().enumerate() {
            let ast::StmtKind::Expr(ast::Expr {
                kind: ExprKind::If(i),
                ..
            }) = &stmt.kind
            else {
                continue;
            };
            let [ast::ConditionPart::Expr(cond)] = &i.cond.parts[..] else {
                continue;
            };
            let Some(test) = test(cond, BinaryOp::Eq) else {
                continue;
            };
            let leaves = matches!(
                i.then.stmts.last().map(|s| &s.kind),
                Some(ast::StmtKind::Return(_) | ast::StmtKind::Break | ast::StmtKind::Continue)
            );
            if !leaves || i.or_else.is_some() {
                continue;
            }
            let text = self.c.text(test.value.span).to_owned();
            let name = last_word(&text);
            let is_new = |name: Symbol| !self.names[self.block..].iter().any(|(n, _)| *n == name);
            let simple = simple_name(test.value);
            let (fix, better) = match simple {
                // A second `let` in the same block can't have the name.
                Some(name) if !is_new(name) => {
                    let declared = stmts[..at].last().and_then(|before| {
                        let end = declares_alone(before, name)?;
                        let to = Span::new(end.file, end.start, i.then.span.start);
                        let is_plain = !self.c.text(before.span).ends_with('}');
                        is_plain.then(|| (LEAVE_THERE, to, " else ".to_owned()))
                    });
                    let better = format!(
                        "a `let` can leave itself if there is none: `let {name} = … else {{ … }}`"
                    );
                    (declared, better)
                }
                _ => {
                    let fix = simple.map(|name| {
                        let head = Span::new(stmt.span.file, stmt.span.start, i.then.span.start);
                        (NAME_IT, head, format!("let {name} = {name} else "))
                    });
                    let better = format!(
                        "`let {name} = {text} else {{ … }}` leaves if there is none, and gives the value itself a name"
                    );
                    (fix, better)
                }
            };
            let after = Span::new(stmt.span.file, stmt.span.end, end);
            self.explain(from, after, &test, &better, fix);
        }
    }

    /// Adds to what was reported about the tested value in `after`.
    fn explain(
        &mut self,
        from: usize,
        after: Span,
        test: &Test<'_>,
        better: &str,
        fix: Option<(&str, Span, String)>,
    ) {
        let text = self.c.text(test.value.span).to_owned();
        let file = &self.c.project.sources.file(after.file).text;
        let is_it = |span: Span| {
            crate::text::is_inside(span, after)
                && (file[span.start as usize..span.end as usize] == text
                    // A member that it doesn't have.
                    || file[after.start as usize..span.start as usize]
                        .strip_suffix('.')
                        .and_then(|before| before.strip_suffix(text.as_str()))
                        .is_some_and(|before| {
                            !before.ends_with(|c: char| c.is_alphanumeric() || "_.?".contains(c))
                        }))
        };
        // A new name for the value couldn't be assigned.
        let fix = fix.filter(|_| {
            let code = &file[after.start as usize..after.end as usize];
            !crate::text::words(code, &text).any(|at| is_assigned(&code[at + text.len()..]))
        });
        for diagnostic in &mut self.c.diagnostics[from..] {
            let mut spans = diagnostic.labels.iter().map(|label| label.span);
            if !is_about_none(diagnostic) || !(is_it(diagnostic.span) || spans.any(is_it)) {
                continue;
            }
            let mut new = diagnostic.clone().label(
                test.whole,
                format!("this doesn't change the type of `{text}`"),
            );
            new.notes = vec![better.to_owned()];
            if let Some((title, span, text)) = &fix {
                new = new.fix(FixStatus::Likely, *title, *span, text.clone());
                new.fixes.rotate_right(1);
            }
            *diagnostic = new;
        }
    }

    /// A part of the condition of an `if` as `let … = …`, which stands by itself between commas.
    pub(super) fn as_let(&self, mut whole: Span, mut new: String) -> Option<(Span, String)> {
        let text = &self.c.project.sources.file(whole.file).text;
        let before = text[..whole.start as usize].trim_end();
        if let Some(before) = before.strip_suffix("&&") {
            whole.start = before.trim_end().len() as u32;
            new.insert_str(0, ", ");
        } else if !before.ends_with("if") && !before.ends_with(',') {
            return None;
        }
        let after = text[whole.end as usize..].trim_start();
        if after.starts_with("&&") {
            whole.end = (text.len() - after.len() + 2) as u32;
            new.push(',');
        } else if !after.starts_with(['{', ',']) {
            return None;
        }
        Some((whole, new))
    }
}

/// Whether it may say that a value can be `none`.
fn is_about_none(diagnostic: &Diagnostic) -> bool {
    matches!(
        diagnostic.code,
        "type.optional" | "type.operator" | "type.not_comparable"
    )
}

/// The tests for a value that must all hold.
fn conjuncts<'a>(e: &'a ast::Expr, tests: &mut Vec<Test<'a>>) {
    if let ExprKind::Binary(BinaryOp::And, a, b) = &e.kind {
        conjuncts(a, tests);
        conjuncts(b, tests);
    } else {
        tests.extend(test(e, BinaryOp::Ne));
    }
}

fn test(e: &ast::Expr, with: BinaryOp) -> Option<Test<'_>> {
    match &e.kind {
        ExprKind::Paren(inner) => {
            let test = test(inner, with)?;
            Some(Test {
                whole: e.span,
                ..test
            })
        }
        ExprKind::Binary(op, value, none) if *op == with => {
            let is_none = matches!(none.kind, ExprKind::None);
            is_none.then_some(Test {
                value,
                whole: e.span,
            })
        }
        _ => None,
    }
}

/// The end of `let name = …`, if that is all that this does.
fn declares_alone(stmt: &ast::Stmt, name: Symbol) -> Option<Span> {
    match &stmt.kind {
        ast::StmtKind::Let {
            mutable: false,
            pattern,
            ty: None,
            value,
            or_else: None,
        } if matches!(pattern.kind, ast::PatternKind::Name(own) if own == name) => {
            Some(value.span.at_end())
        }
        _ => None,
    }
}

fn simple_name(e: &ast::Expr) -> Option<Symbol> {
    match e.kind {
        ExprKind::Name(name) => Some(name),
        _ => None,
    }
}

/// The last name of `user.address`, for the value in it.
fn last_word(text: &str) -> &str {
    let name = text.rsplit('.').next().unwrap_or(text);
    match name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        true => name,
        false => "value",
    }
}

/// Whether an assignment to a name or a part of it follows the name here.
fn is_assigned(after: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || "_.[]".contains(c);
    let operator = after.trim_start_matches(is_part).trim_start();
    let operator = operator.trim_start_matches(['+', '-', '*', '/', '%']);
    operator.starts_with('=') && !operator.starts_with("==") && !operator.starts_with("=>")
}
