//! Texts as layout sees them: a width without wrapping, a least width, and lines.

use std::cell::RefCell;
use std::fmt;

use mosaic_solver::Term;

use crate::math::{Cx, Range, is_true};

/// How the lines of a text break.
#[derive(Clone, Debug)]
pub enum Lines {
    /// One line that is cut where it is too long.
    One,
    /// Lines that break where they are too long.
    Wrap {
        /// The greatest number of lines, where there is one.
        most: Option<Term>,
        /// The number of lines that it has at any width, because of line breaks in the text.
        hard: Term,
    },
    /// Only line breaks in the text make lines.
    Hard(Term),
    /// A field with this many lines, whatever is in it.
    Fixed(Term),
}

/// What layout knows about a paragraph.
pub struct TextBox {
    /// Width without wrapping, never negative.
    pub natural: Term,
    /// Width of the longest word, or 0 for a text that is cut.
    pub least: Term,
    /// Height of a line.
    pub line: Term,
    /// Distance from the top of the first line to its baseline.
    pub ascent: Term,
    /// How lines break.
    pub lines: Lines,
    /// The number of lines at each width that was asked for.
    counts: RefCell<Vec<(Term, Term)>>,
}

impl fmt::Debug for TextBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextBox")
            .field("natural", &self.natural)
            .field("least", &self.least)
            .field("line", &self.line)
            .field("lines", &self.lines)
            .finish_non_exhaustive()
    }
}

impl TextBox {
    /// A paragraph.
    pub fn new(natural: Term, least: Term, line: Term, ascent: Term, lines: Lines) -> Self {
        Self {
            natural,
            least,
            line,
            ascent,
            lines,
            counts: RefCell::default(),
        }
    }

    /// The number of lines when they may be `width` wide.
    pub fn count(&self, cx: &mut Cx, width: &Term) -> Term {
        let (most, hard) = match &self.lines {
            Lines::One => return 1.into(),
            Lines::Hard(count) | Lines::Fixed(count) => return count.clone(),
            Lines::Wrap { most, hard } => (most, hard),
        };
        if let Some((_, count)) = self.counts.borrow().iter().find(|(w, _)| w == width) {
            return count.clone();
        }
        let fits = cx.le(&self.natural, width);
        let limited = |cx: &mut Cx, count: Term| match most {
            Some(most) => cx.min([count, most.clone()]),
            None => count,
        };
        let count = if is_true(&fits) {
            limited(cx, hard.clone())
        } else {
            let why = cx.note("how many lines a text has when it wraps");
            let wrapped = cx.loose_int(why, Range::from(1));
            cx.fact(wrapped.ge(hard));
            // A text that is longer has one line too if it is one word, or ends in spaces.
            cx.fact(fits.implies(wrapped.eq(hard)));
            // More space never makes more lines.
            for (other, lines) in self.counts.borrow().iter() {
                cx.fact(width.ge(other).implies(wrapped.le(lines)));
                cx.fact(width.le(other).implies(wrapped.ge(lines)));
            }
            wrapped
        };
        self.counts
            .borrow_mut()
            .push((width.clone(), count.clone()));
        match most {
            Some(_) if is_true(&cx.le(&self.natural, width)) => count,
            Some(_) => limited(cx, count),
            None => count,
        }
    }

    /// The widths at which the text may have more lines than line breaks, with how many it has then.
    pub(crate) fn wrapped(&self) -> Vec<(Term, Term)> {
        let counts = self.counts.borrow();
        let unsure = counts
            .iter()
            .filter(|(_, count)| count.as_constant().is_none());
        unsure.cloned().collect()
    }

    /// Height of all lines.
    pub fn height(&self, cx: &mut Cx, width: &Term) -> Term {
        let count = self.count(cx, width);
        cx.mul(&count, &self.line)
    }
}
