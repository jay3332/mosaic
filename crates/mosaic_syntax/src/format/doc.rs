//! The document: a flat list of layout operations, built by [`super::walk::Walker`].
//!
//! Every operation knows how much text and how many forced line breaks come before it. The printer can tell in
//! constant time whether any part of the document fits on a line, so formatting takes linear time.

use mosaic_base::Span;

/// Lines are no longer than this if the code allows it.
pub(super) const MAX_WIDTH: u32 = 110;

/// One step of indentation.
pub(super) const INDENT: u32 = 2;

/// What precedes a comment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Before {
    /// Code on the same line.
    Code,
    /// Whatever the layout says.
    Any,
    /// A line break.
    Line,
}

/// What follows a comment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum After {
    /// More code on the same line.
    Code,
    /// A line break.
    Line,
    /// An empty line.
    Blank,
}

/// One layout operation.
#[derive(Clone, Copy, Debug)]
pub(super) enum Op<'a> {
    /// Text without line breaks.
    Text(&'a str),
    /// ASCII text to print in lower case.
    Lower(&'a str),
    /// A piece of a `"""` string with line breaks, and how it can be indented.
    Lines(&'a str, Shift),
    /// A space.
    Space,
    /// A place to break the line. In a flat group it is `flat` spaces.
    Line { flat: u8, blank: bool },
    /// A line break if the next element doesn't fit, or a space.
    Fill,
    /// Text only if the surrounding group is broken.
    IfBroken(&'static str),
    /// Text only if the surrounding group is not broken.
    IfFlat(&'static str),
    /// Raises the indentation, in steps.
    Indent(u8),
    /// Lowers the indentation, in steps.
    Dedent(u8),
    /// The start of a group, whose lines all break or none.
    Group {
        /// Index of its `End`.
        end: u32,
        /// Index of the last bracket in it, if only that needs to be broken when the group is too long. 0: none.
        hug: u32,
        /// Never broken.
        rigid: bool,
    },
    /// The end of a group.
    End,
    /// The gap between `=` or `=>` and a value.
    Assign {
        /// Index of its `AssignEnd`.
        end: u32,
        /// Index of the first bracket or line that breaks if the value takes several lines. 0 if a comment
        /// ends or starts a line before that.
        head: u32,
        /// What to do if the value doesn't fit on one line.
        style: AssignStyle,
    },
    /// The end of the value.
    AssignEnd,
    /// Makes all surrounding groups break.
    Break,
    /// A comment.
    Comment {
        /// The text with its markers.
        text: &'a str,
        /// The column where it began, if it has several lines.
        column: u32,
        /// What precedes it.
        before: Before,
        /// What follows it.
        after: After,
    },
}

/// How a value that takes more than a line is placed after `=`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AssignStyle {
    /// It starts on the same line.
    Start,
    /// It starts on the next line, because it consists of parts that are of equal rank.
    Parts,
    /// It starts on the same line, even if all of it would fit on the next line.
    Braces,
    /// It is on the same line, and nothing in it breaks.
    Row,
}

/// How a piece of a multi-line string may be moved with the code around it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Shift {
    /// This is where the string starts.
    pub first: bool,
    /// Columns before the first word of the line where the string starts.
    pub from: u32,
    /// The least indentation of its lines, or `None` if moving it would change its value.
    pub least: Option<u32>,
}

/// An operation and what precedes it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entry<'a> {
    pub op: Op<'a>,
    /// Columns that everything before it takes when nothing is broken.
    pub width: u32,
    /// Forced line breaks before it.
    pub breaks: u32,
}

/// The operations of one item.
#[derive(Default)]
pub(super) struct Doc<'a> {
    pub entries: Vec<Entry<'a>>,
    pub width: u32,
    pub breaks: u32,
    gap: Gap,
    comments: u32,
}

/// White space before the next text.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Gap {
    #[default]
    None,
    /// After a comment, a space that some texts don't need.
    Loose,
    Space,
}

/// A position to go back to.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    len: usize,
    width: u32,
    breaks: u32,
    gap: Gap,
}

/// True for text that needs no space after a comment.
pub(super) fn follows_directly(text: &str) -> bool {
    text.starts_with([')', ']', ',', ';', ':'])
}

/// Columns that a text without line breaks takes.
#[inline]
pub(super) fn columns(text: &str) -> u32 {
    if text.is_ascii() {
        text.len() as u32
    } else {
        text.chars().count() as u32
    }
}

impl<'a> Doc<'a> {
    #[inline]
    fn push(&mut self, op: Op<'a>, width: u32, breaks: u32) {
        self.entries.push(Entry {
            op,
            width: self.width,
            breaks: self.breaks,
        });
        self.width += width;
        self.breaks += breaks;
    }

    /// Accounts for the space between a comment and this text.
    #[inline]
    fn before_text(&mut self, text: &str) {
        if self.gap != Gap::None {
            if self.gap == Gap::Loose && !follows_directly(text) {
                self.width += 1;
            }
            self.gap = Gap::None;
        }
    }

    fn after_space(&mut self, width: u8) {
        if width > 0 {
            self.gap = Gap::Space;
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.width = 0;
        self.breaks = 0;
        self.gap = Gap::None;
    }

    pub fn mark(&self) -> Mark {
        Mark {
            len: self.entries.len(),
            width: self.width,
            breaks: self.breaks,
            gap: self.gap,
        }
    }

    pub fn reset(&mut self, mark: Mark) {
        self.gap = mark.gap;
        self.entries.truncate(mark.len);
        self.width = mark.width;
        self.breaks = mark.breaks;
    }

    /// True if a line break is forced after `mark`.
    pub fn breaks_since(&self, mark: Mark) -> bool {
        self.breaks > mark.breaks
    }

    /// Columns of what follows operation `at`.
    pub fn width_since(&self, at: usize) -> u32 {
        self.width - self.entries[at].width
    }

    #[inline]
    pub fn text(&mut self, text: &'a str) {
        self.before_text(text);
        self.push(Op::Text(text), columns(text), 0);
    }

    pub fn lower(&mut self, text: &'a str) {
        self.before_text(text);
        self.push(Op::Lower(text), columns(text), 0);
    }

    pub fn lines(&mut self, text: &'a str, shift: Shift) {
        self.before_text(text);
        let first = text.find('\n').unwrap_or(text.len());
        self.push(Op::Lines(text, shift), columns(&text[..first]), 1);
    }

    #[inline]
    pub fn space(&mut self) {
        self.push(Op::Space, 1, 0);
        self.after_space(1);
    }

    #[inline]
    pub fn line(&mut self, flat: u8, blank: bool) {
        self.push(Op::Line { flat, blank }, u32::from(flat), 0);
        self.after_space(flat);
    }

    pub fn fill(&mut self) {
        self.push(Op::Fill, 1, 0);
        self.after_space(1);
    }

    pub fn if_broken(&mut self, text: &'static str) {
        self.push(Op::IfBroken(text), 0, 0);
    }

    pub fn if_flat(&mut self, text: &'static str) {
        self.before_text(text);
        self.push(Op::IfFlat(text), columns(text), 0);
    }

    pub fn indent(&mut self, steps: u8) {
        self.push(Op::Indent(steps), 0, 0);
    }

    pub fn dedent(&mut self, steps: u8) {
        self.push(Op::Dedent(steps), 0, 0);
    }

    pub fn force(&mut self) {
        self.push(Op::Break, 0, 1);
    }

    /// Starts a group and returns its index.
    #[inline]
    pub fn open(&mut self) -> usize {
        self.push(
            Op::Group {
                end: 0,
                hug: 0,
                rigid: false,
            },
            0,
            0,
        );
        self.entries.len() - 1
    }

    /// Ends the group at index `group`.
    #[inline]
    pub fn close(&mut self, group: usize) {
        let at = self.entries.len() as u32;
        if let Op::Group { end, .. } = &mut self.entries[group].op {
            *end = at;
        }
        self.push(Op::End, 0, 0);
    }

    /// Lets the group break only the bracket at index `target`.
    pub fn hug(&mut self, group: usize, target: usize) {
        if let Op::Group { hug, .. } = &mut self.entries[group].op {
            *hug = target as u32;
        }
    }

    /// Keeps the group on one line.
    pub fn stiffen(&mut self, group: usize) {
        if let Op::Group { rigid, .. } = &mut self.entries[group].op {
            *rigid = true;
        }
    }

    /// Starts the value after an assignment sign and returns its index.
    pub fn assign(&mut self, style: AssignStyle) -> usize {
        let assign = Op::Assign {
            end: 0,
            head: self.comments,
            style,
        };
        self.push(assign, 1, 0);
        self.after_space(1);
        self.entries.len() - 1
    }

    /// Ends the value that starts at index `assign`. `bracket` is the one to break if it takes several lines.
    pub fn assigned(&mut self, assign: usize, bracket: Option<usize>) {
        let at = self.entries.len() as u32;
        let first_line = || {
            let line = |entry: &Entry<'_>| matches!(entry.op, Op::Line { .. } | Op::Fill);
            let found = self.entries[assign..].iter().position(line);
            found.map_or(at as usize, |i| assign + i)
        };
        let mut first = bracket.unwrap_or_else(first_line);
        if let Op::Assign { head, .. } = self.entries[assign].op
            && head != self.comments
            && self.has_line_end(assign, first)
        {
            first = 0;
        }
        if let Op::Assign { end, head, .. } = &mut self.entries[assign].op {
            *end = at;
            *head = first as u32;
        }
        self.push(Op::AssignEnd, 0, 0);
    }

    /// True if a comment between two operations ends or starts a line, or will if the group around it breaks.
    fn has_line_end(&self, from: usize, to: usize) -> bool {
        let (mut after_comment, mut after_line) = (false, false);
        for (i, entry) in self.entries.iter().enumerate().skip(from) {
            match entry.op {
                Op::Text(_) | Op::Lower(_) | Op::Lines(..) | Op::Space if i > to => break,
                Op::Comment { before, after, .. } => {
                    if before == Before::Line || after != After::Code || after_line {
                        return true;
                    }
                    after_comment = true;
                }
                Op::Line { .. } | Op::Fill => {
                    if after_comment {
                        return true;
                    }
                    after_line = true;
                }
                Op::Text(_) | Op::Lower(_) | Op::Lines(..) | Op::Space => {
                    (after_comment, after_line) = (false, false);
                }
                _ => {}
            }
        }
        false
    }

    pub fn comment(&mut self, src: &'a str, span: Span, before: Before, after: After) {
        let (start, end) = (span.start as usize, span.end as usize);
        let text = &src[start..end];
        self.comments += 1;
        let own_line = u32::from(before == Before::Line);
        let ends_line = u32::from(after != After::Code);
        let inside = u32::from(text.contains('\n'));
        let column = match inside {
            0 => 0,
            _ => columns(&src[src[..start].rfind('\n').map_or(0, |at| at + 1)..start]),
        };
        // A comment at the end of a line doesn't make the code before it too long.
        let width = if own_line + ends_line + inside == 0 {
            let space = match self.gap {
                Gap::None => before == Before::Code,
                Gap::Loose => true,
                Gap::Space => false,
            };
            columns(text) + u32::from(space)
        } else {
            0
        };
        self.gap = if after == After::Code {
            Gap::Loose
        } else {
            Gap::Space
        };
        self.push(
            Op::Comment {
                text,
                column,
                before,
                after,
            },
            width,
            own_line + ends_line + inside,
        );
    }
}
