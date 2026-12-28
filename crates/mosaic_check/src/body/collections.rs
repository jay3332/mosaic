//! Lists, sets, maps and tuples that are written out.

use mosaic_base::diagnostic::Label;
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{Expr, ExprKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, NumberValue};

use super::{Body, Want};
use crate::decl::Structural;
use crate::hash::Map;

impl<'a> Body<'_, 'a> {
    pub(super) fn list(&mut self, items: &'a [ast::Expr], span: Span, want: Want) -> Expr {
        self.note_items(items.iter());
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        let kind = expected.map(|w| self.c.kind(w).clone());
        let (item, is_set) = match kind {
            Some(Ty::List(item)) => (Some(item), false),
            Some(Ty::Set(item)) => (Some(item), true),
            // `[1fr, 200px]` where the tracks of a grid are expected.
            Some(Ty::Enum(..)) if self.is_lang_enum(expected, "Tracks") => {
                (self.lang_enum("Extent"), false)
            }
            Some(Ty::Infer(_)) | None => (None, false),
            Some(_) => (None, false),
        };
        if let Some(item) = item.filter(|i| !self.c.is_open(*i)) {
            let reported = self.c.diagnostics.len();
            let values = items.iter().map(|i| self.check(i, item)).collect();
            self.merge_same(reported, items);
            let ty = if is_set {
                self.c.ty(Ty::Set(item))
            } else {
                self.c.list(item)
            };
            return Expr::new(ExprKind::List(values), ty, span);
        }
        if items.is_empty() {
            match expected {
                Some(w) if !self.c.is_open(w) => {
                    // The place expects something else, which the conversion reports.
                    let shown = self.show(w);
                    if !self.c.has_error(w) {
                        self.report(Diagnostic::error(
                            "type.mismatch",
                            span,
                            format!("this is an empty list, and a `{shown}` is expected"),
                        ));
                    }
                }
                _ => self.unknown_type(
                    span,
                    "the items of `[]` have",
                    "`let names: List<string> = []`",
                ),
            }
            return self.error(span);
        }
        let all: Vec<&'a ast::Expr> = items.iter().collect();
        let (values, item) = self.joined_in(&all, item);
        if item == TypeTable::ERROR {
            return self.error(span);
        }
        let ty = if is_set {
            self.c.ty(Ty::Set(item))
        } else {
            self.c.list(item)
        };
        Expr::new(ExprKind::List(values), ty, span)
    }

    /// Makes one diagnostic of those that say the same about several items, after the first `reported`.
    fn merge_same(&mut self, reported: usize, items: &[ast::Expr]) {
        if self.c.diagnostics.len() < reported + 2 {
            return;
        }
        let new = self.c.diagnostics.split_off(reported);
        let mut merged: Vec<Diagnostic> = Vec::with_capacity(new.len());
        for mut d in new {
            let is_item = items.iter().any(|i| i.span == d.span);
            let same = merged.iter_mut().find(|m| {
                let (a, b) = (m.fixes.first(), d.fixes.first());
                is_item
                    && (m.code, &m.message) == (d.code, &d.message)
                    && items.iter().any(|i| i.span == m.span)
                    && a.map(|f| (f.status, &f.title)) == b.map(|f| (f.status, &f.title))
            });
            match same {
                Some(first) => {
                    let label = "here too".to_owned();
                    first.labels.push(Label {
                        span: d.span,
                        message: label,
                    });
                    first.fixes.truncate(1);
                    if let (Some(fix), Some(more)) = (first.fixes.first_mut(), d.fixes.first_mut())
                    {
                        fix.edits.append(&mut more.edits);
                    }
                }
                None => merged.push(d),
            }
        }
        self.c.diagnostics.append(&mut merged);
    }

    pub(super) fn map(
        &mut self,
        entries: &'a [(ast::Expr, ast::Expr)],
        span: Span,
        want: Want,
    ) -> Expr {
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        self.duplicate_keys(entries);
        self.note_items(entries.iter().map(|(_, value)| value));
        let places = match expected.map(|w| self.c.kind(w).clone()) {
            Some(Ty::Map(k, v)) => Some((k, v)),
            _ => None,
        };
        let known = places.filter(|(k, v)| !self.c.is_open(*k) && !self.c.is_open(*v));
        if let Some((k, v)) = known {
            let mut values = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                let key = self.check(key, k);
                values.push((key, self.check(value, v)));
            }
            let ty = self.c.ty(Ty::Map(k, v));
            return Expr::new(ExprKind::Map(values), ty, span);
        }
        if entries.is_empty() {
            match expected {
                Some(w) if !self.c.is_open(w) => {
                    let shown = self.show(w);
                    if !self.c.has_error(w) {
                        self.report(Diagnostic::error(
                            "type.mismatch",
                            span,
                            format!("this is an empty map, and a `{shown}` is expected"),
                        ));
                    }
                }
                _ => self.unknown_type(
                    span,
                    "the entries of `[:]` have",
                    "`let ages: Map<string, int> = [:]`",
                ),
            }
            return self.error(span);
        }
        // Keys and values each are joined, but evaluated in the order of the entries, which has no influence on types.
        let keys: Vec<&'a ast::Expr> = entries.iter().map(|(k, _)| k).collect();
        let items: Vec<&'a ast::Expr> = entries.iter().map(|(_, v)| v).collect();
        let mut parts = self.parts_begin();
        let (keys, k) = self.joined_parts(&keys, places.map(|(k, _)| k), &mut parts);
        let (items, v) = self.joined_parts(&items, places.map(|(_, v)| v), &mut parts);
        self.parts_end(&parts);
        if k == TypeTable::ERROR || v == TypeTable::ERROR {
            return self.error(span);
        }
        if !self.c.has(k, Structural::Hashable, &self.env) {
            let shown = self.show(k);
            let at = entries[0].0.span;
            let diagnostic = Diagnostic::error(
                "generic.missing",
                at,
                format!("a `{shown}` can't be the key of a map, because it isn't `Hashable`"),
            );
            let part = self.c.culprit(k, Structural::Hashable, &self.env);
            let part = part.unwrap_or(k);
            let how = self.c.with_bound(diagnostic, part, "Hashable", at);
            self.report(how);
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Map(k, v));
        Expr::new(
            ExprKind::Map(keys.into_iter().zip(items).collect()),
            ty,
            span,
        )
    }

    fn duplicate_keys(&mut self, entries: &[(ast::Expr, ast::Expr)]) {
        let mut seen: Map<String, Span> = Map::default();
        for (key, _) in entries {
            let mut written = key;
            while let ast::ExprKind::Raw(inner) = &written.kind {
                written = inner;
            }
            let text = match &written.kind {
                ast::ExprKind::Str(parts) => match &parts[..] {
                    [] => String::from("\""),
                    [ast::StrPart::Text(text)] => format!("\"{text}"),
                    _ => continue,
                },
                ast::ExprKind::Number(n) => match (n.value, n.unit) {
                    (NumberValue::Int(n), unit) => format!("{n}{unit:?}"),
                    (NumberValue::Float(f), unit) => format!("{f}{unit:?}"),
                },
                ast::ExprKind::Bool(b) => b.to_string(),
                ast::ExprKind::Char(c) => format!("'{c}"),
                ast::ExprKind::Implied(name) => format!(".{}", name.name),
                _ => continue,
            };
            if let Some(first) = seen.get(&text).copied() {
                self.report(
                    Diagnostic::warning(
                        "map.duplicate_key",
                        key.span,
                        format!(
                            "the key `{}` is given twice, and only this value counts",
                            self.c.text(key.span)
                        ),
                    )
                    .label(first, "the first time here"),
                );
            } else {
                seen.insert(text, key.span);
            }
        }
    }

    pub(super) fn tuple(&mut self, parts: &'a [ast::Expr], span: Span, want: Want) -> Expr {
        let expected = want.map(|w| {
            let below = self.c.below_optionals(w);
            self.c.underlying(below)
        });
        let wanted = match expected.map(|w| self.c.kind(w).clone()) {
            Some(Ty::Tuple(wanted)) if wanted.len() == parts.len() => Some(wanted),
            _ => None,
        };
        let mut values = Vec::with_capacity(parts.len());
        for (i, part) in parts.iter().enumerate() {
            let want = wanted.as_ref().map(|w| w[i]);
            values.push(match want {
                Some(ty) if !self.c.is_open(ty) => self.check(part, ty),
                other => self.value(part, other),
            });
        }
        let types: Vec<TyId> = values.iter().map(|v| v.ty).collect();
        if types.contains(&TypeTable::ERROR) {
            return self.error(span);
        }
        let ty = self.c.ty(Ty::Tuple(types));
        Expr::new(ExprKind::Tuple(values), ty, span)
    }
}
