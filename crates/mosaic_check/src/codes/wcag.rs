//! The criteria of WCAG 2.2 for the levels A and AA: what each is called, who can decide it, and which codes belong to it.
//!
//! This is the only place that has them. `mosaic explain` names the criteria of a code. Reports and documents take them from here, too.
//!
//! No tool can say that a program meets all of them. So each says who decides it, and [`By::Person`] is the answer wherever somebody has to look, also if
//! some of the mistakes have a code.

/// The level of a criterion. Whoever meets AA meets A as well.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    /// The least.
    A,
    /// What contracts and laws mostly name.
    AA,
}

impl Level {
    /// `A` or `AA`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::AA => "AA",
        }
    }
}

/// Who decides whether a program meets a criterion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum By {
    /// The checker or the prover, for every state, size and theme, as far as the code decides it. Its codes say what is wrong.
    Compiler,
    /// The library and the runtime do it by themselves for all that is made of their parts. Whoever goes around them, such as with
    /// `on pointer_down`, has to look.
    Library,
    /// A check of the program while it runs.
    Run,
    /// Somebody who looks at it.
    Person,
}

impl By {
    /// Who that is, as the end of a sentence that begins with "decided by".
    pub const fn name(self) -> &'static str {
        match self {
            Self::Compiler => "the compiler",
            Self::Library => "the library",
            Self::Run => "a check of the running program",
            Self::Person => "a person",
        }
    }
}

/// One criterion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Criterion {
    /// `1.4.3`
    pub number: &'static str,
    /// Its name in English, as WCAG has it.
    pub name: &'static str,
    /// Its level.
    pub level: Level,
    /// WCAG 2.1 doesn't have it.
    pub is_new: bool,
    /// Who decides it.
    pub by: By,
    /// Codes for mistakes that break it, or that come close to it.
    pub codes: &'static [&'static str],
}

const fn a(
    number: &'static str,
    name: &'static str,
    by: By,
    codes: &'static [&'static str],
) -> Criterion {
    Criterion {
        number,
        name,
        level: Level::A,
        is_new: false,
        by,
        codes,
    }
}

const fn aa(
    number: &'static str,
    name: &'static str,
    by: By,
    codes: &'static [&'static str],
) -> Criterion {
    Criterion {
        level: Level::AA,
        ..a(number, name, by, codes)
    }
}

/// It came with WCAG 2.2.
const fn new(criterion: Criterion) -> Criterion {
    Criterion {
        is_new: true,
        ..criterion
    }
}

use By::{Compiler, Library, Person, Run};

/// All 55, by their numbers.
///
/// ```
/// use mosaic_check::codes::wcag::{CRITERIA, Level};
///
/// assert_eq!(CRITERIA.len(), 55);
/// assert_eq!(CRITERIA.iter().filter(|one| one.level == Level::A).count(), 31);
/// // WCAG 2.1 has these and 4.1.1, which 2.2 has taken out because browsers do it.
/// assert_eq!(CRITERIA.iter().filter(|one| !one.is_new).count(), 49);
/// ```
#[rustfmt::skip]
pub const CRITERIA: &[Criterion] = &[
    a("1.1.1", "Non-text Content", Person, &["access.no_label"]),
    a("1.2.1", "Audio-only and Video-only (Prerecorded)", Person, &[]),
    a("1.2.2", "Captions (Prerecorded)", Person, &["access.captions"]),
    a("1.2.3", "Audio Description or Media Alternative (Prerecorded)", Person, &[]),
    aa("1.2.4", "Captions (Live)", Person, &[]),
    aa("1.2.5", "Audio Description (Prerecorded)", Person, &[]),
    a("1.3.1", "Info and Relationships", Person, &["access.heading_jump"]),
    a("1.3.2", "Meaningful Sequence", Person, &[]),
    a("1.3.3", "Sensory Characteristics", Person, &[]),
    aa("1.3.4", "Orientation", Library, &[]),
    aa("1.3.5", "Identify Input Purpose", Person, &[]),
    a("1.4.1", "Use of Color", Person, &[]),
    a("1.4.2", "Audio Control", Compiler, &["access.unasked_sound"]),
    aa("1.4.3", "Contrast (Minimum)", Compiler, &["access.contrast", "theme.contrast", "theme.contrast_used"]),
    aa("1.4.4", "Resize Text", Run, &[]),
    aa("1.4.5", "Images of Text", Person, &[]),
    aa("1.4.10", "Reflow", Compiler, &["layout.overflow"]),
    aa("1.4.11", "Non-text Contrast", Compiler, &["theme.contrast", "theme.contrast_used"]),
    aa("1.4.12", "Text Spacing", Run, &[]),
    aa("1.4.13", "Content on Hover or Focus", Run, &[]),
    a("2.1.1", "Keyboard", Run, &[]),
    a("2.1.2", "No Keyboard Trap", Run, &[]),
    a("2.1.4", "Character Key Shortcuts", Run, &[]),
    a("2.2.1", "Timing Adjustable", Person, &[]),
    a("2.2.2", "Pause, Stop, Hide", Person, &[]),
    a("2.3.1", "Three Flashes or Below Threshold", Run, &[]),
    a("2.4.1", "Bypass Blocks", Run, &[]),
    a("2.4.2", "Page Titled", Person, &[]),
    a("2.4.3", "Focus Order", Run, &[]),
    a("2.4.4", "Link Purpose (In Context)", Person, &[]),
    aa("2.4.5", "Multiple Ways", Person, &[]),
    aa("2.4.6", "Headings and Labels", Person, &[]),
    aa("2.4.7", "Focus Visible", Compiler, &["access.focus_ring"]),
    new(aa("2.4.11", "Focus Not Obscured (Minimum)", Run, &[])),
    a("2.5.1", "Pointer Gestures", Person, &[]),
    a("2.5.2", "Pointer Cancellation", Library, &[]),
    a("2.5.3", "Label in Name", Compiler, &["access.other_name"]),
    a("2.5.4", "Motion Actuation", Library, &[]),
    new(aa("2.5.7", "Dragging Movements", Compiler, &["access.only_drag"])),
    new(aa("2.5.8", "Target Size (Minimum)", Compiler, &["access.line_height", "access.small_target", "access.small_view"])),
    a("3.1.1", "Language of Page", Compiler, &["language.unknown"]),
    aa("3.1.2", "Language of Parts", Person, &[]),
    a("3.2.1", "On Focus", Run, &[]),
    a("3.2.2", "On Input", Run, &[]),
    aa("3.2.3", "Consistent Navigation", Person, &[]),
    aa("3.2.4", "Consistent Identification", Person, &[]),
    new(a("3.2.6", "Consistent Help", Person, &[])),
    a("3.3.1", "Error Identification", Run, &[]),
    a("3.3.2", "Labels or Instructions", Person, &["access.no_label"]),
    aa("3.3.3", "Error Suggestion", Person, &[]),
    aa("3.3.4", "Error Prevention (Legal, Financial, Data)", Person, &[]),
    new(a("3.3.7", "Redundant Entry", Person, &[])),
    new(aa("3.3.8", "Accessible Authentication (Minimum)", Person, &[])),
    a("4.1.2", "Name, Role, Value", Compiler, &["access.in_picture", "access.no_effect", "access.no_label"]),
    aa("4.1.3", "Status Messages", Person, &[]),
];

/// The criteria that a code belongs to.
///
/// ```
/// let mut of = mosaic_check::codes::wcag::criteria("access.contrast");
/// assert_eq!(of.next().unwrap().name, "Contrast (Minimum)");
/// ```
pub fn criteria(code: &str) -> impl Iterator<Item = &'static Criterion> {
    let is_of = move |one: &&Criterion| one.codes.contains(&code);
    CRITERIA.iter().filter(is_of)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::codes::{all, explain};

    #[test]
    fn each_has_its_place() {
        let number = |one: &Criterion| -> Vec<u32> {
            let parts = one.number.split('.');
            parts.map(|part| part.parse().unwrap()).collect()
        };
        assert!(CRITERIA.is_sorted_by(|a, b| number(a) < number(b)));
        assert!(CRITERIA.iter().all(|one| number(one).len() == 3));
        let names: BTreeSet<&str> = CRITERIA.iter().map(|one| one.name).collect();
        assert_eq!(names.len(), CRITERIA.len());
        let count = |level| CRITERIA.iter().filter(|one| one.level == level).count();
        assert_eq!((count(Level::A), count(Level::AA)), (31, 24));
        assert_eq!(CRITERIA.iter().filter(|one| one.is_new).count(), 6);
    }

    /// Every code that `[standards]` makes an error says what for.
    #[test]
    fn codes_and_criteria_fit() {
        for one in CRITERIA {
            assert!(one.codes.is_sorted(), "{}", one.number);
            for code in one.codes {
                assert!(
                    explain(code).is_some(),
                    "{}: there is no {code}",
                    one.number
                );
            }
            // The compiler can't decide what it has no word for.
            assert!(
                one.by != By::Compiler || !one.codes.is_empty(),
                "{}",
                one.number
            );
        }
        for entry in all().filter(|entry| entry.code.starts_with("access.")) {
            assert!(criteria(entry.code).next().is_some(), "{}", entry.code);
        }
    }
}
