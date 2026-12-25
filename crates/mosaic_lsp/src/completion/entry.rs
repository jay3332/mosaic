//! One line in the list of an editor.

use mosaic_base::json::Json;
use mosaic_base::source::SourceFile;
use mosaic_base::{Span, obj};
use mosaic_check::{ChoiceKind, DefinitionId, Origin};
use mosaic_ir::const_intrinsics::color::color_hex;
use mosaic_tools::files::{line_break, with_breaks};

use crate::protocol::{Client, range, text_edit};

/// The numbers that the protocol has for kinds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Method = 2,
    Function = 3,
    Field = 5,
    Variable = 6,
    Class = 7,
    Interface = 8,
    Module = 9,
    Property = 10,
    Value = 12,
    Enum = 13,
    Keyword = 14,
    Color = 16,
    Folder = 19,
    EnumMember = 20,
    Constant = 21,
    Struct = 22,
    Event = 23,
    TypeParameter = 25,
}

impl Kind {
    /// The kind of something that the checker offers.
    pub fn of(kind: ChoiceKind, origin: Origin) -> Self {
        match kind {
            ChoiceKind::Type if origin == Origin::Local => Self::TypeParameter,
            ChoiceKind::Variable | ChoiceKind::State => Self::Variable,
            ChoiceKind::Property | ChoiceKind::Computed | ChoiceKind::Token => Self::Property,
            ChoiceKind::Event => Self::Event,
            ChoiceKind::Field => Self::Field,
            ChoiceKind::Func if origin == Origin::Member => Self::Method,
            ChoiceKind::Func => Self::Function,
            ChoiceKind::Case { .. } => Self::EnumMember,
            ChoiceKind::Const => Self::Constant,
            ChoiceKind::Type => Self::Struct,
            ChoiceKind::Trait => Self::Interface,
            ChoiceKind::Module | ChoiceKind::Service | ChoiceKind::Context | ChoiceKind::Group => {
                Self::Module
            }
            ChoiceKind::Component | ChoiceKind::Other => Self::Class,
            ChoiceKind::Fact => Self::Value,
        }
    }
}

/// Something that can be inserted.
#[derive(Clone, Debug)]
pub struct Entry {
    /// What the list shows, and what is typed to find it.
    pub label: String,
    /// The text that is typed to find it, if that isn't the label.
    pub filter: Option<String>,
    pub kind: Kind,
    /// Its type, or a few words.
    pub detail: String,
    /// What is inserted, with `$0` where the cursor comes.
    pub insert: String,
    /// The lower, the earlier.
    pub rank: i32,
    /// It has a name in the place, but hardly anybody wants it there. It comes last, however well it fits what is typed.
    pub is_unlikely: bool,
    /// Its documentation comes from here, when somebody looks at it.
    pub definition: Option<DefinitionId>,
    /// Documentation that is there already, as Markdown.
    pub docs: Option<String>,
    /// Its color, for a color.
    pub color: Option<u32>,
    /// The import that it needs, as a place in the document with a text for it, and what is imported.
    pub import: Option<(Span, String, String)>,
}

impl Entry {
    /// Something that is inserted as it is shown.
    pub fn new(label: impl Into<String>, kind: Kind, rank: i32) -> Self {
        let label = label.into();
        Self {
            insert: label.clone(),
            label,
            filter: None,
            kind,
            detail: String::new(),
            rank,
            is_unlikely: false,
            definition: None,
            docs: None,
            color: None,
            import: None,
        }
    }

    /// The text that has to match what is typed.
    pub fn searched(&self) -> &str {
        self.filter.as_deref().unwrap_or(&self.label)
    }

    /// The form of the protocol. `at` is the place of the word in the document, of which `typed` is what stands before the cursor.
    pub fn json(
        self,
        client: &Client,
        file: &SourceFile,
        word: Span,
        typed: Span,
        order: usize,
        data: impl Fn(DefinitionId) -> Json,
    ) -> Json {
        let mut insert = self.insert;
        let mut is_snippet = false;
        if let Some(at) = insert.find("$0") {
            if client.snippets && at + 2 < insert.len() {
                is_snippet = true;
            } else {
                insert.truncate(at);
                if !client.snippets && insert.ends_with(['(', '{', '<', '"']) {
                    insert.pop();
                }
            }
        }
        let insert = with_breaks(&insert, line_break(&file.text));
        let edit = match client.insert_replace {
            true => obj! {
                "newText" => insert,
                "insert" => range(file, typed),
                "replace" => range(file, word),
            },
            false => text_edit(file, typed, &insert),
        };
        let mut out = obj! {
            "label" => self.label,
            "kind" => self.kind as u32,
            "sortText" => format!("{order:05}"),
            "textEdit" => edit,
        };
        let Json::Obj(fields) = &mut out else {
            unreachable!("it was made from fields")
        };
        let mut add = |key: &str, value: Json| fields.push((key.into(), value));
        if let Some(filter) = self.filter {
            add("filterText", filter.into());
        }
        if is_snippet {
            add("insertTextFormat", 2.into());
        }
        if !self.detail.is_empty() {
            match client.label_details {
                true => add("labelDetails", obj! { "description" => self.detail }),
                false => add("detail", self.detail.into()),
            }
        }
        if let Some((at, text, path)) = self.import {
            add(
                "additionalTextEdits",
                vec![text_edit(file, at, &text)].into(),
            );
            add("detail", format!("import from {path}").into());
        }
        // Editors make a square of this color if it is the whole documentation.
        if let Some(color) = self.color {
            add("documentation", color_hex(color).into());
        } else if let Some(docs) = self.docs {
            add("documentation", crate::protocol::markdown(docs));
        } else if let Some(definition) = self.definition {
            add("data", data(definition));
        }
        out
    }
}
