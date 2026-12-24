//! A question about a document, with what its answer is made from.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mosaic_base::json::Json;
use mosaic_base::source::SourceFile;
use mosaic_base::{FileId, Span, obj};
use mosaic_check::Project;
use mosaic_syntax::Parsed;
use mosaic_tools::position::from_editor;

use crate::packages::{Package, Packages, Target};
use crate::protocol::{Client, Problem, range, read_position};

/// What a request asks, and about what.
pub struct Question<'a> {
    /// What the client can do.
    pub client: &'a Client,
    /// All packages.
    pub packages: &'a Packages,
    /// The document in its package.
    pub target: Target,
    /// The files as they are now.
    pub project: Arc<Project>,
    /// The parameters of the request.
    pub params: &'a Json,
    /// Nobody waits any more when this is true.
    pub stop: &'a AtomicBool,
}

impl Question<'_> {
    /// The document.
    pub fn file(&self) -> FileId {
        self.target.file
    }

    /// The package of the document.
    pub fn package(&self) -> &Package {
        self.packages.of(self.target)
    }

    /// The document with its text.
    pub fn source(&self) -> &SourceFile {
        self.project.sources().file(self.file())
    }

    /// Its text.
    pub fn text(&self) -> &str {
        &self.source().text
    }

    /// Its syntax tree and tokens.
    pub fn parsed(&self) -> &Parsed {
        self.project.parsed(self.file())
    }

    /// The position that the request is about, in bytes.
    pub fn offset(&self) -> Result<u32, Problem> {
        let position = self.params.get("position").unwrap_or(&Json::Null);
        Ok(from_editor(self.source(), read_position(position)?))
    }

    /// The range that the request is about, or the whole document.
    pub fn span(&self) -> Result<Span, Problem> {
        match self.params.get("range") {
            Some(range) => crate::protocol::read_range(range, self.source(), self.file()),
            None => Ok(Span::new(self.file(), 0, self.text().len() as u32)),
        }
    }

    /// Where a span is, for the client. `None` for files that it can't open.
    pub fn location(&self, span: Span) -> Option<Json> {
        let uri = self.packages.uri(self.package(), span.file)?;
        let file = self.project.sources().file(span.file);
        Some(obj! { "uri" => uri, "range" => range(file, span) })
    }

    /// Ends the work if nobody waits for it.
    pub fn go_on(&self) -> Result<(), Problem> {
        match self.stop.load(Ordering::Relaxed) {
            true => Err(Problem::Canceled),
            false => Ok(()),
        }
    }
}
