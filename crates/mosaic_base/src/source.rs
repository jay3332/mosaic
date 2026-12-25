//! Source files and positions in them.

use std::fmt;
use std::ops::Deref;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// What the name of a file with code ends with. Both mean the same.
pub const ENDINGS: [&str; 2] = [".mos", ".mosaic"];

/// The name or path of a file with code without its ending, or `None` if it isn't one.
pub fn without_ending(name: &str) -> Option<&str> {
    ENDINGS.iter().find_map(|ending| name.strip_suffix(ending))
}

/// Whether this is the name or path of a file with code.
pub fn is_code(name: &str) -> bool {
    without_ending(name).is_some()
}

/// Whether this is the path of a file with code. A file whose whole name is an ending isn't one.
pub fn is_code_at(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| ENDINGS.iter().any(|ending| extension == &ending[1..]))
}

/// A file in a [`SourceMap`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct FileId(pub u32);

/// A byte range in one file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Span {
    /// The file.
    pub file: FileId,
    /// First byte.
    pub start: u32,
    /// One past the last byte.
    pub end: u32,
}

impl std::fmt::Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}..{}", self.file.0, self.start, self.end)
    }
}

impl Span {
    /// Makes a span.
    pub const fn new(file: FileId, start: u32, end: u32) -> Self {
        Self { file, start, end }
    }
    /// The smallest span covering both. Both must be in the same file.
    #[must_use]
    pub fn to(self, other: Self) -> Self {
        debug_assert_eq!(self.file, other.file);
        Self {
            file: self.file,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
    /// The empty span at the start.
    #[must_use]
    pub const fn at_start(self) -> Self {
        Self {
            end: self.start,
            ..self
        }
    }
    /// The empty span at the end.
    #[must_use]
    pub const fn at_end(self) -> Self {
        Self {
            start: self.end,
            ..self
        }
    }
    /// True when `offset` is inside or at either edge.
    pub const fn touches(self, offset: u32) -> bool {
        self.start <= offset && offset <= self.end
    }
    /// Length in bytes.
    pub const fn len(self) -> u32 {
        self.end - self.start
    }
    /// True when it covers nothing.
    pub const fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// A position for people: both numbers start at 1 and columns count characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub struct LineCol {
    /// Line, from 1.
    pub line: u32,
    /// Column in characters, from 1.
    pub col: u32,
}

/// The text of a file. Copies share it.
#[derive(Clone)]
pub enum Text {
    /// It is a part of this program, as the standard library is.
    Fixed(&'static str),
    /// It comes from elsewhere.
    Read(Arc<str>),
}

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        match self {
            Self::Fixed(text) => text,
            Self::Read(text) => text,
        }
    }
}
impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl Eq for Text {}
impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}
impl From<Arc<str>> for Text {
    fn from(text: Arc<str>) -> Self {
        Self::Read(text)
    }
}
impl From<String> for Text {
    fn from(text: String) -> Self {
        Self::Read(text.into())
    }
}
impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::Read(text.into())
    }
}
impl From<Text> for Arc<str> {
    fn from(text: Text) -> Self {
        match text {
            Text::Fixed(text) => text.into(),
            Text::Read(text) => text,
        }
    }
}

/// One source file.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Path as shown to people, relative to the package where possible.
    pub path: String,
    /// The whole text.
    pub text: Text,
    line_starts: OnceLock<Vec<u32>>,
}

impl SourceFile {
    /// Makes a file and indexes its lines.
    pub fn new(path: impl Into<String>, text: impl Into<Text>) -> Self {
        Self {
            path: path.into(),
            text: text.into(),
            line_starts: OnceLock::new(),
        }
    }
    fn line_starts(&self) -> &[u32] {
        self.line_starts.get_or_init(|| {
            let bytes = self.text.bytes().enumerate();
            let breaks = bytes.filter(|(_, b)| *b == b'\n');
            let mut starts = vec![0];
            starts.extend(breaks.map(|(i, _)| i as u32 + 1));
            starts.shrink_to_fit();
            starts
        })
    }
    /// Number of lines.
    pub fn line_count(&self) -> usize {
        self.line_starts().len()
    }
    /// The zero-based line holding `offset`.
    pub fn line_index(&self, offset: u32) -> usize {
        self.line_starts().partition_point(|s| *s <= offset) - 1
    }
    /// Byte offset where zero-based `line` starts.
    pub fn line_start(&self, line: usize) -> u32 {
        self.line_starts()[line]
    }
    /// The text of zero-based `line`, without its line break.
    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_start(line) as usize;
        let end = self.line_starts().get(line + 1);
        let end = end.map_or(self.text.len(), |e| *e as usize);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }
    /// Line and column of `offset`.
    pub fn line_col(&self, offset: u32) -> LineCol {
        let offset = offset.min(self.text.len() as u32);
        let line = self.line_index(offset);
        let start = self.line_start(line) as usize;
        let mut end = offset as usize;
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        LineCol {
            line: line as u32 + 1,
            col: self.text[start..end].chars().count() as u32 + 1,
        }
    }
}

/// Every file in a compilation. Copies share the files.
#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<Arc<SourceFile>>,
}

impl SourceMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds a file.
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<Text>) -> FileId {
        self.files.push(Arc::new(SourceFile::new(path, text)));
        FileId(self.files.len() as u32 - 1)
    }
    /// Replaces the text of a file.
    pub fn update(&mut self, id: FileId, text: impl Into<Text>) {
        let file = &mut self.files[id.0 as usize];
        *file = Arc::new(SourceFile::new(&*file.path, text));
    }
    /// A file.
    pub fn file(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }
    /// Finds a file by its shown path.
    pub fn find(&self, path: &str) -> Option<FileId> {
        self.files
            .iter()
            .position(|f| f.path == path)
            .map(|i| FileId(i as u32))
    }
    /// Every file.
    pub fn iter(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files
            .iter()
            .enumerate()
            .map(|(i, f)| (FileId(i as u32), &**f))
    }
    /// The text a span covers.
    pub fn slice(&self, span: Span) -> &str {
        &self.file(span.file).text[span.start as usize..span.end as usize]
    }
    /// `path:line:col` of the start of a span.
    pub fn locate(&self, span: Span) -> String {
        let file = self.file(span.file);
        let at = file.line_col(span.start);
        format!("{}:{}:{}", file.path, at.line, at.col)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings() {
        assert_eq!(without_ending("cards/a.mos"), Some("cards/a"));
        assert_eq!(without_ending("cards/a.mosaic"), Some("cards/a"));
        for name in ["a", "mosaic.toml", "a.mosa", "mosaic", "a.mos.txt"] {
            assert!(!is_code(name) && !is_code_at(Path::new(name)), "{name}");
        }
        for name in ["a.mos", "b/a.b.mosaic"] {
            assert!(is_code(name) && is_code_at(Path::new(name)), "{name}");
        }
        assert!(!is_code_at(Path::new("a/.mos")));
    }

    #[test]
    fn lines_and_columns() {
        let file = SourceFile::new("a.mos", "ab\ncdé f\n");
        assert_eq!(file.line_col(0), LineCol { line: 1, col: 1 });
        assert_eq!(file.line_col(3), LineCol { line: 2, col: 1 });
        assert_eq!(file.line_col(8), LineCol { line: 2, col: 5 });
        assert_eq!(file.line_text(1), "cdé f");
        assert_eq!(file.line_col(100), LineCol { line: 3, col: 1 });
    }
}
