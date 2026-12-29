//! A `Body` of `http` where a text or bytes belong, and the other way: `answer.body` for `answer.text`, and a text for `.text(…)`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};

use super::Body;
use crate::checker::Checker;

/// How a program gets at what it wants from `answer.body`.
pub(super) struct Instead {
    status: FixStatus,
    at: Span,
    new: String,
}

impl Instead {
    pub(super) fn say(self, diagnostic: Diagnostic) -> Diagnostic {
        let title = format!("use `{}`", self.new);
        diagnostic.fix(self.status, title, self.at, self.new)
    }
}

impl Checker<'_> {
    /// Whether this is the `Body` of requests and answers.
    pub fn is_sent(&self, ty: TyId) -> bool {
        let body = self.lang.enums.get(&Symbol::new("Body"));
        body.is_some_and(|id| matches!(self.kind(ty), Ty::Enum(of, _) if of == id))
    }

    /// The word `body` at the end of `answer.body`, whose other members have the text and the bytes.
    pub fn sent_word(&self, span: Span) -> Option<Span> {
        self.text(span).strip_suffix(".body")?;
        Some(Span::new(span.file, span.end - 4, span.end))
    }
}

impl Body<'_, '_> {
    /// What was meant by a value at a place of another type, if one of both is a `Body`.
    pub(super) fn sent_instead(&self, from: TyId, to: TyId, span: Span) -> Option<Instead> {
        let (is_optional, from) = (
            from != self.c.below_optionals(from),
            self.c.below_optionals(from),
        );
        let to = self.c.below_optionals(to);
        let member = match self.c.kind(to) {
            Ty::Str => "text",
            Ty::List(item) if *item == TypeTable::UINT8 => "bytes",
            _ => "",
        };
        if self.c.is_sent(from) && !member.is_empty() {
            let status = match is_optional {
                true => FixStatus::Likely,
                false => FixStatus::Certain,
            };
            return Some(Instead {
                status,
                at: self.c.sent_word(span)?,
                new: member.into(),
            });
        }
        if !self.c.is_sent(to) || *self.c.kind(self.c.underlying(from)) != Ty::Str {
            return None;
        }
        // `answer?.body ?? ""` is about the text of the answer.
        let before = &self.c.project.sources.file(span.file).text[..span.start as usize];
        if let Some(before) = before.trim_end().strip_suffix("??").map(str::trim_end)
            && before.ends_with(".body")
        {
            let end = before.len() as u32;
            return Some(Instead {
                status: FixStatus::Likely,
                at: Span::new(span.file, end - 4, end),
                new: "text".into(),
            });
        }
        let text = self.c.text(span);
        let value = text.strip_prefix("json.encode(");
        let value = value.and_then(|rest| rest.strip_suffix(')'));
        let new = match value.filter(|value| is_one_value(value)) {
            Some(value) => format!(".json({value})"),
            None => format!(".text({text})"),
        };
        Some(Instead {
            status: FixStatus::Likely,
            at: span,
            new,
        })
    }
}

/// Whether what stands in the parentheses of a call is one argument: nothing ends that didn't begin there, and a `,` stands in brackets. One in a
/// text counts as well, so the answer can only be too careful.
fn is_one_value(text: &str) -> bool {
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return false,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return false,
            _ => {}
        }
    }
    depth == 0
}

#[cfg(test)]
mod tests {
    use super::is_one_value;

    #[test]
    fn one_value() {
        for text in ["order", "Order(id, count: 1)", "[\"a\": (1, 2)]", "{ x }"] {
            assert!(is_one_value(text), "{text}");
        }
        for text in ["order, names: .camel", "a) + f(b", "\",\"", "(a"] {
            assert!(!is_one_value(text), "{text}");
        }
    }
}
