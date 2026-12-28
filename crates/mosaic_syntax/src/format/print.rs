//! Turns a [`Doc`] into text.

use super::doc::{
    After, AssignStyle, Before, Doc, Entry, INDENT, MAX_WIDTH, Op, Shift, columns, follows_directly,
};

/// White space that is due before the next text.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Gap {
    None,
    Spaces(u8),
    /// A space after a comment, which a closing bracket or a comma doesn't need.
    Loose,
    /// Line breaks and the indentation after them.
    Lines {
        blank: bool,
        indent: u32,
    },
}

/// How the group around the current operation is printed, if it isn't on one line.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// Every line of the group is broken.
    Broken,
    /// Only its last bracket is broken.
    Hug,
}

/// Prints documents one after the other.
pub(super) struct Printer {
    out: String,
    /// Columns used on the current line.
    column: u32,
    /// Indentation of the current line.
    line_indent: u32,
    /// Where the line began, as long as it has only comments. After one of several lines it is 0.
    only_comments: Option<u32>,
    /// Indentation of the line where the last multi-line string started.
    string_indent: u32,
    indent: u32,
    gap: Gap,
    modes: Vec<Mode>,
    /// The indentation that each open [`Op::Assign`] has added.
    assigned: Vec<u32>,
}

impl Printer {
    pub fn new(capacity: usize) -> Self {
        Self {
            out: String::with_capacity(capacity),
            column: 0,
            line_indent: 0,
            only_comments: Some(0),
            string_indent: 0,
            indent: 0,
            gap: Gap::None,
            modes: Vec::new(),
            assigned: Vec::new(),
        }
    }

    /// The text, with a line break at the end unless it is empty.
    pub fn finish(mut self) -> String {
        if !self.out.is_empty() {
            self.out.push('\n');
        }
        self.out
    }

    /// The text without a final line break.
    pub fn finish_part(self) -> String {
        self.out
    }

    pub fn print(&mut self, doc: &Doc<'_>) {
        let entries = &doc.entries[..];
        // Everything before this index is on one line.
        let mut flat_until = 0;
        // The group that starts at or contains this index has to break.
        let mut target = usize::MAX;
        for (i, entry) in entries.iter().enumerate() {
            let flat = i < flat_until;
            match entry.op {
                Op::Text(text) => self.text(text),
                Op::Lower(text) => {
                    self.text("");
                    self.only_comments = None;
                    self.out
                        .extend(text.chars().map(|c| c.to_ascii_lowercase()));
                    self.column += columns(text);
                }
                Op::Space => self.spaces(1),
                Op::Line { flat: width, blank } => {
                    if flat || self.modes.last() == Some(&Mode::Hug) {
                        self.spaces(width);
                    } else {
                        self.break_line(blank, self.indent);
                    }
                }
                Op::Fill => {
                    let comment = || {
                        let next = next_op(doc, i + 1);
                        matches!(next, Some(Op::Comment { before, .. }) if before == Before::Line)
                    };
                    let is_full = || self.position() + 1 + reach(doc, i + 1) > MAX_WIDTH;
                    if let Gap::Lines { blank, .. } = self.gap {
                        self.break_line(blank, self.indent);
                    } else if !flat && (is_full() || comment()) {
                        self.break_line(false, self.indent);
                    } else {
                        self.spaces(1);
                    }
                }
                Op::IfBroken(text) => {
                    if !flat && self.modes.last() == Some(&Mode::Broken) {
                        self.text(text);
                    }
                }
                Op::IfFlat(text) => {
                    if flat || self.modes.last() != Some(&Mode::Broken) {
                        self.text(text);
                    }
                }
                Op::Indent(steps) => {
                    if !flat && self.modes.last() != Some(&Mode::Hug) {
                        self.indent += u32::from(steps) * INDENT;
                    }
                }
                Op::Dedent(steps) => {
                    if !flat && self.modes.last() != Some(&Mode::Hug) {
                        self.indent -= u32::from(steps) * INDENT;
                    }
                }
                Op::Group { end, hug, rigid } => {
                    if flat {
                        continue;
                    }
                    let (end, hug) = (end as usize, hug as usize);
                    let must_break =
                        entries[end].breaks > entry.breaks || (i <= target && target < end);
                    let width = entries[end].width - entry.width;
                    let here = self.position();
                    if rigid || !must_break && here + width + reach(doc, end + 1) <= MAX_WIDTH {
                        flat_until = end + 1;
                    } else if hug != 0
                        && entries[hug].breaks == entry.breaks
                        && here + entries[hug].width - entry.width < MAX_WIDTH
                    {
                        self.modes.push(Mode::Hug);
                        target = hug;
                    } else {
                        self.modes.push(Mode::Broken);
                    }
                }
                Op::End => {
                    if !flat {
                        self.modes.pop();
                    }
                }
                Op::Assign { end, head, style } => {
                    if flat {
                        self.spaces(1);
                    } else {
                        let value = (i + 1, end as usize);
                        flat_until = self
                            .assign(doc, value, head as usize, style)
                            .max(flat_until);
                    }
                }
                Op::AssignEnd => {
                    if !flat {
                        self.indent -= self.assigned.pop().unwrap_or(0);
                    }
                }
                Op::Break => {}
                Op::Lines(text, shift) => self.lines(text, shift),
                Op::Comment {
                    text,
                    column,
                    before,
                    after,
                } => self.comment(text, column, before, after),
            }
        }
    }

    /// Decides where the value after `=` goes. Returns the index up to which everything is on one line.
    fn assign(
        &mut self,
        doc: &Doc<'_>,
        (start, end): (usize, usize),
        head: usize,
        style: AssignStyle,
    ) -> usize {
        let start: &Entry<'_> = &doc.entries[start];
        let forced = doc.entries[end].breaks > start.breaks;
        let width = doc.entries[end].width - start.width;
        let after = if forced { 0 } else { reach(doc, end + 1) };
        let fits = self.position() + 1 + width + after <= MAX_WIDTH;
        if !forced && (fits || style == AssignStyle::Row) {
            self.spaces(1);
            return end + 1;
        }
        // The first line of the value, with its bracket.
        let first = doc.entries[head].width.saturating_sub(start.width) + 1;
        let too_long = head != 0 && self.position() + 1 + first > MAX_WIDTH;
        let indent = self.indent + INDENT;
        let may_move = style != AssignStyle::Braces || too_long;
        if !forced && may_move && indent + width + after <= MAX_WIDTH {
            self.break_line(false, indent);
            return end + 1;
        }
        // After a comment the value is on the next line in any case.
        let on_next_line = matches!(self.gap, Gap::Lines { .. })
            || matches!(
                start.op,
                Op::Comment {
                    before: Before::Line,
                    ..
                }
            );
        if style == AssignStyle::Parts || on_next_line || too_long {
            self.break_line(false, indent);
            self.indent = indent;
            self.assigned.push(INDENT);
        } else {
            self.spaces(1);
            self.assigned.push(0);
        }
        0
    }

    /// The column where the next text would start.
    fn position(&self) -> u32 {
        match self.gap {
            Gap::None => self.column,
            Gap::Spaces(n) => self.column + u32::from(n),
            Gap::Loose => self.column + 1,
            Gap::Lines { indent, .. } => indent,
        }
    }

    fn spaces(&mut self, count: u8) {
        if count > 0 && !matches!(self.gap, Gap::Lines { .. }) && !self.out.is_empty() {
            self.gap = Gap::Spaces(count);
        }
    }

    fn break_line(&mut self, blank: bool, indent: u32) {
        if !self.out.is_empty() {
            self.gap = Gap::Lines { blank, indent };
        }
    }

    #[inline]
    fn text(&mut self, text: &str) {
        if self.gap != Gap::None {
            self.fill_gap(text);
        }
        self.out.push_str(text);
        self.column += columns(text);
        // A `;` at the start of a line only stands in front of a comment.
        if !matches!(text, "" | ";") {
            self.only_comments = None;
        }
    }

    fn fill_gap(&mut self, text: &str) {
        match self.gap {
            Gap::None => {}
            Gap::Spaces(count) => {
                for _ in 0..count {
                    self.out.push(' ');
                }
                self.column += u32::from(count);
            }
            Gap::Loose => {
                if !follows_directly(text) {
                    self.out.push(' ');
                    self.column += 1;
                }
            }
            Gap::Lines { blank, indent } => {
                self.out.push_str(if blank { "\n\n" } else { "\n" });
                self.out.extend(std::iter::repeat_n(' ', indent as usize));
                self.column = indent;
                self.line_indent = indent;
                self.only_comments = Some(indent);
            }
        }
        self.gap = Gap::None;
    }

    #[cold]
    fn comment<'t>(&mut self, text: &'t str, from: u32, before: Before, after: After) {
        match (before, self.gap) {
            (Before::Code, Gap::None) => self.spaces(1),
            (Before::Line, gap) if !matches!(gap, Gap::Lines { .. }) => {
                self.break_line(false, self.indent + INDENT);
            }
            _ => {}
        }
        self.text("");
        let to = self.column;
        let content = |line: &'t str| line.trim_start_matches([' ', '\t']);
        // Stars at the start of all lines, one below the other, stay below the one of the first line. In different columns they
        // are a drawing or a list, which moves with the first line. Any other text stays where it is.
        let mut stars = true;
        let mut places = text.split('\n').skip(1).map(|line| {
            stars &= content(line).starts_with('*');
            columns(line) - columns(content(line))
        });
        let first = places.next().unwrap_or(0);
        let (least, most) = places.fold((first, first), |(a, b), at| (a.min(at), b.max(at)));
        let indent = |line: &'t str| match least == most {
            true => to + 1,
            false => {
                columns(line) - columns(content(line)) - least + (least + to).saturating_sub(from)
            }
        };
        for (i, whole) in text.split('\n').enumerate() {
            let line = if i > 0 && stars {
                content(whole)
            } else {
                whole
            };
            if i > 0 {
                self.out.push('\n');
                self.column = 0;
                self.only_comments = self.only_comments.map(|_| 0);
                if stars {
                    let indent = indent(whole);
                    self.out.extend(std::iter::repeat_n(' ', indent as usize));
                    self.column = indent;
                }
                self.line_indent =
                    self.column + columns(line) - columns(line.trim_start_matches(' '));
            }
            // Line breaks are `\n` whatever the file uses. No comment ends with `\r`, and some files have two in front
            // of a line feed.
            self.out.push_str(line.trim_end_matches('\r'));
            self.column += columns(line);
        }
        self.gap = match after {
            After::Code => Gap::Loose,
            After::Line | After::Blank => Gap::Lines {
                blank: after == After::Blank,
                indent: match self.only_comments {
                    Some(indent) => indent.max(self.indent),
                    None => self.indent + INDENT,
                },
            },
        };
    }

    /// Prints a piece of a `"""` string, moved by as much as the line it starts on.
    #[cold]
    fn lines(&mut self, text: &str, shift: Shift) {
        let mut lines = text.split('\n').peekable();
        let mut next_line = || {
            let line = lines.next()?;
            let ends = lines.peek().is_some();
            // Line breaks are `\n` whatever the file uses, but another `\r` counts as one of its own.
            let line = match line.strip_suffix('\r') {
                Some(rest) if ends && !rest.ends_with('\r') => rest,
                _ => line,
            };
            Some((line, !ends))
        };
        self.text(next_line().unwrap_or_default().0);
        if shift.first {
            self.string_indent = self.line_indent;
        }
        while let Some((line, is_last)) = next_line() {
            self.out.push('\n');
            let content = line.trim_start_matches(' ');
            let indent = (line.len() - content.len()) as u32;
            let (indent, content) = match shift.least {
                // The value has no spaces in empty lines, wherever they are in the source.
                Some(_) if content.is_empty() && !is_last => (0, ""),
                // Not further left than the line on which the string starts.
                Some(least) if indent >= least => {
                    let inside = least.saturating_sub(shift.from);
                    (indent - least + inside + self.string_indent, content)
                }
                _ => (indent, content),
            };
            self.out.extend(std::iter::repeat_n(' ', indent as usize));
            self.out.push_str(content);
            self.line_indent = indent;
            self.column = indent + columns(content);
        }
    }
}

/// The operation at or after `from` that prints something.
fn next_op<'a>(doc: &Doc<'a>, from: usize) -> Option<Op<'a>> {
    let silent = |op: &Op<'_>| {
        matches!(
            op,
            Op::Group { .. } | Op::End | Op::Indent(_) | Op::Dedent(_) | Op::Break
        )
    };
    let ops = doc.entries.get(from..)?.iter().map(|entry| entry.op);
    ops.into_iter().find(|op| !silent(op))
}

/// Columns from operation `from` to the next place where the line can break.
fn reach(doc: &Doc<'_>, from: usize) -> u32 {
    let Some(first) = doc.entries.get(from) else {
        return 0;
    };
    let mut extra = 0;
    // What is only there on one line: the group around it is broken, or there would be nothing to decide.
    let mut hidden = 0;
    // Where a comment starts after which there is only a line break.
    let mut comment = None;
    let mut i = from;
    while let Some(entry) = doc.entries.get(i) {
        let width = entry.width - first.width + extra - hidden;
        match entry.op {
            Op::Line { .. } | Op::Fill => return comment.unwrap_or(width),
            Op::Assign { .. } | Op::Lines(..) => return width,
            Op::Comment { before, after, .. } => {
                if before == Before::Line || after != After::Code {
                    return comment.unwrap_or(width);
                }
                comment = comment.or(Some(width));
            }
            Op::Text(_) | Op::Lower(_) | Op::Space => comment = None,
            Op::IfBroken(_) => extra += 1,
            Op::IfFlat(text) => hidden += columns(text),
            Op::Group {
                end, rigid: true, ..
            } => {
                i = end as usize;
                continue;
            }
            _ => {}
        }
        if width > MAX_WIDTH {
            return width;
        }
        i += 1;
    }
    comment.unwrap_or(doc.width - first.width + extra - hidden)
}
