//! Finds the addresses that a script imports from, without knowing what the rest of it means.
//!
//! It only has to tell code from texts, comments and regular expressions. The last ones look like divisions, so it depends on what stands in front.

use std::ops::Range;

/// An address in a script.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Import {
    /// Where it stands, with its quotes.
    pub at: Range<usize>,
    /// What it says. One with escapes is left out, because nobody writes them.
    pub name: String,
    /// `import("…")`, which only loads it when the program comes there.
    pub is_late: bool,
}

/// What stands in front of a `/`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Before {
    /// A value ends here, so it divides.
    Value,
    /// A value has to follow, so a regular expression begins.
    Operator,
}

/// A bracket that is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    /// `(` after `if`, `while`, `for` or `with`: a statement follows.
    Head,
    /// `(` and `[`
    Value,
    /// `{` of statements.
    Block,
    /// `{` of a value.
    Object,
    /// `${`, after which the text goes on.
    Text,
}

/// Words after which a value follows.
const OPERATORS: &[&str] = &[
    "return",
    "typeof",
    "case",
    "in",
    "of",
    "delete",
    "void",
    "throw",
    "new",
    "else",
    "do",
    "instanceof",
    "yield",
    "await",
];

/// What a script says about where it runs.
#[derive(Default, Debug)]
pub(super) struct Found {
    /// What it imports.
    pub imports: Vec<Import>,
    /// Whether it says somewhere that it is a module.
    pub is_module: bool,
    /// Where it asks with [`MODE`] whether somebody is looking for mistakes.
    pub modes: Vec<Range<usize>>,
}

/// What every bundler replaces with a text.
pub(super) const MODE: &str = "process.env.NODE_ENV";

/// Reads a script.
pub(super) fn imports(text: &str) -> Found {
    let mut reader = Reader {
        text: text.as_bytes(),
        at: 0,
    };
    let mut found = Vec::new();
    let mut is_module = false;
    let mut modes = Vec::new();
    let mut open = Vec::new();
    let mut before = Before::Operator;
    // The last word, if nothing came after it, and the last sign.
    let (mut word, mut sign) = ("", b';');
    loop {
        reader.space();
        let Some(byte) = reader.peek() else { break };
        let start = reader.at;
        match byte {
            b'"' | b'\'' => {
                reader.string(byte);
                (before, word, sign) = (Before::Value, "", byte);
            }
            b'`' => {
                reader.at += 1;
                if reader.template() {
                    open.push(Open::Text);
                    (before, word, sign) = (Before::Operator, "", b'(');
                } else {
                    (before, word, sign) = (Before::Value, "", byte);
                }
            }
            b'/' if before == Before::Operator && reader.regex() => {
                (before, word, sign) = (Before::Value, "", byte);
            }
            b'(' | b'[' => {
                reader.at += 1;
                let is_head = byte == b'(' && matches!(word, "if" | "while" | "for" | "with");
                open.push(if is_head { Open::Head } else { Open::Value });
                (before, word, sign) = (Before::Operator, "", byte);
            }
            b'{' => {
                reader.at += 1;
                let is_block = matches!(word, "else" | "do" | "try" | "finally")
                    || word.is_empty() && matches!(sign, b')' | b';' | b'{' | b'}' | b'>')
                    || !word.is_empty() && !OPERATORS.contains(&word);
                open.push(if is_block { Open::Block } else { Open::Object });
                (before, word, sign) = (Before::Operator, "", byte);
            }
            b')' | b']' | b'}' => {
                reader.at += 1;
                (before, word, sign) = (Before::Value, "", byte);
                match open.pop() {
                    Some(Open::Head | Open::Block) => before = Before::Operator,
                    Some(Open::Text) if reader.template() => {
                        open.push(Open::Text);
                        before = Before::Operator;
                    }
                    _ => {}
                }
            }
            _ if is_part(byte) => {
                while reader.peek().is_some_and(is_part) {
                    reader.at += 1;
                }
                let now = &text[start..reader.at];
                let is_field = sign == b'.' && word.is_empty();
                (word, sign) = (now, b'a');
                before = Before::Value;
                if is_field {
                    continue;
                }
                if now == "process" && is_mode(&text[start..]) {
                    modes.push(start..start + MODE.len());
                }
                if OPERATORS.contains(&now) {
                    before = Before::Operator;
                }
                let end = reader.at;
                reader.space();
                let next = reader.peek();
                match (now, next) {
                    ("from" | "import", Some(quote @ (b'"' | b'\''))) => {
                        is_module |= now == "import";
                        found.extend(reader.address(text, quote, false));
                        (before, word, sign) = (Before::Value, "", quote);
                        continue;
                    }
                    ("import", Some(b'(')) => {
                        reader.at += 1;
                        reader.space();
                        if let Some(quote @ (b'"' | b'\'')) = reader.peek() {
                            let address = reader.address(text, quote, true);
                            reader.space();
                            // `import("./" + name)` can be anything.
                            let is_whole = matches!(reader.peek(), Some(b')' | b','));
                            found.extend(address.filter(|_| is_whole));
                        }
                    }
                    // `{ import: 1 }`, and values of this name.
                    ("import" | "export", Some(b':' | b',' | b'=') | None) => {}
                    ("import", _) => is_module = true,
                    ("export", _) => is_module |= open.is_empty(),
                    _ => {}
                }
                reader.at = end;
            }
            _ => {
                reader.at += 1;
                while reader.at < text.len() && !text.is_char_boundary(reader.at) {
                    reader.at += 1;
                }
                // `a++ / 2`
                let is_after = matches!(byte, b'+' | b'-') && sign == byte && word.is_empty();
                before = if is_after {
                    Before::Value
                } else {
                    Before::Operator
                };
                (word, sign) = ("", byte);
            }
        }
    }
    Found {
        imports: found,
        is_module,
        modes,
    }
}

/// Whether a text begins with [`MODE`] as a value, and not as the place for one.
fn is_mode(text: &str) -> bool {
    let Some(rest) = text.strip_prefix(MODE) else {
        return false;
    };
    let is_longer = rest.bytes().next().is_some_and(is_part);
    let rest = rest.trim_start();
    !is_longer && (!rest.starts_with('=') || rest.starts_with("=="))
}

fn is_part(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$' | b'#') || byte >= 0x80
}

struct Reader<'t> {
    text: &'t [u8],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    /// Goes behind space and comments.
    fn space(&mut self) {
        loop {
            match self.text.get(self.at..) {
                Some([b'/', b'/', ..]) | Some([b'#', b'!', ..]) => {
                    while self.peek().is_some_and(|b| b != b'\n') {
                        self.at += 1;
                    }
                }
                Some([b'/', b'*', rest @ ..]) => {
                    let end = rest.windows(2).position(|pair| pair == b"*/");
                    self.at = end.map_or(self.text.len(), |end| self.at + 2 + end + 2);
                }
                Some([byte, ..]) if byte.is_ascii_whitespace() => self.at += 1,
                _ => return,
            }
        }
    }

    /// Goes behind a text in quotes.
    fn string(&mut self, quote: u8) {
        self.at += 1;
        while let Some(byte) = self.peek() {
            self.at += if byte == b'\\' { 2 } else { 1 };
            if byte == quote || byte == b'\n' {
                return;
            }
        }
    }

    /// Goes behind the end of a template, or behind its next `${`. Says whether it was that.
    fn template(&mut self) -> bool {
        while let Some(byte) = self.peek() {
            match byte {
                b'\\' => self.at += 1,
                b'`' => {
                    self.at += 1;
                    return false;
                }
                b'$' if self.text.get(self.at + 1) == Some(&b'{') => {
                    self.at += 2;
                    return true;
                }
                _ => {}
            }
            self.at += 1;
        }
        false
    }

    /// Goes behind a regular expression. If it has no end in its line, it was none.
    fn regex(&mut self) -> bool {
        let mut at = self.at + 1;
        let mut is_class = false;
        while let Some(byte) = self.text.get(at) {
            match byte {
                b'\n' => return false,
                b'\\' => at += 1,
                b'[' => is_class = true,
                b']' => is_class = false,
                b'/' if !is_class => {
                    self.at = at + 1;
                    return true;
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    fn address(&mut self, text: &str, quote: u8, is_late: bool) -> Option<Import> {
        let start = self.at;
        self.string(quote);
        let at = start..self.at.min(text.len());
        let name = text.get(at.start + 1..at.end.checked_sub(1)?)?;
        (!name.contains(['\\', '\n'])).then(|| Import {
            name: name.to_owned(),
            at,
            is_late,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::imports;

    fn names(text: &str) -> Vec<String> {
        let found = imports(text).imports;
        for import in &found {
            assert_eq!(
                text[import.at.clone()][1..import.name.len() + 1],
                import.name
            );
        }
        let name = |import: super::Import| match import.is_late {
            true => format!("late {}", import.name),
            false => import.name,
        };
        found.into_iter().map(name).collect()
    }

    #[test]
    fn all_forms() {
        let text = "import a from 'a';import{b as c}from\"b\";import*as d from './d.js'\nimport 'e'\nimport f, { g } from /* here */ 'f'\nexport * from 'h';export{i}from'i';const j = await import('j'), k = import(`./${j}`), l = import('./' + j);import m from 'm' with { type: 'json' };import.meta.url";
        assert_eq!(
            names(text),
            ["a", "b", "./d.js", "e", "f", "h", "i", "late j", "m"]
        );
    }

    #[test]
    fn questions_for_the_mode() {
        let text = "if (process.env.NODE_ENV !== 'production') a(\"process.env.NODE_ENV\", `${process.env.NODE_ENV}`); \
                    process.env.NODE_ENV = 1; o.process.env.NODE_ENV; process.env.NODE_ENVY; // process.env.NODE_ENV";
        let found = imports(text).modes;
        let at: Vec<usize> = found.iter().map(|at| at.start).collect();
        let first = text.find("process").expect("one");
        assert_eq!(at, [first, text.find("${").expect("one") + 2]);
        assert!(found.into_iter().all(|at| &text[at] == super::MODE));
    }

    #[test]
    fn what_only_looks_like_one() {
        let text = "// import 'a'\n/* from 'b' */ x = \"import 'c'\"; y = `from 'd' ${`${1}` + import('real')} from 'e'`; o.import('f'); o = { import: 'g' }; Array.from('h')";
        assert_eq!(names(text), ["late real"]);
    }

    #[test]
    fn divisions_and_regular_expressions() {
        for text in [
            "a = b / c; import 'x'; d = 1 / 2",
            "a = /'/; import 'x'",
            "if (a) /'/.test(b); import 'x'",
            "a = (b) / 2; c = \"'\"; import 'x'; 1 / 1",
            "a++ / 2; import 'x'; b = 1 / 2",
            "return /[/'\"]/g; import 'x'",
            "function f() {} /'/.test(a); import 'x'",
            "a = {} / 1; import 'x'; b = 2 / 1",
            "x => { } \n/`/.test(a); import 'x'",
            "a = b[0] / 2 + '/'; import 'x'",
        ] {
            assert_eq!(names(text), ["x"], "{text}");
        }
    }

    #[test]
    fn what_is_a_module() {
        for text in [
            "export const a = 1",
            "import 'a'",
            "export{a}",
            "x = import.meta.url",
            "a();export default 1",
        ] {
            assert!(imports(text).is_module, "{text}");
        }
        for text in [
            "module.exports = 1",
            "import('a')",
            "a.export = 1",
            "a = { export: 1 }",
            "'export {}'",
        ] {
            assert!(!imports(text).is_module, "{text}");
        }
    }

    #[test]
    fn nothing_is_too_broken() {
        for text in [
            "'", "`", "`${", "/", "/*", "import(", "import '", "from '", "}", ")", "\\", "ä/ö",
            "a\\",
        ] {
            imports(text);
        }
    }
}
