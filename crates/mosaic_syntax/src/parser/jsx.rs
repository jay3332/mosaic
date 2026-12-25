//! Tags such as `<Text size={8}>Hi {name}</Text>`, turned into views.
//!
//! What is between tags is text, so the tokens are of no use. The converter reads the source directly, writes the
//! same views in Mosaic for the fix, and the parser continues after the last tag.

use mosaic_base::{Diagnostic, FixStatus};

use super::Parser;
use super::args::foreign_event;
use super::naming::to_snake;
use crate::ast::{Expr, ExprKind};
use crate::token::TokenKind as T;

/// Tags deeper than this get no fix.
const MAX_DEPTH: usize = 64;

/// HTML tags and what they are called here.
const TAGS: &[(&str, &str)] = &[
    ("div", "Column"),
    ("section", "Column"),
    ("main", "Column"),
    ("article", "Column"),
    ("header", "Row"),
    ("footer", "Row"),
    ("nav", "Row"),
    ("form", "Column"),
    ("ul", "Column"),
    ("ol", "Column"),
    ("li", "Row"),
    ("p", "Text"),
    ("span", "Text"),
    ("label", "Text"),
    ("strong", "Text"),
    ("em", "Text"),
    ("h1", "Text"),
    ("h2", "Text"),
    ("h3", "Text"),
    ("h4", "Text"),
    ("button", "Button"),
    ("img", "Image"),
    ("input", "TextField"),
    ("textarea", "TextField"),
    ("a", "Link"),
    ("View", "Box"),
    ("Pressable", "Button"),
    ("TouchableOpacity", "Button"),
    ("ScrollView", "Scroll"),
];

impl Parser<'_> {
    /// At `<`: true when it starts a tag rather than comparing.
    pub(super) fn at_jsx(&self) -> bool {
        if !self.at(T::Lt) || !self.second_touches_word_or_gt() {
            return false;
        }
        if self.nth(1) == T::Gt {
            return true;
        }
        let mut n = 2;
        while self.nth(n) == T::Dot && self.nth(n + 1).is_word() && n < 16 {
            n += 2;
        }
        let touches = self.nth_token(n).span.start == self.nth_token(n - 1).span.end;
        match self.nth(n) {
            T::Gt | T::Ge | T::Eof => true,
            T::Slash => self.nth(n + 1) == T::Gt,
            // `<my-element`
            T::Minus => touches && self.nth_token(n + 1).span.start == self.nth_token(n).span.end,
            T::LBrace => self.nth(n + 1) == T::Error,
            kind if kind.is_word() => {
                // `a` and on the next line `<await b` compares.
                kind == T::Ident && !self.nth(1).is_keyword()
                    || matches!(self.nth(n + 1), T::Eq | T::Minus | T::Gt | T::Slash)
            }
            T::AtSign | T::Colon => true,
            _ => false,
        }
    }

    fn second_touches_word_or_gt(&self) -> bool {
        let next = self.nth_token(1);
        next.span.start == self.tok.span.end && (next.kind.is_word() || next.kind == T::Gt)
    }

    /// `<A b={c}>…</A>` where a view is expected.
    #[cold]
    pub(super) fn jsx(&mut self) -> Expr {
        let start = self.tok.span.start;
        let mut converter = Converter {
            text: self.text,
            pos: start as usize,
            simple: true,
            space: 2 * self.text.len() + 10_000,
        };
        let indent = self.indent(start);
        let message = "views are written `Name(argument: value) { … }`, not as tags";
        // Each failed conversion may read to the end of the file.
        let converted = if self.recovery.broken_tags < 16 {
            converter.element(indent, 0)
        } else {
            None
        };
        let Some(converted) = converted else {
            self.recovery.broken_tags += 1;
            self.structural(|p| Diagnostic::error("syntax.jsx", p.tok.span, message));
            self.skip_line();
            return Expr {
                span: self.span_from(start),
                kind: ExprKind::Error,
            };
        };
        let end = converter.pos as u32;
        self.drop_lexed(start, end, None);
        while self.tok.span.start < end && !self.at(T::Eof) {
            self.bump();
        }
        let span = mosaic_base::Span::new(self.file, start, end);
        let mut diagnostic = Diagnostic::error("syntax.jsx", span, message);
        if let Some(text) = converted {
            let status = if converter.simple {
                FixStatus::Certain
            } else {
                FixStatus::Likely
            };
            diagnostic = diagnostic.fix(status, "write it as views", span, text);
        }
        self.report(diagnostic);
        if self.prev.span.end > end {
            // The last token reached beyond the tag, so what follows it is unreliable.
            self.hush();
        }
        Expr {
            span: self.span_from(start),
            kind: ExprKind::Error,
        }
    }
}

struct Converter<'t> {
    text: &'t str,
    pos: usize,
    /// Everything was converted one to one.
    simple: bool,
    /// How much white space can still be written at the start of lines. Each line of the result gets that of the line
    /// with the tag, which can be long.
    space: usize,
}

/// An argument or child, or `None` when it was understood but can't be converted.
type Converted = Option<String>;

impl<'t> Converter<'t> {
    fn rest(&self) -> &'t str {
        &self.text[self.pos..]
    }

    fn eat(&mut self, text: &str) -> bool {
        let found = self.rest().starts_with(text);
        if found {
            self.pos += text.len();
        }
        found
    }

    fn skip_space(&mut self) {
        let rest = self.rest();
        self.pos += rest.len() - rest.trim_start().len();
    }

    fn name(&mut self) -> &'t str {
        let rest = self.rest();
        let len = rest
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')))
            .unwrap_or(rest.len());
        self.pos += len;
        &rest[..len]
    }

    /// `{…}` with balanced braces, without them. Strings are passed over.
    fn braces(&mut self) -> Option<&'t str> {
        let start = self.pos;
        let mut depth = 0usize;
        let mut quote = None;
        let mut bytes = self.rest().bytes().enumerate();
        while let Some((i, b)) = bytes.next() {
            match (quote, b) {
                (Some(_), b'\\') => {
                    bytes.next();
                }
                (Some(q), _) if b == q => quote = None,
                (Some(_), _) => {}
                (None, b'"' | b'`') => quote = Some(b),
                (None, b'{') => depth += 1,
                (None, b'}') => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos = start + i + 1;
                        return Some(self.text[start + 1..start + i].trim());
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// An element with everything in it. `None` when it isn't well-formed.
    fn element(&mut self, indent: usize, depth: usize) -> Option<Converted> {
        if !self.eat("<") {
            return None;
        }
        let tag = self.name();
        let mut args = Vec::new();
        let mut usable = depth < MAX_DEPTH;
        loop {
            self.skip_space();
            if self.eat("/>") {
                let name = self.view_name(tag);
                return Some(usable.then(|| format!("{name}({})", args.join(", "))));
            }
            if self.eat(">") {
                break;
            }
            match self.attribute()? {
                Some(arg) => args.extend(arg),
                None => usable = false,
            }
        }
        if depth >= MAX_DEPTH {
            // Find the end without converting.
            return self.skip_children(tag).then_some(None);
        }
        let mut children = Vec::new();
        loop {
            if self.eat("</") {
                self.skip_space();
                let closing = self.name();
                self.skip_space();
                if closing != tag || !self.eat(">") {
                    return None;
                }
                break;
            }
            if self.rest().is_empty() {
                return None;
            }
            match self.child(indent + 2, depth)? {
                Some(child) => children.extend(child),
                None => usable = false,
            }
        }
        let Some(space) = self.space.checked_sub((children.len() + 1) * (indent + 2)) else {
            return Some(None);
        };
        self.space = space;
        if !usable {
            return Some(None);
        }
        Some(Some(self.view(tag, args, children, indent)))
    }

    /// Passes over everything up to the closing tag of `tag`.
    fn skip_children(&mut self, tag: &str) -> bool {
        let close = format!("</{tag}>");
        match self.rest().find(&close) {
            Some(at) => {
                self.pos += at + close.len();
                true
            }
            None => false,
        }
    }

    fn view_name(&mut self, tag: &str) -> String {
        if let Some((_, name)) = TAGS.iter().find(|(t, _)| *t == tag) {
            self.simple = false;
            return (*name).to_owned();
        }
        if tag.starts_with(char::is_uppercase) && !tag.contains(['-', ':']) {
            return tag.to_owned();
        }
        self.simple = false;
        super::naming::to_upper(&tag.replace(['-', ':', '.'], "_"))
    }

    fn view(
        &mut self,
        tag: &str,
        mut args: Vec<String>,
        children: Vec<Child>,
        indent: usize,
    ) -> String {
        if tag.is_empty() {
            // A fragment is only its children.
            self.simple = false;
            let parts: Vec<String> = children.into_iter().map(|c| c.text).collect();
            return parts.join(&format!("\n{}", " ".repeat(indent)));
        }
        let name = self.view_name(tag);
        if name == "Text" && children.iter().all(|c| c.piece.is_some()) {
            let pieces: String = children.iter().filter_map(|c| c.piece.as_deref()).collect();
            args.insert(0, format!("\"{}\"", pieces.trim()));
            return format!("{name}({})", args.join(", "));
        }
        let head = if args.is_empty() {
            name
        } else {
            format!("{name}({})", args.join(", "))
        };
        // Text next to interpolated values is one string.
        let mut lines: Vec<String> = Vec::new();
        let mut run = String::new();
        for child in children {
            match child.piece {
                Some(piece) => run.push_str(&piece),
                None => {
                    if !run.trim().is_empty() {
                        lines.push(format!("\"{}\"", run.trim()));
                    }
                    run.clear();
                    lines.push(child.text);
                }
            }
        }
        if !run.trim().is_empty() {
            lines.push(format!("\"{}\"", run.trim()));
        }
        match lines.as_slice() {
            [] if head.ends_with(')') => head,
            [] => format!("{head}()"),
            [one] if !one.contains('\n') && head.len() + one.len() < 80 => {
                format!("{head} {{ {one} }}")
            }
            _ => {
                let pad = " ".repeat(indent + 2);
                let mut out = format!("{head} {{\n");
                for line in &lines {
                    out.push_str(&pad);
                    out.push_str(line);
                    out.push('\n');
                }
                out.push_str(&" ".repeat(indent));
                out.push('}');
                out
            }
        }
    }

    /// `a="b"`, `a={b}`, `a` or `{...b}`. The inner result is empty for arguments that have no meaning here.
    fn attribute(&mut self) -> Option<Option<Vec<String>>> {
        if self.rest().starts_with('{') {
            self.braces()?;
            return Some(None);
        }
        let name = match self.name() {
            "" => return None,
            "aria-label" => "label",
            name => name,
        };
        // Nothing here is called `data-id`.
        let is_lost = name.contains(['-', ':', '.'])
            || matches!(name, "className" | "class" | "style" | "key" | "ref");
        self.simple &= !is_lost;
        self.skip_space();
        if !self.eat("=") {
            return Some(Some(match is_lost {
                true => Vec::new(),
                false => vec![format!("{}: true", to_snake(name))],
            }));
        }
        self.skip_space();
        let value = match self.rest().as_bytes().first()? {
            quote @ (b'"' | b'\'') => {
                let inner = &self.rest()[1..];
                let end = inner.find(*quote as char)?;
                self.pos += end + 2;
                quoted(&inner[..end])
            }
            b'{' => self.braces()?.to_owned(),
            _ => return None,
        };
        if is_lost {
            return Some(Some(Vec::new()));
        }
        if let Some(event) = foreign_event(name) {
            return Some(Some(vec![self.handler(&event, &value)]));
        }
        if value.contains("=>") || value.contains('<') {
            self.simple = false;
        }
        Some(Some(vec![format!("{}: {value}", to_snake(name))]))
    }

    fn handler(&mut self, event: &str, value: &str) -> String {
        if let Some((params, body)) = value.split_once("=>") {
            let (params, body) = (params.trim(), body.trim());
            let params = params.trim_start_matches('(').trim_end_matches(')').trim();
            let list = if params.is_empty() {
                String::new()
            } else {
                format!("({params})")
            };
            let sign = if body.starts_with('{') { "" } else { "=> " };
            return format!("on {event}{list} {sign}{body}");
        }
        self.simple = false;
        let name = value
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        format!("on {event} => {value}{}", if name { "()" } else { "" })
    }

    /// Text, a value in braces, or another element.
    fn child(&mut self, indent: usize, depth: usize) -> Option<Option<Option<Child>>> {
        if self.rest().starts_with('<') {
            return Some(
                self.element(indent, depth + 1)?
                    .map(|text| Some(Child { text, piece: None })),
            );
        }
        if self.rest().starts_with('{') {
            let value = self.braces()?;
            return Some(self.value(value, indent, depth));
        }
        let rest = self.rest();
        let len = rest.find(['<', '{']).unwrap_or(rest.len());
        self.pos += len;
        let text = collapse(&rest[..len]);
        if text.is_empty() {
            return Some(Some(None));
        }
        let piece = escape(&text);
        Some(Some(Some(Child {
            text: String::new(),
            piece: Some(piece),
        })))
    }

    /// `{value}` between tags.
    fn value(&mut self, value: &'t str, indent: usize, depth: usize) -> Option<Option<Child>> {
        if value.is_empty() {
            return Some(None);
        }
        if value.starts_with("/*") {
            return Some(Some(Child {
                text: value.to_owned(),
                piece: None,
            }));
        }
        if let Some(at) = value.find('<')
            && value[at + 1..].starts_with(|c: char| c.is_alphabetic() || c == '>')
        {
            self.simple = false;
            let mut inner = Converter {
                text: value,
                pos: at,
                simple: true,
                space: self.space.checked_sub(4 * indent)?,
            };
            let text = inner.nested(indent, depth)?;
            self.space = inner.space;
            return Some(Some(Child { text, piece: None }));
        }
        let name = !value.starts_with(|c: char| c.is_ascii_digit())
            && value.chars().all(|c| c.is_alphanumeric() || c == '_');
        let is_string = value.starts_with(['"', '\'', '`']);
        self.simple &= !is_string;
        if value == "children" || value.ends_with(".children") {
            return Some(Some(Child {
                text: "children".to_owned(),
                piece: None,
            }));
        }
        let piece = if name {
            format!("${{{value}}}")
        } else if is_string {
            escape(value.trim_matches(['"', '\'', '`']))
        } else {
            format!("${{{value}}}")
        };
        Some(Some(Child {
            text: String::new(),
            piece: Some(piece),
        }))
    }

    /// `{c && <A/>}`, `{c ? <A/> : <B/>}` and `{xs.map(x => <A/>)}`, at the first `<`.
    fn nested(&mut self, indent: usize, depth: usize) -> Option<String> {
        let (value, at) = (self.text, self.pos);
        let pad = " ".repeat(indent);
        let first = self.element(indent + 2, depth + 1)??;
        let before = value[..at].trim_end().trim_end_matches('(').trim_end();
        let after = self
            .rest()
            .trim_start()
            .trim_start_matches(')')
            .trim_start();
        let block = |view: &str| format!("{{\n{pad}  {view}\n{pad}}}");
        if let Some(cond) = before.strip_suffix("&&") {
            return after
                .is_empty()
                .then(|| format!("if {} {}", cond.trim(), block(&first)));
        }
        if let Some(cond) = before.strip_suffix('?') {
            let rest = after
                .strip_prefix(':')?
                .trim_start()
                .trim_start_matches('(')
                .trim_start();
            let cond = cond.trim();
            if rest == "null" {
                return Some(format!("if {cond} {}", block(&first)));
            }
            self.pos = value.len() - rest.len();
            let second = self.element(indent + 2, depth + 1)??;
            return Some(format!(
                "if {cond} {} else {}",
                block(&first),
                block(&second)
            ));
        }
        let lambda = before.strip_suffix("=>")?.trim_end();
        let (list, params) = lambda.rsplit_once(".map(")?;
        let params = params.trim_start_matches('(').trim_end_matches(')').trim();
        if !after.trim_start_matches(')').is_empty() {
            return None;
        }
        let (pattern, list) = match params.split_once(',') {
            // The index comes second in JavaScript and first here.
            Some((item, index)) => (
                format!("({}, {})", index.trim(), item.trim()),
                format!("{list}.enumerated()"),
            ),
            None => (params.to_owned(), list.to_owned()),
        };
        Some(format!("for {pattern} in {list} {}", block(&first)))
    }
}

/// Something between tags: `text` is a view or statement, `piece` a part of a string.
struct Child {
    text: String,
    piece: Option<String>,
}

/// Collapses white space as browsers do; what holds only line breaks is nothing.
fn collapse(text: &str) -> String {
    if text.trim().is_empty() {
        return if text.contains('\n') || text.is_empty() {
            String::new()
        } else {
            " ".to_owned()
        };
    }
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    if space && !text.trim_end_matches([' ', '\t']).ends_with('\n') {
        out.push(' ');
    }
    out
}

/// Text as it stands between the quotes of a string.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let entities = text
        .replace("&nbsp;", "\u{a0}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let mut chars = entities.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '$' if chars
                .peek()
                .is_some_and(|n| n.is_alphabetic() || matches!(n, '_' | '{')) =>
            {
                out.push_str("\\$");
            }
            _ => out.push(c),
        }
    }
    out
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", escape(text))
}
