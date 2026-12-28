//! Imports: one block at the top, sorted, with one import for each module.

use mosaic_base::Span;

use super::doc::{After, Before, Doc};
use super::walk::Walker;
use crate::ast::{Import, ImportName, Item, ItemKind};
use crate::token::{Comment, CommentKind, Token, TokenKind};

/// The imports of a file, and everything else in it.
pub(super) struct Imports<'a> {
    /// The comments before the block that aren't about one import.
    pub header: Vec<Comment>,
    /// Stands for what follows the header.
    end: [Token; 1],
    pub groups: Vec<Group<'a>>,
    /// The tokens that aren't part of an import.
    pub tokens: Vec<Token>,
    /// The comments that aren't in the header and don't belong to an import.
    pub comments: Vec<Comment>,
}

/// One import, with the comments that belong to it.
pub(super) struct Group<'a> {
    path: Vec<&'a str>,
    names: Option<Vec<Name<'a>>>,
    /// Comments on lines of their own after the last name, such as names that are commented out.
    last: Vec<Comment>,
    before: Vec<Comment>,
    after: Option<Comment>,
}

struct Name<'a> {
    name: &'a str,
    alias: Option<&'a str>,
    before: Vec<Comment>,
    after: Vec<Comment>,
}

/// The parts of a file that belong to an item, with the comments directly above it and after it on its last line.
pub(super) struct Extent {
    pub tokens: std::ops::Range<usize>,
    pub comments: std::ops::Range<usize>,
}

/// Finds what belongs to an item.
pub(super) fn extent(walker: &Walker<'_>, item: &Item) -> Extent {
    let (tokens, comments) = (walker.tokens, walker.comments);
    let first = tokens.partition_point(|t| t.span.start < item.span.start);
    let last = tokens.partition_point(|t| t.span.end <= item.span.end);
    let previous = first.checked_sub(1).map_or(0, |i| tokens[i].span.end);
    let first_comment = comments.partition_point(|c| c.span.start < previous);
    let mut from = comments.partition_point(|c| c.span.start < item.span.start);
    let mut below = item.span.start;
    while from > first_comment {
        let comment = comments[from - 1];
        let above = if from - 1 > first_comment {
            comments[from - 2].span.end
        } else {
            previous
        };
        let own_line = above == 0 || walker.breaks_between(above, comment.span.start) > 0;
        // Documentation belongs to what follows, even after an empty line.
        let apart =
            comment.kind != CommentKind::Doc && walker.breaks_between(comment.span.end, below) > 1;
        if comment.kind == CommentKind::ModuleDoc || !own_line || apart {
            break;
        }
        below = comment.span.start;
        from -= 1;
    }
    // What stands behind the `;` of an item at the end of its line belongs to it too.
    let is_semi = |t: &&Token| t.kind == TokenKind::Semi;
    let after = last + tokens[last..].iter().take_while(is_semi).count();
    let (last, following) = match tokens.get(after) {
        Some(next) if next.newline_before => (after, next.span.start),
        Some(_) => (last, tokens[last].span.start),
        None => (after, walker.src.len() as u32),
    };
    let mut to = comments.partition_point(|c| c.span.start < item.span.end);
    let mut end = item.span.end;
    while let Some(comment) = comments.get(to)
        && comment.span.start < following
        && walker.breaks_between(end, comment.span.start) == 0
    {
        end = comment.span.end;
        to += 1;
    }
    Extent {
        tokens: first..last,
        comments: from..to,
    }
}

impl<'a> Imports<'a> {
    /// Takes the imports out of a file. `None` if there are none.
    pub fn of(walker: &Walker<'a>, items: &'a [Item]) -> Option<Self> {
        let first = items
            .iter()
            .position(|item| matches!(item.kind, ItemKind::Import(_)))?;
        let mut out = Self {
            header: Vec::new(),
            end: [Token {
                kind: TokenKind::Import,
                newline_before: true,
                broken: false,
                span: Span::default(),
            }],
            groups: Vec::new(),
            tokens: Vec::with_capacity(walker.tokens.len()),
            comments: Vec::with_capacity(walker.comments.len()),
        };
        let about = about_file(walker, first == 0);
        let (mut token, mut comment) = (0, 0);
        for (i, item) in items.iter().enumerate().skip(first) {
            let ItemKind::Import(import) = &item.kind else {
                continue;
            };
            let mut extent = extent(walker, item);
            if i == 0 {
                extent.comments.start = extent.comments.start.max(about);
            }
            out.tokens
                .extend_from_slice(&walker.tokens[token..extent.tokens.start]);
            let free = &walker.comments[comment..extent.comments.start];
            if i == 0 {
                out.header.extend_from_slice(free);
                out.end[0].span.start = walker
                    .comments
                    .get(extent.comments.start)
                    .map_or(item.span.start, |c| c.span.start.min(item.span.start));
            } else {
                out.comments.extend_from_slice(free);
            }
            (token, comment) = (extent.tokens.end, extent.comments.end);
            let comments = &walker.comments[extent.comments];
            out.groups.push(Group::new(walker, item, import, comments));
        }
        out.tokens.extend_from_slice(&walker.tokens[token..]);
        out.comments.extend_from_slice(&walker.comments[comment..]);
        if first > 0 {
            // The block comes before the first item, and so does the text about the file.
            out.header.extend(out.comments.drain(..about));
            let next = out.comments.first().map_or(u32::MAX, |c| c.span.start);
            out.end[0].span.start = next.min(items[0].span.start);
        }
        out.merge();
        Some(out)
    }

    /// Sorts the imports and joins those of the same module.
    fn merge(&mut self) {
        let mut groups = std::mem::take(&mut self.groups);
        groups.sort_by(|a, b| (&a.path, a.names.is_some()).cmp(&(&b.path, b.names.is_some())));
        for group in groups {
            match self.groups.last_mut() {
                Some(last)
                    if last.path == group.path && last.names.is_some() == group.names.is_some() =>
                {
                    last.join(group);
                }
                _ => self.groups.push(group),
            }
        }
        for group in &mut self.groups {
            group.sort_names();
        }
    }

    /// Makes the document of the header and the block of imports.
    pub fn doc(&'a self, src: &'a str) -> Doc<'a> {
        let mut walker = Walker::new(src, &self.end, &self.header);
        walker.flush();
        let mut doc = walker.doc;
        for (i, group) in self.groups.iter().enumerate() {
            if i > 0 {
                doc.line(1, false);
            }
            group.print(src, &mut doc);
        }
        doc
    }
}

/// How many comments at the beginning are about the whole file: `//!` lines, and the first lines of others if they are
/// set apart by an empty line or say whose the file is. `///` is about the first item, unless that is an import.
fn about_file(walker: &Walker<'_>, import_first: bool) -> usize {
    let next = walker.next_start();
    let count = walker.comments.partition_point(|c| c.span.start < next);
    let comments = &walker.comments[..count];
    let Some(first) = comments.first() else {
        return 0;
    };
    let before = &walker.src[..first.span.start as usize];
    if !before.trim_start_matches('\u{feff}').trim().is_empty() {
        // Only a part of the file is formatted.
        return 0;
    }
    let module_docs = |from: usize| {
        let docs = comments[from..].iter();
        let docs = docs.take_while(|c| c.kind == CommentKind::ModuleDoc);
        from + docs.count()
    };
    let start = module_docs(0);
    let mut end = start;
    let mut is_license = false;
    while let Some(comment) = comments.get(end)
        && comment.kind != CommentKind::ModuleDoc
        && (import_first || comment.kind != CommentKind::Doc)
    {
        let words = ["Copyright", "License", "SPDX-"];
        is_license |= words.iter().any(|w| text(walker.src, comment).contains(w));
        end += 1;
        let below = comments.get(end).map_or(next, |c| c.span.start);
        if walker.breaks_between(comment.span.end, below) > 1 {
            return module_docs(end);
        }
    }
    let ends = comments
        .get(end)
        .is_some_and(|c| c.kind == CommentKind::ModuleDoc);
    if is_license || ends {
        module_docs(end)
    } else {
        start
    }
}

fn text<'a>(src: &'a str, comment: &Comment) -> &'a str {
    &src[comment.span.start as usize..comment.span.end as usize]
}

impl<'a> Group<'a> {
    fn new(walker: &Walker<'a>, item: &Item, import: &Import, comments: &[Comment]) -> Self {
        let word = |ident: &crate::ast::Ident| {
            &walker.src[ident.span.start as usize..ident.span.end as usize]
        };
        let mut group = Self {
            path: import.path.iter().map(word).collect(),
            names: import.names.as_ref().map(|names| {
                names
                    .iter()
                    .map(|name| Name {
                        name: word(&name.name),
                        alias: name.alias.as_ref().map(word),
                        before: Vec::new(),
                        after: Vec::new(),
                    })
                    .collect()
            }),
            last: Vec::new(),
            before: Vec::new(),
            after: None,
        };
        for comment in comments {
            if comment.span.start >= item.span.end && group.after.is_none() {
                group.after = Some(*comment);
                continue;
            }
            let names = import.names.as_deref().unwrap_or_default();
            // The first name after the comment.
            let next = names.partition_point(|n| end_of(n) <= comment.span.start);
            let in_braces = import
                .path
                .last()
                .is_some_and(|last| comment.span.start > last.span.end);
            match &mut group.names {
                Some(entries) if in_braces && comment.span.start < item.span.end => {
                    let on_line = next > 0
                        && walker.breaks_between(end_of(&names[next - 1]), comment.span.start) == 0;
                    if on_line {
                        entries[next - 1].after.push(*comment);
                    } else if next == names.len() {
                        group.last.push(*comment);
                    } else {
                        entries[next].before.push(*comment);
                    }
                }
                _ => group.before.push(*comment),
            }
        }
        group
    }

    fn join(&mut self, other: Self) {
        self.before.extend(other.before);
        self.last.extend(other.last);
        match (&self.after, other.after) {
            (None, after) => self.after = after,
            // Two comments can't share the end of a line.
            (Some(_), Some(after)) => self.before.push(after),
            (Some(_), None) => {}
        }
        if let (Some(names), Some(more)) = (&mut self.names, other.names) {
            names.extend(more);
        }
    }

    fn sort_names(&mut self) {
        let Some(names) = &mut self.names else {
            return;
        };
        names.sort_by_key(|n| (n.name, n.alias));
        names.dedup_by(|b, a| {
            let same = a.name == b.name && a.alias == b.alias;
            if same {
                a.before.append(&mut b.before);
                a.after.append(&mut b.after);
            }
            same
        });
    }

    fn print(&self, src: &'a str, doc: &mut Doc<'a>) {
        for comment in &self.before {
            doc.comment(src, comment.span, Before::Line, After::Line);
            doc.line(1, false);
        }
        doc.text("import ");
        for (i, part) in self.path.iter().enumerate() {
            if i > 0 {
                doc.text(".");
            }
            doc.text(part);
        }
        if let Some(names) = &self.names {
            let commented = !self.last.is_empty()
                || names
                    .iter()
                    .any(|n| !n.before.is_empty() || !n.after.is_empty());
            let group = doc.open();
            doc.text(".{");
            doc.indent(1);
            for (i, name) in names.iter().enumerate() {
                if i > 0 && !commented {
                    doc.fill();
                } else {
                    doc.line(u8::from(i > 0), false);
                }
                for comment in &name.before {
                    doc.comment(src, comment.span, Before::Line, After::Line);
                    doc.line(1, false);
                }
                doc.text(name.name);
                if let Some(alias) = name.alias {
                    doc.text(" as ");
                    doc.text(alias);
                }
                if i + 1 < names.len() {
                    doc.text(",");
                } else {
                    doc.if_broken(",");
                }
                for (n, comment) in name.after.iter().enumerate() {
                    if n > 0 {
                        doc.line(1, false);
                    }
                    doc.comment(src, comment.span, Before::Code, After::Line);
                }
            }
            for comment in &self.last {
                doc.line(1, false);
                doc.comment(src, comment.span, Before::Line, After::Line);
            }
            doc.dedent(1);
            doc.line(0, false);
            doc.text("}");
            doc.close(group);
        }
        if let Some(comment) = &self.after {
            doc.comment(src, comment.span, Before::Code, After::Line);
        }
    }
}

fn end_of(name: &ImportName) -> u32 {
    name.alias.unwrap_or(name.name).span.end
}
