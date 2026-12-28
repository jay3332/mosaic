//! Formatting, as few and small changes, so that cursors stay where they are.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Edit, Span};
use mosaic_syntax::format::{format, format_range};
use mosaic_syntax::token::TokenKind;
use mosaic_tools::files::{line_break, with_breaks};

use crate::closed::closed;
use crate::protocol::{Reply, exact_edit};
use crate::question::Question;

/// Texts that differ in more lines than this are replaced as a whole, which takes less time than looking for the
/// shortest way.
const MOST_DIFFERENT: usize = 2000;

/// Answers `textDocument/formatting`. What can't be parsed stays as it is: its mistakes are shown already, and an error for
/// every time that somebody saves would only disturb.
pub fn whole(question: &Question) -> Reply {
    match format(question.text()) {
        Ok(new) => {
            let new = with_breaks(&new, line_break(question.text()));
            Ok(edits(question, &new))
        }
        Err(_) => Ok(Json::Null),
    }
}

/// Answers `textDocument/rangeFormatting`.
pub fn range(question: &Question) -> Reply {
    let span = question.span()?;
    match part(question.text(), span) {
        Ok(Some(edit)) => Ok(edits(question, &applied(question.text(), &edit))),
        Ok(None) => Ok(Json::Arr(Vec::new())),
        Err(_) => Ok(Json::Null),
    }
}

/// The change that makes the items tidy that a place touches, with the line breaks of the file.
pub fn part(text: &str, place: Span) -> Result<Option<Edit>, Vec<Diagnostic>> {
    let edit = format_range(text, place.start..place.end)?;
    let edit = edit.map(|edit| Edit {
        text: with_breaks(&edit.text, line_break(text)),
        ..edit
    });
    // The formatter changes the breaks of Windows, which may have been all.
    Ok(edit.filter(|edit| applied(text, edit) != text))
}

/// The text after a change.
pub fn applied(text: &str, edit: &Edit) -> String {
    let (start, end) = (edit.span.start as usize, edit.span.end as usize);
    format!("{}{}{}", &text[..start], edit.text, &text[end..])
}

/// Answers `textDocument/onTypeFormatting`: a block that was just closed.
pub fn on_type(question: &Question) -> Reply {
    let offset = question.offset()?;
    let mut tokens = question.parsed().tokens.iter();
    let closing = tokens.find(|t| t.span.end == offset && t.kind == TokenKind::RBrace);
    let Some(closing) = closing.map(|token| token.span) else {
        return Ok(Json::Null);
    };
    let Some(new) = closed(question.text(), question.parsed(), closing) else {
        return Ok(Json::Null);
    };
    // Without the `}` and what is behind it, which stay. A change of the lines around it would move the cursor.
    let (before, rest) = question.text().split_at(closing.start as usize);
    let new = &new[..new.len() - rest.len()];
    Ok(edits_of(question, before, new))
}

/// The changes that turn the document into a text.
pub fn edits(question: &Question, new: &str) -> Json {
    edits_of(question, question.text(), new)
}

/// The changes that turn the beginning of the document into a text.
fn edits_of(question: &Question, old: &str, new: &str) -> Json {
    let changes = changes(old, new).into_iter();
    let changes = changes.map(|(start, end, text)| {
        let span = Span::new(question.file(), start as u32, end as u32);
        exact_edit(question.source(), span, &text)
    });
    Json::Arr(changes.collect())
}

/// The lines that differ, each as a place in the old text with what comes there. Within a single line that differs
/// only the part that does.
fn changes(old: &str, new: &str) -> Vec<(usize, usize, String)> {
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let mut out = Vec::new();
    let mut offset = 0;
    let (mut i, mut j) = (0, 0);
    let mut change = |from: usize, old: &[&str], new: &[&str]| {
        let (old, new) = (old.concat(), new.concat());
        let (start, end) = crate::documents::difference(&old, &new);
        if old != new {
            let text = new[start..new.len() - end].to_owned();
            out.push((from + start, from + old.len() - end, text));
        }
    };
    for (x, y) in same_lines(&a, &b).into_iter().chain([(a.len(), b.len())]) {
        // Lines that stand for each other are changed one by one.
        if x - i == y - j {
            for (old, new) in a[i..x].iter().zip(&b[j..y]) {
                change(offset, &[old], &[new]);
                offset += old.len();
            }
        } else {
            change(offset, &a[i..x], &b[j..y]);
            offset += a[i..x].iter().map(|line| line.len()).sum::<usize>();
        }
        offset += a.get(x).map_or(0, |line| line.len());
        (i, j) = (x + 1, y + 1);
    }
    out
}

/// Pairs of lines that stay, as many as possible, by Myers' algorithm.
fn same_lines(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - start;
    let ends = a.iter().rev().zip(b.iter().rev());
    let end = ends.take(most).take_while(|(x, y)| x == y).count();
    let mut out: Vec<(usize, usize)> = (0..start).map(|i| (i, i)).collect();
    let (middle_a, middle_b) = (&a[start..a.len() - end], &b[start..b.len() - end]);
    let middle = shortest(middle_a, middle_b);
    out.extend(middle.into_iter().map(|(x, y)| (x + start, y + start)));
    out.extend((0..end).rev().map(|i| (a.len() - 1 - i, b.len() - 1 - i)));
    out
}

fn shortest(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        return Vec::new();
    }
    let most = (a.len() + b.len()).min(MOST_DIFFERENT) as isize;
    let at = |k: isize| (k + most + 1) as usize;
    let mut far = vec![0isize; 2 * most as usize + 3];
    let mut steps: Vec<Vec<isize>> = Vec::new();
    for d in 0..=most {
        steps.push(far[at(-d - 1)..=at(d + 1)].to_vec());
        let mut k = -d;
        while k <= d {
            let is_down = k == -d || (k != d && far[at(k - 1)] < far[at(k + 1)]);
            let mut x = if is_down {
                far[at(k + 1)]
            } else {
                far[at(k - 1)] + 1
            };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            far[at(k)] = x;
            if x >= n && x - k >= m {
                return back(&steps, n, m);
            }
            k += 2;
        }
    }
    Vec::new()
}

/// Goes the way back through what was reached with each number of changes.
fn back(steps: &[Vec<isize>], n: isize, m: isize) -> Vec<(usize, usize)> {
    let (mut x, mut y) = (n, m);
    let mut out = Vec::new();
    for (d, far) in steps.iter().enumerate().rev() {
        let d = d as isize;
        let at = |k: isize| far[(k + d + 1) as usize];
        let k = x - y;
        let is_down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let before = if is_down { k + 1 } else { k - 1 };
        let (from_x, from_y) = match d {
            0 => (0, 0),
            _ => (at(before), at(before) - before),
        };
        while x > from_x && y > from_y {
            (x, y) = (x - 1, y - 1);
            out.push((x as usize, y as usize));
        }
        (x, y) = (from_x, from_y);
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::changes;

    fn apply(old: &str, changes: &[(usize, usize, String)]) -> String {
        let mut out = String::new();
        let mut at = 0;
        for (start, end, text) in changes {
            assert!(at <= *start && start <= end, "{changes:?}");
            out.push_str(&old[at..*start]);
            out.push_str(text);
            at = *end;
        }
        out + &old[at..]
    }

    #[test]
    fn small_changes() {
        let old = "a\n  b( 1)\nc\n\n\n\nd\n";
        let new = "a\nb(1)\nc\n\nd\n";
        let found = changes(old, new);
        assert_eq!(apply(old, &found), new);
        let wanted = [(2, 7, "b(".to_owned()), (12, 14, String::new())];
        assert_eq!(found, wanted);
    }

    #[test]
    fn any_change() {
        // A small generator, because the same texts have to come up every time.
        let mut seed = 7u64;
        let mut random = |n: u64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) % n
        };
        for _ in 0..2000 {
            let mut text = |n: u64| -> String {
                let lines = random(n);
                let mut all: String = (0..lines)
                    .map(|_| ["a\n", "b\n", "ä b\n", "\n", "  a\n"][random(5) as usize])
                    .collect();
                if random(3) == 0 {
                    all.push('x');
                }
                all
            };
            let (old, new) = (text(12), text(12));
            assert_eq!(apply(&old, &changes(&old, &new)), new, "{old:?} {new:?}");
        }
    }
}
