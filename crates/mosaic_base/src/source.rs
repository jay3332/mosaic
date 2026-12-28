//! Source files and positions in them.

use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, OnceLock};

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

/// One source file.
#[derive(Debug, Clone)]
pub struct SourceFile {
    /// Path as shown to people, relative to the package where possible.
    pub path: String,
    /// The whole text.
    pub text: Arc<str>,
    line_starts: Vec<u32>,
}

impl SourceFile {
    /// Makes a file and indexes its lines.
    pub fn new(path: impl Into<String>, text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];
        line_starts.extend(
            text.bytes()
                .enumerate()
                .filter(|(_, b)| *b == b'\n')
                .map(|(i, _)| i as u32 + 1),
        );
        Self {
            path: path.into(),
            text,
            line_starts,
        }
    }
    /// Number of lines.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }
    /// The zero-based line holding `offset`.
    pub fn line_index(&self, offset: u32) -> usize {
        self.line_starts.partition_point(|s| *s <= offset) - 1
    }
    /// Byte offset where zero-based `line` starts.
    pub fn line_start(&self, line: usize) -> u32 {
        self.line_starts[line]
    }
    /// The text of zero-based `line`, without its line break.
    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line] as usize;
        let end = self
            .line_starts
            .get(line + 1)
            .map_or(self.text.len(), |e| *e as usize);
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }
    /// Line and column of `offset`.
    pub fn line_col(&self, offset: u32) -> LineCol {
        let offset = offset.min(self.text.len() as u32);
        let line = self.line_index(offset);
        let start = self.line_starts[line] as usize;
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

/// Every file in a compilation.
#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
    /// Shared with the copies of this map, so that a message of one of them can be shown with another.
    found: Arc<Found>,
}

/// The files of [`SourceMap::add_found`]. They stay where they are, so others can keep looking at them while one is added: the chunk `n` has
/// places for `2ⁿ` of them.
#[derive(Debug, Default)]
pub struct Found {
    chunks: [OnceLock<Box<[OnceLock<FoundFile>]>>; 24],
}

#[derive(Debug)]
struct FoundFile {
    file: SourceFile,
    place: Option<PathBuf>,
}

/// The number of the first file that was found.
const FIRST_FOUND: u32 = 1 << 31;

impl Found {
    fn slot(&self, at: u32) -> &OnceLock<FoundFile> {
        let chunk = (at + 1).ilog2();
        let files = self.chunks[chunk as usize]
            .get_or_init(|| (0..1 << chunk).map(|_| OnceLock::new()).collect());
        &files[(at + 1 - (1 << chunk)) as usize]
    }

    fn get(&self, id: FileId) -> Option<&FoundFile> {
        self.slot(id.0.checked_sub(FIRST_FOUND)?).get()
    }

    /// How long all texts are.
    fn size(&self) -> usize {
        let files = (0..).map_while(|at| self.slot(at).get());
        files.map(|found| found.file.text.len()).sum()
    }
}

/// How many bytes of files that were found are kept while they change.
const MOST_FOUND: usize = 50_000_000;

impl SourceMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }
    /// Adds a file.
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<Arc<str>>) -> FileId {
        self.files.push(SourceFile::new(path, text));
        FileId(self.files.len() as u32 - 1)
    }
    /// Replaces the text of a file.
    pub fn update(&mut self, id: FileId, text: impl Into<Arc<str>>) {
        let path = std::mem::take(&mut self.files[id.0 as usize].path);
        self.files[id.0 as usize] = SourceFile::new(path, text);
    }
    /// Adds a file that was found while the others were checked, such as one with data that a program is made of. It has no part in
    /// [`Self::iter`]. The same text at the same path is the same file, however often it is found.
    ///
    /// `place` is where it is on this machine, if it is there.
    pub fn add_found(&self, path: &str, text: &str, place: Option<&Path>) -> FileId {
        let is_same = |other: &FoundFile| other.file.path == path && *other.file.text == *text;
        let mut at = 0;
        loop {
            let slot = self.found.slot(at);
            let known = slot.get_or_init(|| FoundFile {
                file: SourceFile::new(path, text),
                place: place.map(Path::to_owned),
            });
            if is_same(known) {
                return FileId(FIRST_FOUND + at);
            }
            at += 1;
        }
    }
    /// Whether this is one of [`Self::add_found`].
    pub fn is_found(id: FileId) -> bool {
        id.0 >= FIRST_FOUND
    }
    /// Where a file of [`Self::add_found`] is on this machine.
    pub fn place_of_found(&self, id: FileId) -> Option<&Path> {
        self.found.get(id)?.place.as_deref()
    }
    /// The files that were found, for a map that comes after this one.
    pub fn found(&self) -> Arc<Found> {
        self.found.clone()
    }
    /// Goes on with the files that a map before this one has found, so that their ids stay right. If they have become too many, it begins
    /// anew.
    pub fn go_on_with(&mut self, found: Arc<Found>) {
        self.found = if found.size() > MOST_FOUND {
            Arc::default()
        } else {
            found
        };
    }
    /// A file. One that was found and is forgotten by now is empty.
    pub fn file(&self, id: FileId) -> &SourceFile {
        static FORGOTTEN: LazyLock<SourceFile> = LazyLock::new(|| SourceFile::new("", ""));
        if !Self::is_found(id) {
            return &self.files[id.0 as usize];
        }
        self.found.get(id).map_or(&FORGOTTEN, |found| &found.file)
    }
    /// Finds a file by its shown path.
    pub fn find(&self, path: &str) -> Option<FileId> {
        self.files
            .iter()
            .position(|f| f.path == path)
            .map(|i| FileId(i as u32))
    }
    /// Every file that was added, without those that were [found](Self::add_found).
    pub fn iter(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files
            .iter()
            .enumerate()
            .map(|(i, f)| (FileId(i as u32), f))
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
    fn files_that_are_found() {
        let mut map = SourceMap::new();
        let main = map.add("main.mos", "main");
        let other = map.clone();
        let ids: Vec<FileId> = (0..20)
            .map(|i| map.add_found(&format!("{i}.json"), "[]", None))
            .collect();
        assert_eq!(map.add_found("7.json", "[]", None), ids[7]);
        let changed = map.add_found("7.json", "[1]", Some(Path::new("/7.json")));
        assert!(!ids.contains(&changed));
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(map.file(*id).path, format!("{i}.json"));
        }
        assert_eq!(other.locate(Span::new(changed, 1, 2)), "7.json:1:2");
        assert_eq!(other.place_of_found(changed), Some(Path::new("/7.json")));
        assert_eq!(other.place_of_found(main), None);
        assert_eq!(
            (map.file(main).path.as_str(), map.iter().count()),
            ("main.mos", 1)
        );
        assert!(SourceMap::is_found(changed) && !SourceMap::is_found(main));
        // Another map can go on with them, but not for ever.
        let mut next = SourceMap::new();
        assert_eq!(next.file(changed).path, "");
        next.go_on_with(map.found());
        assert_eq!(next.file(changed).path, "7.json");
        next.add_found("large.json", &" ".repeat(MOST_FOUND), None);
        next.go_on_with(next.found());
        assert_eq!(next.add_found("a.json", "", None), ids[0]);
        assert_eq!(other.file(ids[0]).path, "0.json");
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
