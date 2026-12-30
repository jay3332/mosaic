//! What can only be seen while a program runs: in every state that a test ends with, and as it starts.

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_base::progress::{self, What};
use mosaic_scene::{NodeId, Problem, ProblemKind, Scene, Value};

use super::states::{About, Look, look_at};
use super::{Finding, is_allowed, views};
use crate::answer::Failure;
use crate::stage::{
    self, Extent, Ready, Refusal, Stage, Subject, Surroundings, components, test_names,
};
use crate::workspace::Workspace;
use mosaic_check::codes::wcag::CRITERIA;

/// The criteria that trying decides, so that nobody has to be asked. Contrast and others are tried as well, but the compiler decides them.
pub(super) const TRIED: [&str; 6] = ["1.4.4", "1.4.12", "2.1.1", "2.1.2", "2.4.11", "3.2.1"];

/// What came of it.
#[derive(Clone, Debug, Default)]
pub(super) struct Ran {
    /// How many states were looked at.
    pub states: usize,
    /// What breaks a criterion, with its number.
    pub findings: Vec<(&'static str, Finding)>,
    /// What may break one, and only a person can say whether it does.
    pub unsure: Vec<(&'static str, Span)>,
    /// Places that nobody has to be asked about, because all was well there in some state.
    pub settled: Vec<(&'static str, Span)>,
    /// What breaks no criterion and is worth a word.
    pub advice: Vec<Finding>,
    /// What wasn't looked at, and why.
    pub not_tried: Vec<String>,
    /// The program only runs in terminals.
    pub is_in_cells: bool,
    /// In every state it is known whether something flashes.
    pub is_watched: bool,
}

impl Ran {
    pub fn not(why: &str) -> Self {
        Self {
            not_tried: vec![why.to_owned()],
            ..Self::default()
        }
    }
}

/// Something that was seen in a window.
pub(super) struct Seen {
    /// The criterion that it breaks. Without one it is advice.
    pub of: Option<&'static str>,
    pub message: String,
    /// What to do about it. Empty if that isn't known.
    pub change: String,
    /// What was measured, and what is wanted.
    pub measured: Option<(String, String)>,
    pub span: Option<Span>,
}

impl Seen {
    pub fn of(
        number: &'static str,
        message: impl Into<String>,
        change: &str,
        span: Option<Span>,
    ) -> Self {
        Self {
            of: Some(number),
            message: message.into(),
            change: change.to_owned(),
            measured: None,
            span,
        }
    }
}

/// What is known while the program is tried.
#[derive(Default)]
struct Trial {
    ran: Ran,
    /// Whether it runs on phones, where nothing but the size of the text makes it larger.
    is_for_phones: bool,
    /// Nobody knows of a state whether something flashes in it.
    is_unwatched: bool,
    /// Drawings that take too long, each once.
    unseen: Vec<Option<Span>>,
    /// What doesn't fit in a state without larger text and without more space, whether it lies on something else, and where.
    unfit: Vec<(ProblemKind, bool, Option<Span>)>,
}

/// What is around a program while somebody looks.
pub(super) struct Around {
    /// How that is said after "seen".
    pub name: &'static str,
    pub surroundings: Surroundings,
    is_narrow: bool,
    has_large_text: bool,
    /// Lines and letters have more space between them.
    pub has_space: bool,
}

impl Around {
    /// The one that everything else is compared with.
    pub fn is_plain(&self) -> bool {
        !(self.surroundings.dark || self.is_narrow || self.has_large_text || self.has_space)
    }

    /// Whether it is only looked at for whether everything has its room.
    pub fn is_only_about_room(&self) -> bool {
        self.has_space || self.is_narrow && self.has_large_text
    }

    /// Whether the way with Tab may be another one than in the others. Colors change nothing about it.
    pub fn has_own_way(&self) -> bool {
        !(self.surroundings.dark || self.is_only_about_room())
    }

    /// Whether the end of a test goes on from the one before to this one, and what is found with it is said before the way with Tab in that
    /// one: only colors are different, or text in a window that is narrow already.
    pub fn follows(&self, before: &Self) -> bool {
        self.surroundings.dark || self.is_narrow && self.has_large_text && before.is_narrow
    }
}

/// Everything that can be around it, the usual one first. A terminal has cells: 40 of them are 320 px, and it decides by itself how large its
/// letters are and what is between them.
pub(super) fn all_around(is_in_cells: bool) -> Vec<Around> {
    let mut all = Vec::from(everything_around());
    all.retain(|around| {
        !is_in_cells || !(around.is_narrow || around.has_large_text || around.has_space)
    });
    all
}

fn everything_around() -> [Around; 6] {
    let wide = |width: f32| Surroundings {
        size: Some(Extent {
            width,
            height: None,
        }),
        ..Surroundings::default()
    };
    let around = |name, surroundings| Around {
        name,
        surroundings,
        is_narrow: false,
        has_large_text: false,
        has_space: false,
    };
    let large = |width: f32| Surroundings {
        text_scale: 2.0,
        ..wide(width)
    };
    [
        around("1280 px wide", wide(1280.0)),
        around(
            "1280 px wide, dark",
            Surroundings {
                dark: true,
                ..wide(1280.0)
            },
        ),
        Around {
            has_large_text: true,
            ..around("1280 px wide, text at 200%", large(1280.0))
        },
        Around {
            is_narrow: true,
            ..around("320 px wide", wide(320.0))
        },
        Around {
            is_narrow: true,
            has_large_text: true,
            ..around("320 px wide, text at 200%", large(320.0))
        },
        Around {
            has_space: true,
            ..around(
                "1280 px wide, more space between lines and letters",
                wide(1280.0),
            )
        },
    ]
}

/// Tries the program.
pub(super) fn run(workspace: &Workspace) -> Result<Ran, Refusal> {
    let about = About {
        is_in_cells: is_in_cells(workspace),
        is_for_web: workspace.checked().program.app.is_none() || is_for(workspace, &["web"]),
    };
    let mut trial = Trial {
        ran: Ran {
            is_in_cells: about.is_in_cells,
            ..Ran::default()
        },
        is_for_phones: is_for(workspace, &["ios", "android"]),
        ..Trial::default()
    };
    let subjects = subjects(workspace)?;
    let step = progress::begin(What::Trying);
    step.expect(subjects.len());
    let all = ready(workspace, subjects)?;
    let looks = look_at(&all, about, &step);
    let all_around = all_around(about.is_in_cells);
    let subjects = all.iter().flat_map(Ready::subjects);
    for (subject, looks) in subjects.zip(looks) {
        judge(workspace, subject, &all_around, looks, &mut trial);
    }
    let mut ran = trial.ran;
    ran.is_watched = !trial.is_unwatched && !about.is_in_cells;
    for span in trial.unseen {
        let what = span.map_or("something".to_owned(), |span| {
            format!("what `{}` draws", workspace.sources().locate(span))
        });
        ran.not_tried.push(format!(
            "{what} takes too long to compute, so nobody knows how well texts on it can be read"
        ));
    }
    if ran.states == 0 && ran.not_tried.is_empty() {
        let why = "it shows nothing: no `app`, no component and no test with a window";
        ran.not_tried.push(why.to_owned());
    }
    Ok(ran)
}

/// The programs for some subjects: the app has its own, and all others are in one. What has a mistake that only shows now is left out.
fn ready(workspace: &Workspace, subjects: Vec<Subject>) -> Result<Vec<Ready>, Refusal> {
    let is_app = |subject: &Subject| matches!(subject, Subject::App(_));
    let (apps, others): (Vec<_>, Vec<_>) = subjects.into_iter().partition(is_app);
    let mut all = Vec::new();
    for group in [apps, others] {
        if group.is_empty() {
            continue;
        }
        match Ready::new(workspace, group.clone()) {
            Ok(ready) => all.push(ready),
            Err(Refusal::Failure(_)) if group.len() > 1 => {
                for subject in group {
                    match Ready::new(workspace, vec![subject]) {
                        Ok(ready) => all.push(ready),
                        Err(Refusal::Failure(_)) => {}
                        Err(refusal) => return Err(refusal),
                    }
                }
            }
            Err(Refusal::Failure(_)) => {}
            Err(refusal) => return Err(refusal),
        }
    }
    Ok(all)
}

/// Says what follows from what was seen of a state.
fn judge(
    workspace: &Workspace,
    subject: &Subject,
    all_around: &[Around],
    mut looks: Vec<Look>,
    trial: &mut Trial,
) {
    trial.unfit.clear();
    let mut was_seen = false;
    let mut from = 0;
    // The order says which finding is the first of several that are the same.
    'all: for part in all_around.chunk_by(|before, next| next.follows(before)) {
        let looks = &mut looks[from..from + part.len()];
        from += part.len();
        for (around, look) in part.iter().zip(&mut *looks) {
            was_seen |= look.was_seen;
            trial.is_unwatched |= look.stop.is_some();
            trial.ran.not_tried.extend(look.stop.take());
            if look.is_last {
                break 'all;
            }
            for span in std::mem::take(&mut look.unseen) {
                if !trial.unseen.contains(&span) {
                    trial.unseen.push(span);
                }
            }
            judge_look(workspace, subject, around, look, trial);
        }
        for (around, look) in part.iter().zip(looks) {
            trial.is_unwatched |= look.is_unwatched;
            trial.ran.settled.append(&mut look.settled);
            let found = std::mem::take(&mut look.on_the_way);
            keep(workspace, found, subject, around, &mut trial.ran);
            if look.is_cut {
                trial.ran.not_tried.push(format!(
                    "{}, {}: only a part of the way with Tab and of what appears at the pointer, because the program never stops computing",
                    name(subject),
                    around.name
                ));
            }
        }
    }
    trial.ran.states += usize::from(was_seen);
}

/// Whether the program only runs in terminals.
pub(super) fn is_in_cells(workspace: &Workspace) -> bool {
    stage::is_only_in_cells(&workspace.checked().program)
}

/// Whether there is a program, and it is made for one of these targets.
fn is_for(workspace: &Workspace, names: &[&str]) -> bool {
    let app = &workspace.checked().program.app;
    app.as_ref().is_some_and(|app| {
        let mut targets = app.targets.iter();
        app.targets.is_empty() || targets.any(|target| names.contains(&target.as_str()))
    })
}

/// The start of the program, and the end of every test.
fn subjects(workspace: &Workspace) -> Result<Vec<Subject>, Failure> {
    let mut all = Vec::new();
    match Subject::of_package(workspace) {
        Ok(subject) => all.push(subject),
        // A library: whatever it has.
        Err(_) => {
            for (name, _) in components(workspace) {
                all.push(Subject::find(workspace, &name)?);
            }
        }
    }
    let tests = test_names(workspace).into_iter();
    all.extend(tests.map(|(name, file)| Subject::Test {
        file,
        name,
        inside: None,
    }));
    Ok(all)
}

pub(super) fn name(subject: &Subject) -> String {
    match subject {
        Subject::App(_) => "the start".to_owned(),
        Subject::Component { name, .. } => format!("`{name}`"),
        Subject::Test { name, .. } => format!("the test \"{name}\""),
    }
}

/// What is wrong with what is on the screen.
fn judge_look(
    workspace: &Workspace,
    subject: &Subject,
    around: &Around,
    look: &mut Look,
    trial: &mut Trial,
) {
    let mut found: Vec<Seen> = Vec::new();
    for (problem, span, is_lost) in std::mem::take(&mut look.problems) {
        if trial.ran.is_in_cells && problem.kind == ProblemKind::Small {
            continue;
        }
        let here = (problem.kind, problem.over.is_some(), span);
        if around.is_only_about_room() {
            // It says nothing about these if it is so without them, or if it can still be read.
            if trial.unfit.contains(&here) || !is_lost {
                continue;
            }
        } else if is_about_room(problem.kind) && !around.has_large_text {
            trial.unfit.push(here);
        }
        let of = match criterion_of(&problem, around, trial.is_for_phones) {
            Breaks::Nothing => continue,
            Breaks::Criterion(number) => Some(number),
            Breaks::NoCriterion if problem.is_sure => None,
            Breaks::NoCriterion => continue,
        };
        match of {
            Some(number) if !problem.is_sure => {
                if let Some(span) = span
                    && !is_left_out(workspace, number, span)
                    && !trial.ran.unsure.contains(&(number, span))
                {
                    trial.ran.unsure.push((number, span));
                }
            }
            _ => found.push(Seen {
                of,
                measured: measured(&problem),
                message: problem.wrong,
                change: problem.change,
                span,
            }),
        }
    }
    found.append(&mut look.on_screen);
    keep(workspace, found, subject, around, &mut trial.ran);
}

/// Whether the program has an exception for what breaks a criterion at a place.
fn is_left_out(workspace: &Workspace, number: &str, span: Span) -> bool {
    let codes = CRITERIA.iter().find(|one| one.number == number);
    is_allowed(workspace, codes.map_or(&[][..], |one| one.codes), span)
}

/// Adds what is new to what is known.
fn keep(
    workspace: &Workspace,
    found: Vec<Seen>,
    subject: &Subject,
    around: &Around,
    ran: &mut Ran,
) {
    let seen = format!("{}, {}", name(subject), around.name);
    for one in found {
        let mut finding = Finding {
            message: one.message,
            change: one.change,
            measured: one.measured,
            span: one.span,
            seen: vec![seen.clone()],
        };
        let Some(number) = one.of else {
            let known = ran.findings.iter();
            let mut larger = known.filter(|(other, _)| *other == "1.4.4");
            if !larger.any(|(_, known)| is_same(known, &finding))
                && note(ran.advice.iter_mut(), &finding)
            {
                ran.advice.push(finding);
            }
            continue;
        };
        if finding
            .span
            .is_some_and(|span| is_left_out(workspace, number, span))
        {
            continue;
        }
        // What is so in the usual size, too, is said once.
        let is_known = |known: &Finding| known.measured.is_some() && is_same(known, &finding);
        if number == "1.4.4"
            && let Some(at) = ran.advice.iter().position(is_known)
        {
            let mut seen = ran.advice.remove(at).seen;
            seen.append(&mut finding.seen);
            finding.seen = seen;
        }
        let known = ran.findings.iter_mut();
        let known = known.filter(|(other, _)| *other == number);
        if note(known.map(|(_, known)| known), &finding) {
            ran.findings.push((number, finding));
        }
    }
}

/// True for something new. What is known has only been seen once more.
fn note<'a>(mut known: impl Iterator<Item = &'a mut Finding>, new: &Finding) -> bool {
    let Some(known) = known.find(|known| is_same(known, new)) else {
        return true;
    };
    for seen in &new.seen {
        if !known.seen.contains(seen) {
            known.seen.push(seen.clone());
        }
    }
    false
}

/// What was measured, and what is wanted, where that is one number.
pub(super) fn measured(problem: &Problem) -> Option<(String, String)> {
    let round = |by: f32| (by * 10.0).round() / 10.0;
    Some(match problem.kind {
        ProblemKind::Contrast => {
            // Rounded down, as in the message.
            let ratio = (problem.found * 100.0).floor() / 100.0;
            (format!("{ratio}:1"), format!("{}:1", round(problem.needed)))
        }
        ProblemKind::Small => (
            format!("{}px", round(problem.found)),
            format!("{}px", round(problem.needed)),
        ),
        ProblemKind::Outside | ProblemKind::Overlap => {
            (format!("{}px", round(problem.found)), "0px".to_owned())
        }
        ProblemKind::CutText if problem.other.is_some() => {
            (format!("{}px", round(problem.found)), "0px".to_owned())
        }
        _ => return None,
    })
}

/// The same place is wrong in many states, and one is enough to find it.
fn is_same(a: &Finding, b: &Finding) -> bool {
    match a.span.or(b.span) {
        Some(_) => a.span == b.span,
        None => a.message == b.message,
    }
}

/// Where the program makes a view, or for one inside of the library, what is around it.
pub(super) fn place(stage: &mut Stage, node: Option<NodeId>) -> Option<Span> {
    let mut at = node;
    while let Some(node) = at {
        let places = stage.session().sources_of(node);
        if let Some(own) = places.into_iter().find(|span| stage.is_own(*span)) {
            return Some(own);
        }
        at = stage.session().scene().parent(node);
    }
    None
}

/// What a problem breaks.
enum Breaks {
    Criterion(&'static str),
    /// It is worth a word all the same.
    NoCriterion,
    Nothing,
}

fn criterion_of(problem: &Problem, around: &Around, is_for_phones: bool) -> Breaks {
    Breaks::Criterion(match problem.kind {
        ProblemKind::Contrast if problem.is_text => "1.4.3",
        ProblemKind::Contrast => "1.4.11",
        ProblemKind::NoName => "4.1.2",
        ProblemKind::Small => "2.5.8",
        ProblemKind::Keyboard => "2.1.1",
        ProblemKind::FocusRing => "2.4.7",
        kind if is_about_room(kind) => match (around.is_narrow, around.has_large_text) {
            // A browser makes a page narrower to make it larger, and a window can be wider. So nobody needs both, except on a phone: what
            // the W3C says about 1.4.10.
            (true, true) if !is_for_phones => return Breaks::NoCriterion,
            (true, false) => "1.4.10",
            (_, true) => "1.4.4",
            _ if around.has_space => "1.4.12",
            // No criterion says that a text has to be readable in its usual size.
            _ if problem.over.is_some() => return Breaks::NoCriterion,
            _ => return Breaks::Nothing,
        },
        _ => return Breaks::Nothing,
    })
}

/// Whether something has no room where it is.
fn is_about_room(kind: ProblemKind) -> bool {
    matches!(
        kind,
        ProblemKind::Outside
            | ProblemKind::Overlap
            | ProblemKind::CutText
            | ProblemKind::BrokenWord
    )
}

/// Whether nobody can read or reach a part of something. What only stands out of its box can still be read if nothing else is there, and so can a word
/// in two lines.
pub(super) fn is_lost(scene: &Scene, problem: &Problem) -> bool {
    match problem.kind {
        _ if problem.over.is_some() => true,
        ProblemKind::CutText | ProblemKind::Overlap => true,
        ProblemKind::Outside => {
            let cuts = |node: NodeId| {
                node == scene.root()
                    || scene.kind(node) == Some(NodeKind::Scroll)
                    || scene.prop(node, PropId::Clip) == Value::Bool(true)
            };
            // Only the background of a text: letters that are cut off are a `CutText`.
            let is_whole = scene.kind(problem.node) == Some(NodeKind::Text)
                && problem.other.is_some_and(|other| other != scene.root());
            problem.other.is_none_or(cuts) && !is_whole || is_beyond(scene, problem.node)
        }
        _ => false,
    }
}

/// Whether something stands out of the window at a side, where nobody can scroll to it.
fn is_beyond(scene: &Scene, node: NodeId) -> bool {
    const SLACK: f32 = 1.0;
    let goes_sideways = |node: NodeId| {
        let axis = scene.prop(node, PropId::Axis);
        scene.kind(node) == Some(NodeKind::Scroll) && axis != Value::Enum(Axis::Vertical as u8)
    };
    let Some((at, size)) = scene.rect(node) else {
        return false;
    };
    let is_out = at.x < -SLACK || at.x + size.width > scene.window_size().width + SLACK;
    is_out && !views::around(scene, node).any(goes_sideways)
}
