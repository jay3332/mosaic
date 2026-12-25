//! Variables that nothing reads. Some are only found once everything around them is written, such as the value of an `if` that isn't used. C
//! compilers warn about them, so the function says that it knows.

use crate::maps::HashMap;
use std::borrow::Cow;

/// A variable that a line declares.
struct Declared<'a> {
    name: &'a str,
    /// Behind its line.
    at: usize,
    space: &'a str,
    has_value: bool,
}

/// Adds `(void)x;` behind each variable of a function that is never read, or `(void)&x;` if it has no value yet, which
/// nothing may read. No two have the same name.
pub(super) fn unread(text: &str) -> Cow<'_, str> {
    let mut declared: Vec<Declared> = Vec::new();
    let mut at = 0;
    // The last declaration goes on.
    let mut open = false;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let is_end = line.ends_with(";\n");
        if open {
            if let Some(last) = declared.last_mut() {
                last.at = at;
            }
            open = !is_end;
        } else if let Some(name) = declares(line.trim_start()) {
            declared.push(Declared {
                name,
                at,
                space: &line[..line.len() - line.trim_start().len()],
                has_value: line.contains('='),
            });
            open = !is_end;
        }
    }
    if declared.is_empty() {
        return text.into();
    }
    let mut names = Names::default();
    declared.iter().for_each(|d| names.add(d.name));
    for line in text.lines() {
        reads(line, &mut names);
    }
    declared.retain(|d| !names.is_read[d.name]);
    if declared.is_empty() {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 32 * declared.len());
    let mut from = 0;
    for of in declared {
        let sign = if of.has_value { "" } else { "&" };
        out.push_str(&text[from..of.at]);
        out.push_str(&format!("{}(void){sign}{};\n", of.space, of.name));
        from = of.at;
    }
    out.push_str(&text[from..]);
    out.into()
}

/// Names of variables, and whether something reads them.
#[derive(Default)]
struct Names<'a> {
    is_read: HashMap<&'a str, bool>,
    /// Says for most other words that they aren't here, without asking the map: a bit for each last letter.
    ends: u128,
}

impl<'a> Names<'a> {
    fn add(&mut self, name: &'a str) {
        self.is_read.insert(name, false);
        self.ends |= Self::end(name.as_bytes());
    }

    fn end(name: &[u8]) -> u128 {
        name.last().map_or(0, |last| 1 << (last & 127))
    }

    /// The mark of a name that nobody has read yet.
    fn unread(&mut self, word: &str) -> Option<&mut bool> {
        if self.ends & Self::end(word.as_bytes()) == 0 {
            return None;
        }
        self.is_read.get_mut(word).filter(|is_read| !**is_read)
    }
}

/// Takes the empty statement away from `case 1:;` where one that isn't a declaration follows.
pub(super) fn labels(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let is_label = line.ends_with(":;\n") && line.trim_start().starts_with("case ");
        let is_statement = |next: &&str| {
            let next = next.trim_start();
            let word = next.bytes().take_while(|b| is_word(*b)).count();
            next.starts_with("f->")
                || next.starts_with("return ")
                || next.starts_with("if (")
                || next.starts_with("mos_") && next[word..].starts_with('(')
        };
        if is_label && lines.peek().is_some_and(is_statement) {
            out.push_str(&line[..line.len() - 2]);
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

const fn is_word(b: u8) -> bool {
    WORD[b as usize]
}

const WORD: [bool; 256] = {
    let mut table = [false; 256];
    let mut b = 0;
    while b < 128 {
        table[b] = (b as u8).is_ascii_alphanumeric() || b as u8 == b'_';
        b += 1;
    }
    table
};

/// The name that a line without its indentation declares: `t` of `const T *t = …`, `T t;` and `static MOS_LIST_LITERAL(t, …`.
fn declares(line: &str) -> Option<&str> {
    if let Some(rest) = line.strip_prefix("static MOS_") {
        return rest.split_once('(')?.1.split(',').next();
    }
    let head = line
        .split_once(" = ")
        .map_or_else(|| line.trim_end().strip_suffix(';'), |(head, _)| Some(head))?;
    if !head.bytes().all(|b| is_word(b) || b == b' ' || b == b'*') {
        return None;
    }
    let start = head.rfind([' ', '*'])? + 1;
    let first = head.split(' ').next()?;
    (start < head.len() && !matches!(first, "return" | "goto" | "case" | "else"))
        .then(|| &head[start..])
}

/// Marks each of these names that is in a line for its value. It may be a name of something else there.
fn reads(line: &str, names: &mut Names) {
    let bytes = line.as_bytes();
    let (mut i, mut depth) = (0, 0u32);
    if line.trim_start().starts_with("static MOS_") {
        // `static MOS_LIST_LITERAL(t, …` only gives the name.
        (i, depth) = (line.find(',').unwrap_or(line.len()), 1);
    }
    while i < bytes.len() {
        match bytes[i] {
            quote @ (b'"' | b'\'') => {
                i += 1;
                while i < bytes.len() && bytes[i] != quote {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            b if is_word(b) => {
                let start = i;
                while i < bytes.len() && is_word(bytes[i]) {
                    i += 1;
                }
                let Some(is_read) = names.unread(&line[start..i]) else {
                    continue;
                };
                let is_member = start > 0
                    && (bytes[start - 1] == b'.'
                        || (start > 1 && &bytes[start - 2..start] == b"->"));
                let is_pointed_to = start > 0
                    && bytes[start - 1] == b'*'
                    && line[..start - 1].trim_end().bytes().all(|b| !is_word(b));
                let rest = &line[i..];
                let is_written = depth == 0
                    && !is_pointed_to
                    && [
                        " = ", " += ", " -= ", " *= ", " |= ", " &= ", " ^= ", "++;", "--;",
                    ]
                    .iter()
                    .any(|op| rest.starts_with(op));
                let is_declared =
                    rest == ";" && !line.contains(" = ") && declares(line.trim_start()).is_some();
                *is_read = !is_member && !is_written && !is_declared;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_nothing_reads_is_marked() {
        let text = "  int32_t a = f(b);\n  int32_t c;\n  c = 2;\n  const T *t1 = &x->a;\n  if (y) {\n    T d = {\n      \"a c\", 1,\n    };\n  }\n  static MOS_LIST_LITERAL(t3, int32_t, 1) = MOS_ITEMS(1, 'c');\n  c += 1;\n";
        let made = unread(text);
        assert!(made.contains("  int32_t a = f(b);\n  (void)a;\n  int32_t c;\n  (void)&c;\n  c = 2;\n  const T *t1 = &x->a;\n  (void)t1;\n"), "{made}");
        assert!(
            made.contains("    };\n    (void)d;\n") && made.contains("'c');\n  (void)t3;\n"),
            "{made}"
        );
    }

    #[test]
    fn labels_stand_in_front_of_statements() {
        let text =
            "case 0:;\n  mos_wait_start(task, 1);\n case 1:;\n  T a = 1;\ncase 2:;\n  f->a = 1;\n";
        assert_eq!(
            labels(text),
            "case 0:\n  mos_wait_start(task, 1);\n case 1:;\n  T a = 1;\ncase 2:\n  f->a = 1;\n"
        );
    }

    #[test]
    fn what_is_read_is_left_alone() {
        for text in [
            "  T *a = f();\n  *a = 1;\n",
            "  T a;\n  g(&a);\n",
            "  T a = 1;\n  return a;\n",
            "  T a = 1;\n  if (a == 1) b = 2;\n",
            "  T a = 1;\n  b = a;\n",
            "  T a = 1;\n  b = 1 + a;\n",
            "  T a = 1;\n  a->x = 1;\n",
            "  T a;\n  for (a = 1; a < 2; a++) {}\n",
            "  return x;\n",
        ] {
            assert_eq!(unread(text), text);
        }
    }
}
