//! How something is declared, in the words of the source.

use mosaic_base::Span;
use mosaic_check::{Definition, DefinitionId, DefinitionKind, Project};
use mosaic_syntax::ast::{Item, ItemKind, MemberKind};
use mosaic_tools::declarations::{Declaration, Kind, Part, PartKind, declarations};

use crate::analysis::Analysis;
use crate::walk::{Node, path_to};

/// More parts of a declaration aren't shown at once.
const MOST_PARTS: usize = 16;

/// Default values that are longer than this are left out: they would hide the rest.
const LONGEST: usize = 24;

/// The keyword that a member of a component or service is declared with, or `token` for one of a theme.
pub fn member_word(project: &Project, name: Span) -> Option<&'static str> {
    let path = path_to(&project.parsed(name.file).module, name)?;
    if matches!(path.iter().nth_back(1), Some(Node::ThemeEntry(_))) {
        return Some("token");
    }
    // The name stands directly in the member, or in the parameter or constant that it consists of.
    let around = path.iter().rev().skip(1).take(2);
    let mut members = around.filter_map(|node| match node {
        Node::Member(member) => Some(&member.kind),
        _ => None,
    });
    Some(match members.next()? {
        MemberKind::Property(_) => "property",
        MemberKind::Event { .. } => "event",
        MemberKind::State(_) => "state",
        MemberKind::Computed { is_async, .. } => match is_async {
            true => "async computed",
            false => "computed",
        },
        MemberKind::Open { is_computed, .. } => match is_computed {
            true => "computed",
            false => "state",
        },
        MemberKind::Func(_) => "func",
        _ => return None,
    })
}

/// Whether a name is that of a phase of a gesture.
pub fn is_phase(project: &Project, name: Span) -> bool {
    let item = item_at(&project.parsed(name.file).module.items, name.start);
    match item.map(|item| &item.kind) {
        Some(ItemKind::Gesture(it)) => it.phases.iter().any(|phase| phase.name.span == name),
        _ => false,
    }
}

/// The declaration of something in a module, or of the module's item that has it as a part.
pub fn declaration(project: &Project, name: Span) -> Option<Declaration> {
    let module = &project.parsed(name.file).module;
    let item = item_at(&module.items, name.start)?;
    // Only this item: a module can be long.
    let module = mosaic_syntax::ast::Module {
        items: vec![item.clone()],
        docs: None,
        annotations: Vec::new(),
        has_fixed: false,
    };
    let found = declarations(project.sources(), name.file, &module);
    found.into_iter().find(|declaration| {
        declaration.span == name || declaration.parts.iter().any(|part| part.span == name)
    })
}

/// A default value where there is little room for it.
pub fn short(value: &str) -> &str {
    match value.len() <= LONGEST && !value.contains('\n') {
        true => value,
        false => "…",
    }
}

/// The value of a parameter, property or field that is left out.
pub fn default_of(project: &Project, name: Span) -> Option<Span> {
    let module = &project.parsed(name.file).module;
    if let ItemKind::Struct(it) = &item_at(&module.items, name.start)?.kind
        && let Some(field) = it.fields.iter().find(|field| field.name.span == name)
    {
        return field.default.as_ref().map(|value| value.span);
    }
    let path = path_to(module, name)?;
    path.iter().rev().find_map(|node| match node {
        Node::Param(param) => Some(param.default.as_ref()?.span),
        _ => None,
    })
}

/// The item around a position.
pub fn item_at(items: &[Item], offset: u32) -> Option<&Item> {
    let after = items.partition_point(|item| item.span.start <= offset);
    let item = items[..after].last()?;
    (offset <= item.span.end).then_some(item)
}

/// A part of a declaration as it would be declared.
pub fn part_text(of: Kind, part: &Part) -> String {
    let word = match (of, part.kind) {
        (Kind::Component, PartKind::Property) => "property ",
        (_, PartKind::Event) => return format!("event {}", part.text.trim_start_matches("on ")),
        (_, PartKind::Case) => "case ",
        (_, PartKind::State) => "state ",
        (_, PartKind::Computed) => "computed ",
        (_, PartKind::Const) => "const ",
        (_, PartKind::Type) => "type ",
        _ => "",
    };
    // Some texts have the word already.
    match part.text.starts_with(word) {
        true => part.text.clone(),
        false => format!("{word}{}", part.text),
    }
}

/// How a definition is written, for people who want to know what it is.
pub fn signature(analysis: &Analysis, id: DefinitionId) -> String {
    let definition = analysis.definition(id);
    let index = analysis.index();
    let project = &analysis.project;
    let program = &analysis.checked.program;
    let plain = index.signature(program, id);
    match definition.kind {
        DefinitionKind::Struct
        | DefinitionKind::Enum
        | DefinitionKind::Trait
        | DefinitionKind::Component
        | DefinitionKind::Service
        | DefinitionKind::Other
        | DefinitionKind::Opaque => {
            let found = declaration(project, definition.span);
            let Some(found) = found.filter(|d| d.span == definition.span) else {
                return plain;
            };
            whole(&found)
        }
        DefinitionKind::Func
        | DefinitionKind::Refinement
        | DefinitionKind::Const
        | DefinitionKind::Alias => match declaration(project, definition.span) {
            Some(found) if found.span == definition.span => typed(&found.head, &plain),
            Some(found) => part_or(&found, definition, plain),
            None => plain,
        },
        DefinitionKind::Field | DefinitionKind::Case | DefinitionKind::Computed => {
            match declaration(project, definition.span) {
                Some(found) => part_or(&found, definition, plain),
                None => plain,
            }
        }
        DefinitionKind::Cell => {
            if is_phase(project, definition.span) {
                return format!("when {plain}");
            }
            let word = member_word(project, definition.span).unwrap_or_default();
            if word == "event" {
                let event = analysis.text(line_of(analysis, definition.span)).trim();
                return event.trim_end_matches([';', '}']).trim_end().to_owned();
            }
            if word == "token" {
                return match declaration(project, definition.span) {
                    Some(found) => part_or(&found, definition, plain),
                    None => plain,
                };
            }
            // Without a word it is what a gesture, layout or drawing is made with.
            let has_default = matches!(word, "property" | "");
            let default = default_of(project, definition.span).filter(|_| has_default);
            let default = default.map(|span| format!(" = {}", short(analysis.text(span))));
            let default = default.unwrap_or_default();
            format!("{word} {plain}{default}").trim_start().to_owned()
        }
        DefinitionKind::Param
        | DefinitionKind::TypeParam
        | DefinitionKind::Context
        | DefinitionKind::Let
        | DefinitionKind::Var
        | DefinitionKind::Module => plain,
    }
}

/// `const a = 1` with its type, if the source leaves that out.
fn typed(head: &str, plain: &str) -> String {
    match head.split_once(" = ") {
        Some((start, value)) if !start.contains(": ") && plain.starts_with("const") => {
            format!("{plain} = {value}")
        }
        _ => head.to_owned(),
    }
}

fn part_or(found: &Declaration, definition: &Definition, plain: String) -> String {
    let mut parts = found.parts.iter();
    let part = parts.find(|part| part.span == definition.span);
    part.map_or(plain, |part| part_text(found.kind, part))
}

/// The line on which something is, without comments after it.
fn line_of(analysis: &Analysis, span: Span) -> Span {
    let file = analysis.source(span.file);
    let line = file.line_index(span.start);
    let start = file.line_start(line);
    let end = start + file.line_text(line).len() as u32;
    let comments = &analysis.project.parsed(span.file).comments;
    let after = comments.iter().map(|comment| comment.span.start);
    let mut after = after.filter(|at| (span.end..end).contains(at));
    Span::new(span.file, start, after.next().unwrap_or(end))
}

fn whole(found: &Declaration) -> String {
    let mut out = found.head.clone();
    // Some take their settings as parameters.
    let has_params = ["gesture ", "layout ", "draw "];
    let has_params = has_params.iter().any(|word| found.head.starts_with(word));
    let is_param = |part: &&Part| has_params && part.kind == PartKind::Property;
    let (params, parts): (Vec<&Part>, Vec<&Part>) = found.parts.iter().partition(is_param);
    if !params.is_empty() {
        let params: Vec<&str> = params.iter().map(|part| part.text.as_str()).collect();
        out.push_str(&format!("({})", params.join(", ")));
    }
    if parts.is_empty() {
        return out;
    }
    out.push_str(" {");
    for part in parts.iter().take(MOST_PARTS) {
        out.push_str("\n  ");
        out.push_str(&part_text(found.kind, part));
    }
    if parts.len() > MOST_PARTS {
        out.push_str("\n  …");
    }
    out.push_str("\n}");
    out
}

/// The documentation of a definition. Parameters have theirs in that of their function, if at all.
pub fn docs(analysis: &Analysis, id: DefinitionId) -> &str {
    let definition = analysis.definition(id);
    let docs = match definition.docs.as_deref() {
        Some(docs) => docs,
        None if analysis.project.is_std(definition.span.file) => above(analysis, definition.span),
        None => "",
    };
    docs.trim()
}

/// The line that describes an icon. Checks leave these lines out, see `mosaic_check::icons`.
fn above(analysis: &Analysis, name: Span) -> &str {
    let before = &analysis.source(name.file).text[..name.start as usize];
    let line = before.lines().rev().nth(1).unwrap_or_default();
    line.trim_start().strip_prefix("///").unwrap_or_default()
}

/// What an item is called and where, for items that have a name.
pub fn name_of(item: &Item) -> Option<mosaic_syntax::ast::Ident> {
    Some(match &item.kind {
        ItemKind::Const(x) => x.name,
        ItemKind::Func(x) => x.name,
        ItemKind::Struct(x) => x.name,
        ItemKind::Enum(x) => x.name,
        ItemKind::Alias(x) => x.name,
        ItemKind::Trait(x) => x.name,
        ItemKind::IntrinsicType(name, _) => *name,
        ItemKind::Component(x) => x.name,
        ItemKind::Template(x) => x.name,
        ItemKind::Theme(x) => x.name,
        ItemKind::Context(x) => x.name,
        ItemKind::Service(x) => x.name,
        ItemKind::Layout(x) | ItemKind::Draw(x) => x.name,
        ItemKind::Gesture(x) => x.name,
        ItemKind::Platform(x) => x.name,
        ItemKind::Kernel(x) => x.name,
        ItemKind::App(x) => x.name,
        ItemKind::Import(_)
        | ItemKind::Extend(_)
        | ItemKind::Extern(_)
        | ItemKind::Test(_)
        | ItemKind::Explore(_) => return None,
    })
}
