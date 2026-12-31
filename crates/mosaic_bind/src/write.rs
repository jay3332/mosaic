//! From the model to text.
//!
//! The result has gone through the formatter of `mosaic_syntax`, so `mosaic fmt` leaves it as it is. The same library
//! always gives the same bytes.

use std::fmt::Write as _;

use crate::model::{
    Doubt, Effect, Enum, ForeignEnum, Func, Group, Handle, Item, ItemKind, LeftOut, Library,
    Origin, Param, Pass, Struct, Type,
};
use crate::rules;

/// The longest line of a comment. The formatter leaves comments alone, and breaks code at the same width.
const WIDTH: usize = 110;

/// The longest line of code. The formatter breaks a longer one.
const CODE: usize = 100;

/// The longest documentation that a constant has as a part of a list: one line.
const LINE: usize = WIDTH - 6;

/// How the comment for each doubt begins, behind `// `.
pub const CHECK: &str = "Check:";

/// How many names of one kind are listed that were left out. More than two behind the limit are counted.
const NAMES: usize = 6;

/// The file for a library. Fails only if the library has something that the specification forbids, or a name or a type
/// that can't be read, which is a mistake of who made it. The text says which.
pub fn write(library: &Library) -> Result<String, String> {
    let problems = rules::problems(library);
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let mut out = Writer::default();
    out.library(library);
    mosaic_syntax::format(&out.text).map_err(|problems| {
        let messages: Vec<_> = problems.iter().map(|p| p.message.as_str()).collect();
        format!("{}\nin\n{}", messages.join("\n"), out.text)
    })
}

#[derive(Default)]
struct Writer {
    text: String,
    indent: usize,
}

impl Writer {
    fn line(&mut self, line: &str) {
        let indent = if line.is_empty() { 0 } else { self.indent };
        _ = writeln!(self.text, "{:indent$}{line}", "");
    }

    /// A comment, with its lines broken.
    fn comment(&mut self, sign: &str, text: &str) {
        for line in text.lines() {
            let line = visible(line);
            let mut words = line.split(' ').peekable();
            // What stands further to the right is code or the inside of a list.
            let hang = if line.starts_with("- ") { "  " } else { "" };
            let mut row = format!("{sign} {}", words.next().unwrap_or(""));
            for word in words {
                if self.indent + row.chars().count() + 1 + word.chars().count() > WIDTH {
                    self.line(row.trim_end());
                    row = format!("{sign} {hang}{word}");
                } else {
                    row.push(' ');
                    row.push_str(word);
                }
            }
            self.line(row.trim_end());
        }
    }

    fn doubts(&mut self, doubts: &[Doubt]) {
        for doubt in doubts {
            let text = format!("{CHECK} {} {}", doubt.question, doubt.reason);
            self.comment("//", &text.replace('\n', " "));
        }
    }

    fn library(&mut self, library: &Library) {
        self.comment("//!", &library.docs);
        if !library.doubts.is_empty() {
            self.line("");
            self.doubts(&library.doubts);
        }
        if uses_bytes(library) {
            self.line("");
            self.line("import std.binary.{Bytes}");
        }
        for it in &library.enums {
            self.line("");
            self.plain_enum(it);
        }
        self.line("");
        let head = match &library.origin {
            Origin::C { header, link } => {
                let link: String = link
                    .iter()
                    .map(|name| format!(" link {}", quoted(name)))
                    .collect();
                format!("{}{link}", quoted(header))
            }
            Origin::Js { package, version } => {
                let version = version
                    .iter()
                    .map(|version| format!(" version {}", quoted(version)));
                format!("{}{}", quoted(package), version.collect::<String>())
            }
        };
        self.line(&format!(
            "export extern {} {head} {{",
            library.lang().word()
        ));
        self.indent = 2;
        let mut groups = library
            .groups
            .iter()
            .filter(|group| !group.items.is_empty());
        if let Some(first) = groups.next() {
            self.group(first);
        }
        for group in groups {
            self.line("");
            self.group(group);
        }
        self.indent = 0;
        self.line("}");
        for (i, helper) in library.helpers.iter().enumerate() {
            let before = i.checked_sub(1).map(|i| &library.helpers[i].header);
            if before != Some(&helper.header) {
                self.line("");
                self.line(&format!(
                    "export extern {} {} {{",
                    library.lang().word(),
                    quoted(&helper.header)
                ));
            }
            self.indent = 2;
            self.item(&helper.item);
            self.indent = 0;
            let after = library.helpers.get(i + 1).map(|it| &it.header);
            if after != Some(&helper.header) {
                self.line("}");
            }
        }
        self.left_out(&library.left_out);
    }

    fn plain_enum(&mut self, it: &Enum) {
        self.comment("///", &it.docs);
        self.line(&format!("export enum {} {{", it.name));
        self.indent = 2;
        for case in &it.cases {
            self.line(&format!("case {case}"));
        }
        self.indent = 0;
        self.line("}");
    }

    fn group(&mut self, group: &Group) {
        if let Some(title) = &group.title {
            self.comment("//", title);
            // The title is for all of them, so it doesn't touch a comment for the first.
            if group
                .items
                .first()
                .is_some_and(|item| is_large(item) || !item.docs.is_empty())
            {
                self.line("");
            }
        }
        let mut was_large = false;
        for (i, item) in group.items.iter().enumerate() {
            let is_large = is_large(item);
            if i > 0 && (is_large || was_large) {
                self.line("");
            }
            was_large = is_large;
            self.item(item);
        }
    }

    fn item(&mut self, item: &Item) {
        self.comment("///", &item.docs);
        self.doubts(&item.doubts);
        match &item.kind {
            ItemKind::Handle(it) => self.handle(it),
            ItemKind::Struct(it) => self.structure(it),
            ItemKind::Enum(it) => self.foreign_enum(it),
            ItemKind::Const(it) => self.line(&format!("const {}: {}", it.name, ty(&it.ty))),
            ItemKind::Func(it) => self.line(&func(it)),
        }
    }

    fn handle(&mut self, it: &Handle) {
        let close = it.close.iter().map(|close| format!(" close: {close}"));
        self.line(&format!(
            "type {} = {}{}",
            it.name,
            quoted(&it.foreign),
            close.collect::<String>()
        ));
    }

    fn structure(&mut self, it: &Struct) {
        self.line(&format!("struct {} {{", it.name));
        self.indent += 2;
        for field in &it.fields {
            self.comment("///", &field.docs);
            let default = if field.can_leave_out { " = none" } else { "" };
            self.line(&format!("{}: {}{default}", field.name, ty(&field.ty)));
        }
        self.indent -= 2;
        self.line("}");
    }

    fn foreign_enum(&mut self, it: &ForeignEnum) {
        let foreign = |name: &str, foreign: &str| {
            if name == foreign {
                String::new()
            } else {
                format!(" = {}", quoted(foreign))
            }
        };
        let name = &it.name;
        self.line(&format!("enum {name}{} {{", foreign(name, &it.foreign)));
        self.indent += 2;
        for case in &it.cases {
            self.comment("///", &case.docs);
            let name = &case.name;
            self.line(&format!("case {name}{}", foreign(name, &case.foreign)));
        }
        self.indent -= 2;
        self.line("}");
    }

    /// The names that were left out, by reason: the reason with most names first.
    fn left_out(&mut self, all: &[LeftOut]) {
        if all.is_empty() {
            return;
        }
        let mut reasons: Vec<(&str, Vec<&str>)> = Vec::new();
        for it in all {
            match reasons.iter_mut().find(|(reason, _)| *reason == it.reason) {
                Some((_, names)) => names.push(&it.name),
                None => reasons.push((&it.reason, vec![&it.name])),
            }
        }
        reasons.sort_by_key(|(_, names)| std::cmp::Reverse(names.len()));
        self.line("");
        self.line("// Left out:");
        for (reason, names) in reasons {
            let shown = if names.len() > NAMES + 2 {
                NAMES
            } else {
                names.len()
            };
            let mut list: Vec<String> = names[..shown]
                .iter()
                .map(|name| format!("`{name}`"))
                .collect();
            if names.len() > shown {
                list.push(format!("and {} more", names.len() - shown));
            }
            self.comment(
                "//",
                &format!("- {reason}: {}", list.join(", ")).replace('\n', " "),
            );
        }
    }
}

/// Whether a declaration has more than one line, and empty lines around it. Constants with a few words each are a list.
fn is_large(item: &Item) -> bool {
    match item.kind {
        ItemKind::Struct(_) | ItemKind::Enum(_) => true,
        ItemKind::Const(_) if item.doubts.is_empty() => {
            item.docs.chars().count() > LINE || item.docs.contains('\n')
        }
        ItemKind::Func(ref it) if it.foreign.is_none() && func(it).chars().count() + 2 > CODE => {
            true
        }
        _ => !item.docs.is_empty() || !item.doubts.is_empty(),
    }
}

fn func(it: &Func) -> String {
    let (before, after) = match &it.effect {
        Effect::Pure => ("pure ", String::new()),
        Effect::Acts { needs, is_async } => {
            let needs = if needs.is_empty() {
                String::new()
            } else {
                format!(" needs {{ {} }}", needs.join(", "))
            };
            (if *is_async { "async " } else { "" }, needs)
        }
    };
    let params: Vec<String> = it.params.iter().map(param).collect();
    let result = if it.result == Type::Void {
        String::new()
    } else {
        format!(" -> {}", ty(&it.result))
    };
    let foreign = it
        .foreign
        .iter()
        .map(|foreign| format!(" = {}", quoted(foreign)));
    let foreign: String = foreign.collect();
    format!(
        "{before}func {}({}){result}{after}{foreign}",
        it.name,
        params.join(", ")
    )
}

fn param(it: &Param) -> String {
    let (before, after) = match it.pass {
        Pass::In => ("", ""),
        Pass::Optional => ("", " = none"),
        Pass::Empty => ("", " = \"\""),
        Pass::Out => ("out ", ""),
    };
    format!("{before}{}: {}{after}", it.name, ty(&it.ty))
}

/// A type as it is written.
pub fn ty(it: &Type) -> String {
    match it {
        Type::Void => "void".into(),
        Type::Bool => "bool".into(),
        Type::Int(int) => int.name().into(),
        Type::Float => "float".into(),
        Type::Float32 => "float32".into(),
        Type::Char => "char".into(),
        Type::String => "string".into(),
        Type::Bytes => "Bytes".into(),
        Type::Color => "Color".into(),
        Type::Dimension(dimension) => dimension.name().into(),
        Type::List(of) => format!("List<{}>", ty(of)),
        Type::Map(key, value) => format!("Map<{}, {}>", ty(key), ty(value)),
        Type::Set(of) => format!("Set<{}>", ty(of)),
        Type::Tuple(parts) => format!("({})", list(parts)),
        // Without parentheses, the `?` would belong to the result.
        Type::Optional(of) if matches!(**of, Type::Func(..)) => format!("({})?", ty(of)),
        Type::Optional(of) => format!("{}?", ty(of)),
        Type::Result(of) => format!("Result<{}, string>", ty(of)),
        Type::Func(params, result) => format!("({}) -> {}", list(params), ty(result)),
        Type::Named(name) => name.clone(),
    }
}

/// Whether a declaration needs `Bytes`, the only one of these types that has to be imported.
fn uses_bytes(library: &Library) -> bool {
    let items = library.groups.iter().flat_map(|group| &group.items);
    let mut items = items.chain(library.helpers.iter().map(|helper| &helper.item));
    items.any(|item| match &item.kind {
        ItemKind::Handle(_) | ItemKind::Enum(_) => false,
        ItemKind::Struct(it) => it.fields.iter().any(|field| has_bytes(&field.ty)),
        ItemKind::Const(it) => has_bytes(&it.ty),
        ItemKind::Func(it) => {
            has_bytes(&it.result) || it.params.iter().any(|param| has_bytes(&param.ty))
        }
    })
}

fn has_bytes(it: &Type) -> bool {
    match it {
        Type::Bytes => true,
        Type::List(of) | Type::Set(of) | Type::Optional(of) | Type::Result(of) => has_bytes(of),
        Type::Map(key, value) => has_bytes(key) || has_bytes(value),
        Type::Tuple(parts) => parts.iter().any(has_bytes),
        Type::Func(params, result) => has_bytes(result) || params.iter().any(has_bytes),
        _ => false,
    }
}

fn list(types: &[Type]) -> String {
    types.iter().map(ty).collect::<Vec<_>>().join(", ")
}

/// A string in quotes.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' | '$' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            // The syntax refuses strings that turn the text around and not back.
            c if c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') =>
            {
                _ = write!(out, "\\u{{{:x}}}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A line without characters that people don't see, or that turn the ones after them around: the text of a foreign
/// library could look like something else than it is.
fn visible(line: &str) -> String {
    let is_hidden = |c: char| {
        c.is_control() && c != '\t'
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    line.chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| if c == '\t' { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Const, Dimension, Field, Int};

    fn param(name: &str, ty: Type, pass: Pass) -> Param {
        Param {
            name: name.into(),
            ty,
            pass,
        }
    }

    fn func(name: &str, params: Vec<Param>, result: Type) -> Func {
        Func {
            name: name.into(),
            foreign: None,
            params,
            result,
            effect: Effect::UNKNOWN,
        }
    }

    fn group(title: Option<&str>, items: Vec<Item>) -> Group {
        Group {
            title: title.map(Into::into),
            items,
        }
    }

    fn constant(name: &str, ty: Type) -> Item {
        ItemKind::Const(Const {
            name: name.into(),
            ty,
        })
        .item()
    }

    /// Everything that the model can say for C.
    #[test]
    fn c() {
        let mut library = Library::new(Origin::C {
            header: "tiny.h".into(),
            link: vec!["tiny".into(), "m".into()],
        });
        library.docs = "Something tiny.\n\nIn two paragraphs.".into();
        library
            .doubts
            .push(Doubt::new("Is it `long`?", "It has 32 bits on Windows."));
        let handle = Type::Named("Tiny".into());
        let mut open = func(
            "tiny_open",
            vec![
                param("path", Type::String, Pass::In),
                param("db", handle.clone().optional(), Pass::Out),
            ],
            Type::Int(Int::Int32),
        );
        open.effect = Effect::Acts {
            needs: vec!["files".into(), "log".into()],
            is_async: true,
        };
        let mut half = func(
            "half_",
            vec![param("x", Type::Float32, Pass::In)],
            Type::Float,
        );
        half.effect = Effect::Pure;
        half.foreign = Some("half".into());
        library.groups = vec![
            group(
                None,
                vec![
                    ItemKind::Handle(Handle {
                        name: "Tiny".into(),
                        foreign: "tiny*".into(),
                        close: Some("tiny_close".into()),
                    })
                    .item()
                    .docs("An open thing."),
                    ItemKind::Handle(Handle {
                        name: "Callback".into(),
                        foreign: "void (*)(char *)".into(),
                        close: None,
                    })
                    .item(),
                ],
            ),
            group(Some("Flags."), vec![constant("A", Type::Int(Int::Uint32)), constant("B", Type::String)]),
            group(Some("Nothing."), Vec::new()),
            group(
                Some("Functions."),
                vec![
                    ItemKind::Func(open).item().docs("Opens it.\n- one\n- two").doubts([Doubt::new(
                        "Can `path` be null?",
                        "The header doesn't say so, and this text is long enough that it has to be broken somewhere, which is here.",
                    )]),
                    ItemKind::Func(func("tiny_close", vec![param("tiny", handle, Pass::In)], Type::Void)).item(),
                    ItemKind::Func(half).item(),
                ],
            ),
        ];
        let left_out = |name: &str, reason: &str| LeftOut {
            name: name.into(),
            reason: reason.into(),
        };
        library.left_out.push(left_out("one", "it is alone"));
        library
            .left_out
            .extend((0..20).map(|i| left_out(&format!("tiny_{i}"), "takes a function of C")));
        let wanted = r#"//! Something tiny.
//!
//! In two paragraphs.

// Check: Is it `long`? It has 32 bits on Windows.

export extern c "tiny.h" link "tiny" link "m" {
  /// An open thing.
  type Tiny = "tiny*" close: tiny_close

  type Callback = "void (*)(char *)"

  // Flags.
  const A: uint32
  const B: string

  // Functions.

  /// Opens it.
  /// - one
  /// - two
  // Check: Can `path` be null? The header doesn't say so, and this text is long enough that it has to be
  // broken somewhere, which is here.
  async func tiny_open(path: string, out db: Tiny?) -> int needs { files, log }

  func tiny_close(tiny: Tiny)
  pure func half_(x: float32) -> float = "half"
}

// Left out:
// - takes a function of C: `tiny_0`, `tiny_1`, `tiny_2`, `tiny_3`, `tiny_4`, `tiny_5`, and 14 more
// - it is alone: `one`
"#;
        assert_eq!(write(&library).unwrap(), wanted);
    }

    /// Everything that the model can say for JavaScript.
    #[test]
    fn js() {
        let mut library = Library::new(Origin::Js {
            package: "@tiny/js".into(),
            version: Some("0.3".into()),
        });
        library.enums.push(Enum {
            name: "Side".into(),
            cases: vec!["left".into(), "right".into()],
            docs: "Where it goes.".into(),
        });
        let event = Type::Func(vec![Type::Named("Event".into())], Box::new(Type::Void));
        let mut on = func(
            "chart_on",
            vec![
                param("side", Type::Named("Side".into()), Pass::In),
                param("listener", event.optional(), Pass::Optional),
            ],
            Type::Result(Box::new(Type::Void)),
        );
        on.foreign = Some("(side, listener) => { chart.on(`${side}`, \"x\\n\", listener) }".into());
        let pair = Type::Tuple(vec![Type::Dimension(Dimension::Duration), Type::Bytes]);
        let map = Type::Map(
            Box::new(Type::String),
            Box::new(Type::Set(Box::new(Type::Char))),
        );
        library.groups = vec![group(
            None,
            vec![
                ItemKind::Handle(Handle {
                    name: "Event".into(),
                    foreign: "Event".into(),
                    close: None,
                })
                .item(),
                ItemKind::Struct(Struct {
                    name: "Options".into(),
                    fields: vec![
                        Field {
                            name: "weekStartsOn".into(),
                            ty: Type::Float.optional(),
                            can_leave_out: true,
                            docs: "0 is Sunday.".into(),
                        },
                        Field {
                            name: "color".into(),
                            ty: Type::Color,
                            can_leave_out: false,
                            docs: String::new(),
                        },
                    ],
                })
                .item(),
                ItemKind::Func(on).item(),
                ItemKind::Func(func(
                    "read",
                    vec![param("pairs", pair.list(), Pass::In)],
                    map,
                ))
                .item(),
            ],
        )];
        let wanted = r#"import std.binary.{Bytes}

/// Where it goes.
export enum Side {
  case left
  case right
}

export extern js "@tiny/js" version "0.3" {
  type Event = "Event"

  struct Options {
    /// 0 is Sunday.
    weekStartsOn: float? = none
    color: Color
  }

  func chart_on(side: Side, listener: ((Event) -> void)? = none) -> Result<void, string> =
    "(side, listener) => { chart.on(`\${side}`, \"x\\n\", listener) }"
  func read(pairs: List<(Duration, Bytes)>) -> Map<string, Set<char>>
}
"#;
        assert_eq!(write(&library).unwrap(), wanted);
    }

    #[test]
    fn mistakes_are_refused() {
        let mut library = Library::new(Origin::C {
            header: "tiny.h".into(),
            link: Vec::new(),
        });
        library.groups = vec![group(None, vec![constant("A", Type::Void)])];
        assert!(
            write(&library)
                .unwrap_err()
                .contains("A: Void can't cross the border")
        );
    }

    #[test]
    fn hidden_characters() {
        let mut out = Writer::default();
        out.comment("///", "a\u{202e}b\r\tc\u{0}");
        assert_eq!(out.text, "/// ab c\n");
        assert_eq!(quoted("a\u{202e}b\u{1}"), "\"a\\u{202e}b\\u{1}\"");
    }
}
