//! The words of the protocol: positions, problems, and what a client can do.

use mosaic_base::json::Json;
use mosaic_base::source::SourceFile;
use mosaic_base::{FileId, Span, obj};
use mosaic_tools::files::{line_break, with_breaks};
use mosaic_tools::position::{self, EditorPosition};

/// What a request gives.
pub type Reply = Result<Json, Problem>;

/// Why a request has no answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    /// The client hasn't said yet who it is.
    TooEarly,
    /// Nobody waits for the answer any more.
    Canceled,
    /// The document has changed, so the answer would be wrong.
    Changed,
    /// The request makes no sense.
    Invalid(String),
    /// It makes no sense at this time.
    Misplaced(String),
    /// There is no such request.
    Unknown(String),
    /// It can't be done, for a reason that the user should read.
    Refused(String),
}

impl Problem {
    /// The error that the client gets.
    pub fn json(&self) -> Json {
        let (code, message) = match self {
            Self::TooEarly => (-32002, "`initialize` comes first"),
            Self::Canceled => (-32800, "canceled"),
            Self::Changed => (-32801, "the document has changed"),
            Self::Invalid(message) => (-32602, message.as_str()),
            Self::Misplaced(message) => (-32600, message.as_str()),
            Self::Unknown(message) => (-32601, message.as_str()),
            Self::Refused(message) => (-32803, message.as_str()),
        };
        obj! { "code" => code, "message" => message }
    }
}

/// What the client can do, as far as it matters.
#[derive(Clone, Debug, Default)]
pub struct Client {
    /// Completion can put the cursor into what it inserts.
    pub snippets: bool,
    /// Completion can replace the word after the cursor, or leave it.
    pub insert_replace: bool,
    /// Completion can show types beside the names.
    pub label_details: bool,
    /// Requests that are sent again when a document has changed in the meantime.
    pub retried: Vec<String>,
    /// Whether it can ask for texts of documents that aren't on the disk.
    pub documents_of_server: bool,
    /// It wants to hear when colors or hints are out of date.
    pub refresh_tokens: bool,
    /// The same for inlay hints.
    pub refresh_hints: bool,
    /// Diagnostics can point to other places.
    pub related_information: bool,
    /// Folding works with whole lines only.
    pub whole_lines: bool,
    /// Symbols can be inside of others.
    pub nested_symbols: bool,
    /// Definitions can say which part of the text was clicked.
    pub links: bool,
    /// A rename can ask what is under the cursor.
    pub prepare_rename: bool,
    /// Files can be watched for the server.
    pub watches_files: bool,
    /// Also those outside of the folders that are open, by a pattern that says from where it counts.
    pub watches_elsewhere: bool,
}

impl Client {
    /// Reads the capabilities in the parameters of `initialize`.
    pub fn new(capabilities: &Json) -> Self {
        let is = |path: &str| capabilities.at(path).and_then(Json::as_bool) == Some(true);
        let retried = capabilities.at("general.staleRequestSupport.retryOnContentModified");
        let retried = retried.and_then(Json::as_arr).unwrap_or_default();
        Self {
            snippets: is("textDocument.completion.completionItem.snippetSupport"),
            insert_replace: is("textDocument.completion.completionItem.insertReplaceSupport"),
            label_details: is("textDocument.completion.completionItem.labelDetailsSupport"),
            retried: retried
                .iter()
                .filter_map(|method| method.as_str().map(str::to_owned))
                .collect(),
            documents_of_server: capabilities.at("workspace.textDocumentContent").is_some(),
            refresh_tokens: is("workspace.semanticTokens.refreshSupport"),
            refresh_hints: is("workspace.inlayHint.refreshSupport"),
            related_information: is("textDocument.publishDiagnostics.relatedInformation"),
            whole_lines: is("textDocument.foldingRange.lineFoldingOnly"),
            nested_symbols: is("textDocument.documentSymbol.hierarchicalDocumentSymbolSupport"),
            links: is("textDocument.definition.linkSupport"),
            prepare_rename: is("textDocument.rename.prepareSupport"),
            watches_files: is("workspace.didChangeWatchedFiles.dynamicRegistration"),
            watches_elsewhere: is("workspace.didChangeWatchedFiles.relativePatternSupport"),
        }
    }
}

/// A position for the client.
pub fn position(at: EditorPosition) -> Json {
    obj! { "line" => at.line, "character" => at.character }
}

/// The range of a place in a file.
pub fn range(file: &SourceFile, span: Span) -> Json {
    let (start, end) = position::range(file, span);
    obj! { "start" => position(start), "end" => position(end) }
}

/// Reads a position.
pub fn read_position(json: &Json) -> Result<EditorPosition, Problem> {
    let number = |key: &str| {
        let number = json.get(key).and_then(Json::as_i64);
        number.map(|n| n.clamp(0, i64::from(u32::MAX)) as u32)
    };
    match (number("line"), number("character")) {
        (Some(line), Some(character)) => Ok(EditorPosition { line, character }),
        _ => Err(Problem::Invalid(
            "a position needs `line` and `character`".into(),
        )),
    }
}

/// Reads a range as a place in a file.
pub fn read_range(json: &Json, file: &SourceFile, id: FileId) -> Result<Span, Problem> {
    let end = |key: &str| {
        let position = json.get(key).unwrap_or(&Json::Null);
        read_position(position)
    };
    Ok(position::span(file, id, end("start")?, end("end")?))
}

/// The edit that puts a text in the place of another, with the line breaks of the file.
pub fn text_edit(file: &SourceFile, span: Span, text: &str) -> Json {
    exact_edit(file, span, &with_breaks(text, line_break(&file.text)))
}

/// The edit that puts a text in the place of another as it is, for one that has the line breaks of the file already. It can
/// begin in the middle of one.
pub fn exact_edit(file: &SourceFile, span: Span, text: &str) -> Json {
    obj! { "range" => range(file, span), "newText" => text }
}

/// The address in `textDocument.uri`.
pub fn uri(params: &Json) -> Result<&str, Problem> {
    params
        .at("textDocument.uri")
        .and_then(Json::as_str)
        .ok_or_else(|| Problem::Invalid("the request needs `textDocument.uri`".into()))
}

/// Text that is shown as Markdown.
pub fn markdown(text: impl Into<String>) -> Json {
    obj! { "kind" => "markdown", "value" => text.into() }
}
