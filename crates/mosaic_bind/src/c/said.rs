//! What a comment says, in the forms that libraries have for it: Doxygen, gtk-doc, FreeType, SQLite, curl, and plain text.

/// Which way the value behind a pointer goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Way {
    In,
    Out,
    Both,
}

/// A comment, without its marks.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Said {
    /// A heading: `CAPI3REF: Result Codes`.
    pub title: String,
    /// The text, in the form that [`crate::docs`] reads.
    pub text: String,
    pub params: Vec<SaidParam>,
    /// About the result.
    pub returns: String,
    pub is_deprecated: bool,
}

/// What a comment says about a parameter.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct SaidParam {
    pub name: String,
    pub text: String,
    /// From `[out]` and the like.
    pub way: Option<Way>,
}

/// Where the next line belongs.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Text,
    /// The last parameter.
    Param,
    Returns,
    /// `\since`, `\sa` and what else nobody needs.
    Nothing,
}

/// Commands of Doxygen whose text is part of the description.
const DESCRIBING: &[&str] = &[
    "brief",
    "short",
    "details",
    "note",
    "remark",
    "remarks",
    "warning",
    "attention",
    "par",
    "important",
];

/// Commands of Doxygen whose text is about something else.
const ASIDE: &[&str] = &[
    "sa",
    "see",
    "since",
    "ingroup",
    "file",
    "name",
    "addtogroup",
    "defgroup",
    "weakgroup",
    "author",
    "authors",
    "version",
    "date",
    "copyright",
    "threadsafety",
    "relates",
    "relatesalso",
    "memberof",
    "headerfile",
    "todo",
    "bug",
    "struct",
    "union",
    "enum",
    "typedef",
    "var",
    "def",
    "fn",
    "class",
    "page",
    "section",
    "subsection",
    "mainpage",
    "internal",
    "private",
    "hideinitializer",
    "cond",
    "endcond",
    "if",
    "endif",
    "example",
    "test",
    "pre",
    "post",
    "invariant",
    "callgraph",
];

/// Reads a comment without the signs that make it one.
pub(super) fn read(comment: &str) -> Said {
    let mut out = Said::default();
    let mut part = Part::Text;
    // In a list of FreeType, which way its parameters go.
    let mut list: Option<Way> = None;
    let mut is_first = true;
    for raw in comment.lines().flat_map(commands) {
        let line = raw.trim();
        if line.is_empty() || is_border(line) {
            if list.is_none() {
                part = Part::Text;
            }
            if part == Part::Text {
                out.text.push('\n');
            }
            continue;
        }
        let was_first = std::mem::take(&mut is_first);
        if let Some(title) = line.strip_prefix("CAPI3REF:") {
            title.trim().clone_into(&mut out.title);
            part = Part::Text;
            continue;
        }
        if is_label(line) || was_first && is_symbol(line) {
            continue;
        }
        let (into, text) = if let Some(found) = command(line, &mut out, &mut list) {
            found
        } else if let (Some(way), Some((name, text))) = (list, line.split_once("::")) {
            out.params.push(SaidParam {
                name: name.trim().to_owned(),
                text: String::new(),
                way: Some(way),
            });
            (Part::Param, text)
        } else {
            (part, raw)
        };
        part = into;
        match part {
            Part::Text => push(&mut out.text, text, '\n'),
            Part::Param => {
                if let Some(param) = out.params.last_mut() {
                    push(&mut param.text, text.trim(), ' ');
                }
            }
            Part::Returns => push(&mut out.returns, text.trim(), ' '),
            Part::Nothing => {}
        }
    }
    out.text = clean(&out.text).trim().to_owned();
    out.title = clean(&out.title);
    out.returns = clean(out.returns.trim());
    for param in &mut out.params {
        let (way, text) = annotated(&param.text);
        param.way = param.way.or(way);
        param.text = clean(text);
    }
    // `/* 1 */` and `/* ---- */` say nothing.
    if !out.text.contains(|c: char| c.is_alphabetic()) {
        out.text.clear();
    }
    let start = out.text.trim_start_matches(|c: char| !c.is_alphabetic());
    let starts_with = |word: &str| {
        start
            .get(..word.len())
            .is_some_and(|it| it.eq_ignore_ascii_case(word))
    };
    out.is_deprecated |=
        starts_with("deprecated") || starts_with("obsolete") || out.title.contains("Deprecated");
    out
}

/// A line, divided where a parameter or the result begins in the middle: `The size. \param out gets it`.
fn commands(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (at, _) in line.match_indices([' ', '\t']) {
        let rest = line[at + 1..].strip_prefix(['\\', '@']);
        let is_command = rest.is_some_and(|rest| {
            ["param ", "param[", "return ", "returns "]
                .iter()
                .any(|word| rest.starts_with(word))
        });
        // What stands before it on the line are spaces, stars, or a sentence.
        if is_command && !line[from..at].trim().is_empty() {
            out.push(&line[from..at]);
            from = at + 1;
        }
    }
    out.push(&line[from..]);
    out
}

fn push(text: &mut String, more: &str, between: char) {
    if !text.is_empty() {
        text.push(between);
    }
    text.push_str(more);
}

/// `=======`, `----`, `/////`
fn is_border(line: &str) -> bool {
    line.len() > 2 && line.chars().all(|c| "*-=/+#~_|.".contains(c))
}

/// Lines that only the tools of a library need: `METHOD: sqlite3`, `NAME curl_easy_init()`.
fn is_label(line: &str) -> bool {
    let sqlite = ["KEYWORDS:", "METHOD:", "CONSTRUCTOR:", "DESTRUCTOR:"];
    line == "DESCRIPTION"
        || line.starts_with("Name:")
        || sqlite.iter().any(|label| line.starts_with(label))
        || line
            .strip_prefix("NAME ")
            .is_some_and(|name| !name.trim().contains(' '))
}

/// The first line of gtk-doc: `g_free:`
fn is_symbol(line: &str) -> bool {
    line.strip_suffix(':').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "_:-".contains(c))
    })
}

/// `\param[out] w the width`, `@w: the width`, `@input:`, `Returns: …`. Gives where its text belongs.
fn command<'l>(line: &'l str, out: &mut Said, list: &mut Option<Way>) -> Option<(Part, &'l str)> {
    let lower = |word: &str| {
        line.get(..word.len())
            .is_some_and(|it| it.eq_ignore_ascii_case(word))
    };
    for word in ["Returns:", "Return value:", "Return:"] {
        if lower(word) {
            return Some((Part::Returns, &line[word.len()..]));
        }
    }
    for word in ["Desc:", "Description:"] {
        if lower(word) {
            return Some((Part::Text, line[word.len()..].trim_start()));
        }
    }
    if lower("Since:") || lower("Stability:") || lower("Rename to:") {
        return Some((Part::Nothing, ""));
    }
    let rest = line.strip_prefix(['\\', '@'])?;
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(rest.len());
    let (word, after) = rest.split_at(end);
    if let Some(text) = after
        .strip_prefix(':')
        .filter(|_| line.starts_with('@') && !word.is_empty())
    {
        // FreeType has sections and lists, gtk-doc has parameters.
        *list = match word {
            "input" => Some(Way::In),
            "output" => Some(Way::Out),
            "inout" => Some(Way::Both),
            _ => None,
        };
        return Some(match word {
            "description" => (Part::Text, text),
            "return" | "returns" => (Part::Returns, text),
            "input" | "output" | "inout" | "function" | "functype" | "type" | "struct" | "enum"
            | "macro" | "section" | "note" | "since" | "values" | "fields" | "order" | "title"
            | "abstract" | "sections" => (Part::Nothing, text),
            _ => {
                out.params.push(SaidParam {
                    name: word.to_owned(),
                    text: String::new(),
                    way: None,
                });
                (Part::Param, text)
            }
        });
    }
    Some(match word {
        "param" | "arg" => {
            let after = after.trim_start();
            let (way, after) = match after
                .strip_prefix('[')
                .and_then(|after| after.split_once(']'))
            {
                Some((way, after)) => (direction(way), after.trim_start()),
                None => (None, after),
            };
            let end = after
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(after.len());
            let (name, text) = after.split_at(end);
            out.params.push(SaidParam {
                name: name.to_owned(),
                text: String::new(),
                way,
            });
            (Part::Param, text.trim_start_matches([' ', ':', '-']))
        }
        "return" | "returns" | "retval" | "result" => (Part::Returns, after),
        "deprecated" => {
            out.is_deprecated = true;
            (Part::Nothing, after)
        }
        "code" | "verbatim" | "endcode" | "endverbatim" => (Part::Text, "```"),
        "" if after.starts_with(['{', '}']) => (Part::Nothing, ""),
        _ if DESCRIBING.contains(&word) => {
            // Each begins a paragraph.
            out.text.push('\n');
            (Part::Text, after)
        }
        _ if ASIDE.contains(&word) => (Part::Nothing, after),
        _ => return None,
    })
}

fn direction(way: &str) -> Option<Way> {
    match (way.contains("in"), way.contains("out")) {
        (true, true) => Some(Way::Both),
        (true, false) => Some(Way::In),
        (false, true) => Some(Way::Out),
        _ => None,
    }
}

/// `(out) (transfer none): the size`, as gtk-doc has it.
fn annotated(text: &str) -> (Option<Way>, &str) {
    let mut way = None;
    let mut rest = text.trim_start();
    while let Some((note, after)) = rest.strip_prefix('(').and_then(|rest| rest.split_once(')')) {
        way = way.or(match note {
            "in" => Some(Way::In),
            "out" | "out caller-allocates" | "out callee-allocates" => Some(Way::Out),
            "inout" => Some(Way::Both),
            _ if [
                "transfer",
                "nullable",
                "optional",
                "array",
                "element-type",
                "not nullable",
                "allow-none",
                "closure",
            ]
            .iter()
            .any(|known| note.starts_with(known)) =>
            {
                None
            }
            _ => break,
        });
        rest = after.trim_start_matches([':', ' ']);
    }
    (way, rest)
}

/// Takes away marks inside of a text: links, HTML, `\c`, and what SQLite has for its tests.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let before = out.chars().next_back().unwrap_or(' ');
        let begins = before.is_whitespace() || "([\"'`".contains(before);
        let after = &rest[c.len_utf8()..];
        let next = after.chars().next().unwrap_or(' ');
        rest = after;
        match c {
            // `^(If …)^`: what the tests of SQLite prove.
            '^' if begins && next == '(' => rest = &after[1..],
            '^' if begins && !next.is_whitespace() => {}
            ')' if next == '^' => rest = &after[1..],
            '[' if begins => match link(after) {
                Some((text, after)) => {
                    out.push_str(text);
                    rest = after;
                }
                None => out.push(c),
            },
            '<' => match tag(after) {
                Some((text, after)) => {
                    let is_new = out.ends_with('\n');
                    out.push_str(if is_new {
                        text.trim_start_matches('\n')
                    } else {
                        text
                    });
                    rest = after;
                }
                None => out.push(c),
            },
            '&' => {
                let known = [
                    ("lt;", "<"),
                    ("gt;", ">"),
                    ("amp;", "&"),
                    ("nbsp;", " "),
                    ("quot;", "\""),
                ];
                match known
                    .iter()
                    .find_map(|(name, text)| Some((after.strip_prefix(name)?, text)))
                {
                    Some((after, text)) => {
                        out.push_str(text);
                        rest = after;
                    }
                    None => out.push(c),
                }
            }
            '\\' | '@' if begins => {
                let (word, behind) = after.split_once(' ').unwrap_or((after, ""));
                match word {
                    "c" | "p" | "a" => {
                        let end = behind
                            .find(|c: char| !c.is_alphanumeric() && !"_->*&:".contains(c))
                            .unwrap_or(behind.len());
                        out.extend(["`", behind[..end].trim_end_matches(':'), "`"]);
                        rest = &behind[behind[..end].trim_end_matches(':').len()..];
                    }
                    "ref" | "e" | "em" | "b" | "link" | "endlink" => rest = behind,
                    // `@FT_Open_Face`
                    _ if c == '@' && next.is_alphabetic() => {}
                    _ => out.push(c),
                }
            }
            // `%NULL` and `#GObject` of gtk-doc
            '%' | '#' if begins && next.is_uppercase() => {}
            // `0~means`: a space where no line ends.
            '~' if before.is_alphanumeric() && next.is_alphanumeric() => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

/// `[sqlite3_open()]` or `[prepared statement | statements]`, from behind the first bracket.
fn link(after: &str) -> Option<(&str, &str)> {
    let end = after.find(']').filter(|end| *end < 80)?;
    let (inside, rest) = (&after[..end], &after[end + 1..]);
    let is_link = inside.starts_with(|c: char| c.is_alphabetic())
        // `[sqlite3_strglob(P,X)]`, but not `[in, out]`.
        && !inside.contains(['[', '='])
        && (!inside.contains(',') || inside.contains('('))
        && direction(inside).is_none_or(|_| inside.len() > 6);
    let text = inside.rsplit('|').next().unwrap_or(inside).trim();
    is_link.then_some((text, rest))
}

/// `<li>`, but not `<stdio.h>`, from behind the first sign.
fn tag(after: &str) -> Option<(&'static str, &str)> {
    let end = after.find('>').filter(|end| *end < 120)?;
    let inside = after[..end].trim_matches('/');
    let name = inside
        .split(char::is_whitespace)
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let text = match name.as_str() {
        "li" => "\n- ",
        "p" | "ul" | "ol" | "dl" | "table" | "blockquote" | "h1" | "h2" | "h3" => "\n\n",
        "br" | "dt" | "dd" | "tr" => "\n",
        "a" | "b" | "i" | "u" | "em" | "strong" | "tt" | "code" | "pre" | "td" | "th" | "span"
        | "sub" | "sup" | "div" | "var" => "",
        _ => return None,
    };
    Some((
        if after.starts_with('/') { "" } else { text },
        &after[end + 1..],
    ))
}

/// The sentences of a text.
pub(super) fn sentences(text: &str) -> impl Iterator<Item = &str> {
    text.split("\n\n").flat_map(|paragraph| {
        let mut rest = paragraph;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let ends = rest.char_indices().find(|(i, c)| {
                let (before, after) = (&rest[..*i], &rest[*i + c.len_utf8()..]);
                let word = before
                    .rsplit(|c: char| c.is_whitespace() || c == '(')
                    .next()
                    .unwrap_or("");
                matches!(c, '.' | '!' | '?' | ';')
                    && after.chars().next().is_none_or(char::is_whitespace)
                    && !matches!(word, "e.g" | "i.e" | "vs" | "etc" | "cf")
            });
            let end = ends.map_or(rest.len(), |(i, c)| i + c.len_utf8());
            let (sentence, after) = rest.split_at(end);
            rest = after;
            Some(sentence.trim())
        })
        .filter(|sentence| !sentence.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doxygen() {
        let said = read(
            "\\brief Get the size of a window. See \\ref other and \\c NULL.\n\nMore of it.\n\n\\param window the window to query\n\
             \\param[out] w a pointer filled in with the width,\n         may be NULL\n@param[in,out] h - the height\n\
             \\returns 0 on success.\n\n\\since SDL 2\n\\sa SDL_GetOther\n",
        );
        assert_eq!(
            said.text,
            "Get the size of a window. See other and `NULL`.\n\nMore of it."
        );
        let params: Vec<_> = said
            .params
            .iter()
            .map(|it| (it.name.as_str(), it.text.as_str(), it.way))
            .collect();
        let wanted = [
            ("window", "the window to query", None),
            (
                "w",
                "a pointer filled in with the width, may be NULL",
                Some(Way::Out),
            ),
            ("h", "the height", Some(Way::Both)),
        ];
        assert_eq!(
            (params.as_slice(), said.returns.as_str()),
            (&wanted[..], "0 on success.")
        );
        assert!(!said.is_deprecated && read("\\deprecated Since 3").is_deprecated);
    }

    #[test]
    fn sqlite() {
        let said = read(
            "CAPI3REF: Closing A Connection\nDESTRUCTOR: sqlite3\n\n^(The [sqlite3_close()] and x^2 are for [database connection | connections].)^\n\
             <ul>\n<li> One\n<li> Two</li>\n</ul>\n#include <stdio.h> argv[argc] &lt;b&gt;\n",
        );
        assert_eq!(said.title, "Closing A Connection");
        assert_eq!(
            crate::docs::tidy(&said.text, crate::docs::Docs::Full),
            "The sqlite3_close() and x^2 are for connections.\n\n- One\n- Two\n\n#include <stdio.h> argv[argc] <b>"
        );
        assert!(read("CAPI3REF: Deprecated Functions\n\nThey are old.").is_deprecated);
    }

    #[test]
    fn freetype_and_gtk() {
        let said = read(
            "@function:\n  FT_New_Face\n\n@description:\n  Call @FT_Open_Face to open a font.\n\n@inout:\n  library ::\n    A handle.\n\n\
             @input:\n  pathname ::\n    A path.\n\n  face_index ::\n    See @FT_Open_Face.\n\n@output:\n  aface ::\n    A face.\n\n\
             @return:\n  FreeType error code.  0~means success.\n\n@note:\n  The rest.\n",
        );
        assert_eq!(said.text, "Call FT_Open_Face to open a font.");
        assert_eq!(said.returns, "FreeType error code.  0 means success.");
        let ways: Vec<_> = said
            .params
            .iter()
            .map(|it| (it.name.as_str(), it.way.unwrap()))
            .collect();
        assert_eq!(
            ways,
            [
                ("library", Way::Both),
                ("pathname", Way::In),
                ("face_index", Way::In),
                ("aface", Way::Out)
            ]
        );
        let said = read(
            "g_get:\n@a: (out) (optional): a #GObject or %NULL\n@b: (a note) b\n\nGets it.\n\nReturns: (transfer full): it\nSince: 2.4",
        );
        assert_eq!(said.text, "Gets it.");
        assert_eq!(
            (said.params[0].text.as_str(), said.params[0].way),
            ("a GObject or NULL", Some(Way::Out))
        );
        assert_eq!(said.params[1].text, "(a note) b");
    }

    #[test]
    fn plain() {
        for (text, wanted) in [
            ("NAME curl_free()\n\nDESCRIPTION\n\nFrees it.", "Frees it."),
            ("-----\nA line\n-----", "A line"),
            ("1", ""),
            (
                "a @ b \\ c [out] [n, m] 100% #if ~x <",
                "a @ b \\ c [out] [n, m] 100% #if ~x <",
            ),
        ] {
            assert_eq!(read(text).text, wanted, "{text}");
        }
        let all: Vec<_> = sentences("One, e.g. a. Two (i.e. b)! three\n\nFour; five").collect();
        assert_eq!(
            all,
            ["One, e.g. a.", "Two (i.e. b)!", "three", "Four;", "five"]
        );
        for broken in [
            "\\", "@", "\\param", "\\param[", "@:", "[", "<", "</", "&", "^", "\\c", "\\c é", "(",
            "@a: (", "é^é", "::",
        ] {
            _ = read(broken);
        }
    }
}
