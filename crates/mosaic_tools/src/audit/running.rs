//! What can only be seen while a program runs: in every state that a test ends with, and as it starts.

use mosaic_abi::{Axis, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_base::progress::{self, What};
use mosaic_scene::{NodeId, Problem, ProblemKind, Scene, Value};

use super::appearing::{self, Tried};
use super::{Finding, fields, is_allowed, sideways, spacing, views, walk};
use crate::answer::Failure;
use crate::stage::{
    self, Extent, Play, Refusal, Stage, Subject, Surroundings, components, test_names,
};
use crate::workspace::Workspace;
use mosaic_check::codes::wcag::CRITERIA;

/// The criteria that trying decides, so that nobody has to be asked. Contrast and others are tried as well, but the compiler decides them.
pub(super) const TRIED: [&str; 5] = ["1.4.4", "2.1.1", "2.1.2", "2.4.11", "3.2.1"];

/// What came of it.
#[derive(Clone, Debug, Default)]
pub(super) struct Ran {
    /// How many states were looked at.
    pub states: usize,
    /// What breaks a criterion, with its number.
    pub findings: Vec<(&'static str, Finding)>,
    /// What may break one, and only a person can say whether it does.
    pub unsure: Vec<(&'static str, Span)>,
    /// What breaks no criterion and is worth a word.
    pub advice: Vec<Finding>,
    /// What wasn't looked at, and why.
    pub not_tried: Vec<String>,
    /// The program only runs in terminals.
    pub is_in_cells: bool,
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
    /// Pages have stops that no other target has. Components without a program can be for pages, too.
    is_for_web: bool,
    tried: Tried,
    /// What doesn't fit in a state without larger text and without more space, whether it lies on something else, and where.
    unfit: Vec<(ProblemKind, bool, Option<Span>)>,
}

/// What is around a program while somebody looks.
struct Around {
    /// How that is said after "seen".
    name: &'static str,
    surroundings: Surroundings,
    is_narrow: bool,
    has_large_text: bool,
    /// Lines and letters have more space between them.
    has_space: bool,
}

impl Around {
    /// The one that everything else is compared with.
    fn is_plain(&self) -> bool {
        !(self.surroundings.dark || self.is_narrow || self.has_large_text || self.has_space)
    }

    /// Whether it is only looked at for whether everything has its room.
    fn is_only_about_room(&self) -> bool {
        self.has_space || self.is_narrow && self.has_large_text
    }

    /// Whether the way with Tab may be another one than in the others. Colors change nothing about it.
    fn has_own_way(&self) -> bool {
        !(self.surroundings.dark || self.is_only_about_room())
    }

    /// Whether the end of a test can go on from the one before to this one without another state in it, because only colors change, or
    /// text in a window that is narrow already.
    fn follows(&self, before: &Self) -> bool {
        self.surroundings.dark || self.is_narrow && self.has_large_text && before.is_narrow
    }
}

fn all_around() -> [Around; 6] {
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
    let mut trial = Trial {
        ran: Ran {
            is_in_cells: is_in_cells(workspace),
            ..Ran::default()
        },
        is_for_phones: is_for(workspace, &["ios", "android"]),
        is_for_web: workspace.checked().program.app.is_none() || is_for(workspace, &["web"]),
        ..Trial::default()
    };
    // A terminal has cells: 40 of them are 320 px, and it decides by itself how large its letters are and what is between them.
    let is_there = |around: &Around| {
        !trial.ran.is_in_cells || !(around.is_narrow || around.has_large_text || around.has_space)
    };
    let all_around: Vec<Around> = all_around().into_iter().filter(is_there).collect();
    let subjects = subjects(workspace)?;
    let step = progress::begin(What::Trying);
    step.expect(subjects.len());
    // It takes time until a test is at its end, so what has the same state there is looked at together. Everything else begins with what is
    // around it.
    let parts = |subject: &Subject| -> Vec<&[Around]> {
        match subject {
            Subject::Test { .. } => all_around
                .chunk_by(|before, next| next.follows(before))
                .collect(),
            _ => all_around.chunks(1).collect(),
        }
    };
    for subject in subjects {
        trial.unfit.clear();
        let mut play = None;
        let mut was_seen = false;
        for part in parts(&subject) {
            let (is_seen, goes_on) = try_part(workspace, &subject, part, &mut play, &mut trial)?;
            was_seen |= is_seen;
            if !goes_on {
                break;
            }
        }
        trial.ran.states += usize::from(was_seen);
        step.done();
    }
    let mut ran = trial.ran;
    if ran.states == 0 && ran.not_tried.is_empty() {
        let why = "it shows nothing: no `app`, no component and no test with a window";
        ran.not_tried.push(why.to_owned());
    }
    Ok(ran)
}

/// Starts the program or a test once, and looks at it with each of these around it. Then it goes the way with Tab in the first one. Says whether
/// there was something to see, and whether there may be something in others.
fn try_part(
    workspace: &Workspace,
    subject: &Subject,
    part: &[Around],
    play: &mut Option<Play>,
    trial: &mut Trial,
) -> Result<(bool, bool), Refusal> {
    let mut stage: Option<Stage> = None;
    let mut was_seen = false;
    // Back to the first one, if that isn't the last.
    let back = part.first().filter(|_| part.len() > 1);
    for (n, around) in part.iter().chain(back).enumerate() {
        // What is around it doesn't change the program, so it is only made once.
        let next = match &*play {
            Some(play) => play.with(workspace, &around.surroundings),
            None => Play::new(workspace, subject, &around.surroundings),
        };
        let shown = next.and_then(|next| {
            *play = Some(next.clone());
            match stage.take() {
                Some(mut stage) => {
                    stage.go_on_in(next)?;
                    Ok(stage)
                }
                None => Ok(Stage::to_look_at(next)?),
            }
        });
        let now = match shown {
            Ok(shown) => stage.insert(shown),
            // A test without a window has nothing to look at.
            Err(Refusal::Failure(_)) => return Ok((was_seen, false)),
            Err(refusal) => return Err(refusal),
        };
        if let Some(stop) = now.stop() {
            // The other lines list what is on the screen.
            let message = stop.message.lines().next().unwrap_or_default();
            let message = [" On the screen are:", " In it are:"]
                .iter()
                .find_map(|list| message.strip_suffix(list))
                .unwrap_or(message);
            let place = match around.is_plain() {
                true => String::new(),
                false => format!(", {},", around.name),
            };
            let why = format!("{}{place} stops: {message}", name(subject));
            trial.ran.not_tried.push(why);
            return Ok((was_seen, false));
        }
        was_seen = true;
        if n == part.len() {
            break;
        }
        if around.has_space {
            spacing::widen(now);
        }
        for window in now.windows() {
            now.session().use_window(window);
            look(workspace, now, subject, around, trial);
        }
    }
    if let (Some(stage), Some(first)) = (&mut stage, part.first())
        && first.has_own_way()
    {
        for window in stage.windows() {
            stage.session().use_window(window);
            go_through(workspace, stage, subject, first, trial);
        }
    }
    Ok((was_seen, true))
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

fn name(subject: &Subject) -> String {
    match subject {
        Subject::App(_) => "the start".to_owned(),
        Subject::Component { name, .. } => format!("`{name}`"),
        Subject::Test { name, .. } => format!("the test \"{name}\""),
    }
}

/// Looks at one window.
fn look(
    workspace: &Workspace,
    stage: &mut Stage,
    subject: &Subject,
    around: &Around,
    trial: &mut Trial,
) {
    let mut found: Vec<Seen> = Vec::new();
    let mut unsure: Vec<(&'static str, NodeId)> = Vec::new();
    let window = stage.session().scene().root();
    // An exception is about one of them, and not about all that are like it.
    for problem in stage.session().each_problem() {
        // A component alone in a window has no room for a ring, and gets it where it is used.
        let is_alone = !matches!(subject, Subject::App(_));
        if is_alone && problem.kind == ProblemKind::FocusRing && problem.other == Some(window) {
            continue;
        }
        if trial.ran.is_in_cells && problem.kind == ProblemKind::Small {
            continue;
        }
        let span = place(stage, Some(problem.node));
        let here = (problem.kind, problem.over.is_some(), span);
        if around.is_only_about_room() {
            // It says nothing about these if it is so without them, or if it can still be read.
            if trial.unfit.contains(&here) || !is_lost(stage.session().scene(), &problem) {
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
            Some(number) if !problem.is_sure => unsure.push((number, problem.node)),
            _ => found.push(Seen {
                of,
                measured: measured(&problem),
                message: problem.wrong,
                change: problem.change,
                span,
            }),
        }
    }
    for (number, node) in unsure {
        if let Some(span) = place(stage, Some(node))
            && !is_left_out(workspace, number, span)
            && !trial.ran.unsure.contains(&(number, span))
        {
            trial.ran.unsure.push((number, span));
        }
    }
    if !around.is_only_about_room() {
        fields::look(stage, &mut found);
        if trial.is_for_web {
            sideways::look(stage, &mut found);
        }
    }
    keep(workspace, found, subject, around, &mut trial.ran);
}

/// Goes through one window with Tab, and with the pointer.
fn go_through(
    workspace: &Workspace,
    stage: &mut Stage,
    subject: &Subject,
    around: &Around,
    trial: &mut Trial,
) {
    let mut found: Vec<Seen> = Vec::new();
    let stops = walk::walk(workspace, stage, around.is_plain(), &mut found);
    if let Some(stops) = stops
        && around.is_plain()
        && !trial.ran.is_in_cells
    {
        appearing::look(stage, &stops, &mut trial.tried, &mut found);
    }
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
fn measured(problem: &Problem) -> Option<(String, String)> {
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
        ProblemKind::Contrast => "1.4.3",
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
fn is_lost(scene: &Scene, problem: &Problem) -> bool {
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
