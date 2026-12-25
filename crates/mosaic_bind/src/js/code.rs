//! What the code of a package exports, as far as that can be read there. Declarations can say more than there is.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::path::PathBuf;

use super::package::{Place, inside, join, read};

/// How many files are read for `export * from "…"`. Beyond that nothing is known.
const MOST: usize = 2_000;

/// How many files in a row can only name another one.
const DEEPEST: usize = 8;

/// The file that a page loads.
pub(super) struct Code {
    /// Whether it has `import` and `export`.
    pub is_module: bool,
    text: String,
    /// What it exports, if it is a module and nothing comes from other packages.
    names: Option<HashSet<String>>,
    /// Where `exports` stands in it, if it is no module.
    exports: Vec<usize>,
    /// The names in `, name =`, once somebody asks.
    set_names: OnceCell<HashSet<String>>,
}

/// Where something is that the declarations export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Found {
    /// `import { name }` gives it.
    Itself,
    /// Only the default export has it.
    InDefault,
    /// Only the declarations have it.
    Nowhere,
}

impl Code {
    /// Reads it.
    pub fn new(place: &Place) -> Option<Code> {
        let (place, text) = &behind(place)?;
        // The field `module` is for files that have them, whatever `type` says.
        let has_export = || {
            let mut lines = text.lines().map(str::trim_start);
            lines.any(|line| {
                [
                    "export ", "export{", "export*", "import ", "import{", "import\"",
                ]
                .iter()
                .any(|it| line.starts_with(it))
            }) || text.contains(";export{")
                || text.contains(";export default")
                || text.contains("}export{")
        };
        let is_module = place.is_module() || has_export();
        let names = is_module.then(|| all_names(place, text)).flatten();
        let exports = match is_module {
            true => Vec::new(),
            false => places(text),
        };
        Some(Code {
            is_module,
            text: text.clone(),
            names,
            exports,
            set_names: OnceCell::new(),
        })
    }

    /// Whether the default export is a field `default` of what older code gives. Some tools take it off, and others don't.
    pub fn has_old_default(&self) -> bool {
        !self.is_module
            && self.text.contains("__esModule")
            && (self.text.contains("exports.default") || self.text.contains("exports[\"default\"]"))
    }

    /// Where a name is. `has_default` says whether the declarations have a default export of their own.
    fn find(&self, name: &str, has_default: bool) -> Found {
        if !self.is_module {
            // Whoever loads a file with `module.exports` only sees the names that can be read there without running it.
            // All of them are in the default export.
            return if says_export(&self.text, &self.exports, name) {
                Found::Itself
            } else if says_all(&self.text, &self.exports) {
                Found::Nowhere
            } else if self.text.contains("__esModule") {
                Found::Itself
            } else {
                Found::InDefault
            };
        }
        match &self.names {
            None => Found::Itself,
            Some(names) if names.contains(name) => Found::Itself,
            // In case that `declared` has lost its way.
            Some(_)
                if self
                    .set_names
                    .get_or_init(|| set_names(&self.text))
                    .contains(name) =>
            {
                Found::Itself
            }
            Some(names) if !has_default && names.contains("default") => Found::InDefault,
            Some(_) => Found::Nowhere,
        }
    }
}

/// Where a name is in all of the files, of which a page and a server can load different ones.
pub(super) fn find(all: &[Code], name: &str, has_default: bool) -> Found {
    let found: Vec<Found> = all
        .iter()
        .map(|code| code.find(name, has_default))
        .collect();
    // Older code has everything in its default export, whatever else is seen there.
    let is_in_default = |(code, found): (&Code, &Found)| {
        *found == Found::InDefault || !code.is_module && !code.has_old_default()
    };
    if found.is_empty() {
        Found::Itself
    } else if found.iter().all(|it| *it == Found::Nowhere) {
        Found::Nowhere
    } else if !found.contains(&Found::Itself)
        || found.contains(&Found::InDefault) && all.iter().zip(&found).all(is_in_default)
    {
        Found::InDefault
    } else {
        Found::Itself
    }
}

/// Whether one of the files surely has a name itself. What only the declarations say isn't enough.
pub(super) fn is_sure(all: &[Code], name: &str) -> bool {
    all.iter().any(|code| match &code.names {
        Some(names) => names.contains(name),
        None => !code.is_module && says_export(&code.text, &code.exports, name),
    })
}

/// The file with the code, and its text. Many packages begin with one that only says `module.exports = require("./x.js")`,
/// or that twice, for development and for production.
fn behind(place: &Place) -> Option<(Place, String)> {
    let mut place = place.clone();
    let mut text = read(&place.path)?;
    for _ in 0..DEEPEST {
        let next = repeated(&text).and_then(|from| {
            let next = near(&place, from)?;
            let text = read(&next.path)?;
            Some((next, text))
        });
        match next {
            Some(next) => (place, text) = next,
            None => break,
        }
    }
    Some((place, text))
}

/// The last file that code gives in place of itself, if it does nothing else with `exports`.
fn repeated(text: &str) -> Option<&str> {
    let mut last = None;
    for at in places(text) {
        let rest = text[at + "exports".len()..].trim_start();
        let rest = rest.strip_prefix('=')?.trim_start();
        let rest = rest.strip_prefix("require(")?.trim_start();
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let (from, _) = rest[1..].split_once(quote)?;
        if !text[..at].ends_with("module.") || !from.starts_with('.') {
            return None;
        }
        last = Some(from);
    }
    last
}

/// The file that `"./other"` means in a file.
fn near(at: &Place, from: &str) -> Option<Place> {
    let folder = at.path.parent()?.strip_prefix(&at.root).ok()?;
    let path = from
        .starts_with('.')
        .then(|| join(folder.to_str()?, from))??;
    ["", ".js", ".mjs", "/index.js"]
        .iter()
        .find_map(|end| inside(&at.root, &format!("{path}{end}")))
}

/// What a module and those that it repeats export. `None` if that can't be known.
fn all_names(place: &Place, text: &str) -> Option<HashSet<String>> {
    let mut names = HashSet::new();
    let mut seen: HashSet<PathBuf> = [place.path.clone()].into();
    let mut todo = own_names(text, &mut names)
        .into_iter()
        .map(|from| (place.clone(), from))
        .collect::<Vec<_>>();
    while let Some((at, from)) = todo.pop() {
        let next = near(&at, &from)?;
        if !seen.insert(next.path.clone()) {
            continue;
        }
        if seen.len() > MOST {
            return None;
        }
        let mut others = HashSet::new();
        let more = own_names(&read(&next.path)?, &mut others);
        if others.is_empty() && more.is_empty() {
            // Older code, or something that isn't seen.
            return None;
        }
        others.remove("default");
        names.extend(others);
        todo.extend(more.into_iter().map(|from| (next.clone(), from)));
    }
    Some(names)
}

fn is_part(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

/// Leaves out spaces and comments.
fn trimmed(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        let end = if text.starts_with("/*") {
            text.find("*/").map(|at| at + 2)
        } else if text.starts_with("//") {
            text.find('\n')
        } else {
            return text;
        };
        text = end.map_or("", |end| &text[end..]);
    }
}

/// Takes a word off, or a text in quotes.
fn word<'t>(text: &mut &'t str) -> &'t str {
    let rest = trimmed(text);
    if let Some(quote @ ('"' | '\'')) = rest.chars().next() {
        let inner = &rest[1..];
        let end = inner.find(quote).unwrap_or(inner.len());
        *text = inner.get(end + 1..).unwrap_or("");
        return &inner[..end];
    }
    let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
    *text = &rest[end..];
    &rest[..end]
}

/// Adds the names that a text exports itself, and gives what it exports all of. Comments can only add too much.
fn own_names(text: &str, names: &mut HashSet<String>) -> Vec<String> {
    let mut others = Vec::new();
    for (at, _) in text.match_indices("export") {
        let is_inner = |c: char| is_part(c) || matches!(c, '.' | '-' | '"' | '\'' | '`' | '/');
        if text[..at].ends_with(is_inner) {
            continue;
        }
        let rest = &text[at + "export".len()..];
        if !rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '{' | '*' | '/')) {
            continue;
        }
        let mut rest = trimmed(rest);
        if let Some(list) = rest.strip_prefix('{') {
            listed(list, names);
        } else if let Some(after) = rest.strip_prefix('*') {
            rest = after;
            if word(&mut rest) == "as" {
                names.insert(word(&mut rest).to_owned());
            } else {
                others.push(word(&mut rest).to_owned());
            }
        } else {
            match word(&mut rest) {
                // `export default ${name}` is code that is written in a text.
                "default" if !rest.trim_start().starts_with("${") => {
                    names.insert("default".into());
                }
                "const" | "let" | "var" => declared(rest, names),
                "async" => {
                    word(&mut rest);
                    names.insert(word(&mut rest).to_owned());
                }
                "function" => {
                    rest = trimmed(rest).trim_start_matches('*');
                    names.insert(word(&mut rest).to_owned());
                }
                "class" => _ = names.insert(word(&mut rest).to_owned()),
                _ => {}
            }
        }
    }
    others
}

/// `a, b as c, default as d }`
fn listed(mut text: &str, names: &mut HashSet<String>) {
    loop {
        let mut name = word(&mut text);
        let mut next = text;
        if word(&mut next) == "as" {
            name = word(&mut next);
            text = next;
        }
        if name.is_empty() {
            return;
        }
        names.insert(name.to_owned());
        match trimmed(text).strip_prefix(',') {
            Some(rest) => text = rest,
            None => return,
        }
    }
}

/// `a = f(b, c), d = 1;` or `{ a, b: c } = d;`
fn declared(text: &str, names: &mut HashSet<String>) {
    let mut rest = trimmed(text);
    if rest.starts_with(['{', '[']) {
        let end = rest.find('=').unwrap_or(rest.len());
        names.extend(
            rest[..end]
                .split(|c| !is_part(c))
                .filter(|it| !it.is_empty())
                .map(str::to_owned),
        );
        return;
    }
    names.insert(word(&mut rest).to_owned());
    let mut depth = 0usize;
    let mut quote = None;
    let mut is_next = false;
    let mut chars = rest.char_indices();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => _ = chars.next(),
            (Some(open), _) => quote = quote.filter(|_| c != open),
            (None, '"' | '\'' | '`') => quote = Some(c),
            (None, '(' | '[' | '{') => depth += 1,
            (None, ')' | ']' | '}') => depth = depth.saturating_sub(1),
            (None, ';') if depth == 0 => return,
            (None, ',') if depth == 0 => is_next = true,
            _ if is_next && is_part(c) => {
                is_next = false;
                names.insert(word(&mut &rest[at..]).to_owned());
            }
            _ => {}
        }
    }
}

/// All names in `, name =`.
fn set_names(text: &str) -> HashSet<String> {
    let names = text.match_indices(',').filter_map(|(at, _)| {
        let mut rest = text[at + 1..].trim_start();
        let name = word(&mut rest);
        let is_set = rest
            .trim_start()
            .strip_prefix('=')
            .is_some_and(|rest| !rest.starts_with(['=', '>']));
        (is_set && !name.is_empty()).then(|| name.to_owned())
    });
    names.collect()
}

/// Where the word `exports` stands.
fn places(text: &str) -> Vec<usize> {
    let all = text.match_indices("exports").map(|(at, _)| at);
    all.filter(|at| !text[..*at].ends_with(is_part)).collect()
}

/// Whether code without `export` says that it exports a name, in one of the ways that Node and other tools look for:
/// `exports.name =`, `exports["name"] =`, `defineProperty(exports, "name"`, and `module.exports = { name, other: value }`.
fn says_export(text: &str, exports: &[usize], name: &str) -> bool {
    let is_set = |rest: &str| {
        let rest = rest.trim_start();
        rest.starts_with('=') && !rest.starts_with("==")
    };
    for &at in exports {
        let rest = &text[at + "exports".len()..];
        let is_there = if let Some(rest) = rest.strip_prefix('.') {
            rest.strip_prefix(name).is_some_and(is_set)
        } else if let Some(rest) = rest.strip_prefix('[') {
            let rest = rest.trim_start_matches(['"', '\'']);
            let rest = rest.strip_prefix(name);
            rest.is_some_and(|rest| is_set(rest.trim_start_matches(['"', '\'', ']'])))
        } else if let Some(rest) = rest.trim_start().strip_prefix(',') {
            let rest = rest.trim_start().trim_start_matches(['"', '\'']);
            let rest = rest.strip_prefix(name);
            text[..at].ends_with('(') && rest.is_some_and(|rest| rest.starts_with(['"', '\'']))
        } else if is_set(rest) {
            let value = rest.trim_start()[1..].trim_start();
            // The names are those of another file then.
            value.starts_with("require(")
                || value
                    .strip_prefix('{')
                    .is_some_and(|value| lists_export(value, name))
        } else {
            false
        };
        if is_there {
            return true;
        }
    }
    false
}

/// Whether code without `export` only has things like `exports.name = …`, so that there is nothing else.
fn says_all(text: &str, exports: &[usize]) -> bool {
    let mut has_any = false;
    for &at in exports {
        let rest = &text[at + "exports".len()..];
        let is_name = |text: &str| text.starts_with(is_part);
        let is_field = rest.strip_prefix('.').is_some_and(is_name);
        let is_defined = rest.strip_prefix(',').is_some_and(|rest| {
            let mut rest = rest.trim_start().chars();
            text[..at].ends_with("defineProperty(")
                && matches!(rest.next(), Some('"' | '\''))
                && is_name(rest.as_str())
        });
        if !is_field && !is_defined {
            return false;
        }
        has_any = true;
    }
    // A package with types alone can have an empty file.
    has_any || trimmed(text).is_empty()
}

/// Whether a name is in `a, b: c, 'd': e }`. What stands behind the first value that isn't a name is never seen.
fn lists_export(mut text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let word = |text: &mut &str| {
        let rest = text.trim_start().trim_start_matches(['"', '\'']);
        let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let word = rest[..end].to_owned();
        *text = rest[end..].trim_start_matches(['"', '\'']).trim_start();
        word
    };
    loop {
        let found = word(&mut text);
        if found.is_empty() {
            return false;
        }
        if let Some(rest) = text.strip_prefix(':') {
            text = rest.trim_start();
            // A text or a number ends it.
            if !text.starts_with(|c| is_part(c) && !c.is_ascii_digit()) {
                return false;
            }
            word(&mut text);
        }
        if found == name {
            return true;
        }
        match text.strip_prefix(',') {
            Some(rest) => text = rest,
            None => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_of_modules() {
        let of = |text: &str| {
            let mut names = HashSet::new();
            let others = own_names(text, &mut names);
            let mut names: Vec<String> = names.into_iter().collect();
            names.sort();
            (names.join(" "), others.join(" "))
        };
        let all = |names: &str| (names.to_owned(), String::new());
        assert_eq!(
            of("export { a, b as c, d as default };"),
            all("a c default")
        );
        assert_eq!(of("let a;export{a as b,c as d}"), all("b d"));
        assert_eq!(
            of("export {\n  a, // one\n  /* two */ b,\n} from './x'"),
            all("a b")
        );
        assert_eq!(of("export { a as 'b-c' }"), all("b-c"));
        assert_eq!(of("export default function a() {}"), all("default"));
        assert_eq!(
            of("export async function a() {} export function* b() {}"),
            all("a b")
        );
        assert_eq!(of("export class A {}\nexport var B;"), all("A B"));
        assert_eq!(
            of("export const a = f('),', [1, 2]), b = 1, c = { d, e };\nx, y = 2"),
            all("a b c")
        );
        assert_eq!(of("export const { a, b: c } = d;"), all("a b c"));
        assert_eq!(
            of("export * from './x.js'; export * as y from \"y\";export*from'./z'"),
            ("y".into(), "./x.js ./z".into())
        );
        assert_eq!(
            of("module.exports = 1; my.export = 2; reexport {}"),
            all("")
        );
    }

    #[test]
    fn code_that_says_all() {
        let says_all = |text: &str| super::says_all(text, &places(text));
        assert!(says_all("exports.a = exports.b = void 0; exports.a = 1"));
        assert!(says_all(
            "Object.defineProperty(exports, '__esModule', {}); exports.a = 1"
        ));
        assert!(!says_all("exports.a = 1; exports[name] = 2"));
        assert!(!says_all(
            "exports.a = 1; __exportStar(require('./b'), exports)"
        ));
        assert!(!says_all("module.exports = { a }"));
        assert!(!says_all("module.exports.a = 1; add(exports)"));
        assert!(!says_all("let a = 1"));
        assert!(says_all("// Only types.\n"));
    }

    /// What `Object.keys(await import(…))` says in Node.
    #[test]
    fn exports_without_export() {
        let has = |text: &str, name: &str| says_export(text, &places(text), name);
        assert!(has("exports.add = add;", "add"));
        assert!(has("module.exports.add=add", "add"));
        assert!(has("exports['add'] = 1", "add"));
        assert!(has("Object.defineProperty(exports, \"add\", {})", "add"));
        assert!(has("module.exports = { sub, 'x': y, add }", "add"));
        assert!(has(
            "module.exports = { sub, add: require('fs'), y }",
            "add"
        ));
        assert!(has("exports = module.exports = { sub, add }", "add"));
        assert!(!has("module.exports = { sub, add: 'x', y }", "add"));
        assert!(!has(
            "module.exports = { sub, x: require('fs'), add }",
            "add"
        ));
        assert!(has("module.exports = require('./other')", "add"));
        assert!(!has(
            "exports.adder = 1; exports.add == 2; my_exports.add = 1",
            "add"
        ));
        assert!(!has("module.exports = { sub() {}, add }", "add"));
        assert!(!has(
            "module.exports = { sub: function () {}, add }",
            "sub2"
        ));
        assert!(!has("iconv = module.exports; iconv.add = 1", "add"));
        assert!(!has("module.exports = {", "add"));
    }

    #[test]
    fn code_in_another_file() {
        assert_eq!(
            repeated("module.exports = require('./a.js')"),
            Some("./a.js")
        );
        let both = "if (is) { module.exports = require('./a') } else { module.exports = require(\"./b\") }";
        assert_eq!(repeated(both), Some("./b"));
        assert_eq!(repeated("module.exports = require('other')"), None);
        let more = "module.exports = require('./a'); module.exports.b = 1";
        assert_eq!(repeated(more), None);
        assert_eq!(repeated("let a = require('./a')"), None);
    }
}
