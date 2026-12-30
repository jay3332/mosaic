//! What can only be seen while a program runs: in every state that a test ends with, and as it starts.

use mosaic_base::Span;
use mosaic_base::progress::{self, What};
use mosaic_interp::tools::{Action, Keys, Session};
use mosaic_scene::{Modifiers, NamedKey, NodeId, ProblemKind};

use super::{Finding, is_allowed};
use crate::answer::Failure;
use crate::stage::{Extent, Play, Refusal, Stage, Subject, Surroundings, components, test_names};
use crate::workspace::Workspace;
use mosaic_check::codes::wcag::CRITERIA;

/// The criteria that trying decides, so that nobody has to be asked. Contrast and others are tried as well, but the compiler decides them.
pub(super) const TRIED: [&str; 5] = ["1.4.4", "2.1.1", "2.1.2", "2.4.11", "3.2.1"];

/// Nobody presses Tab more often than this.
const MOST: usize = 500;

/// What came of it.
#[derive(Clone, Debug, Default)]
pub(super) struct Ran {
    /// How many states were looked at.
    pub states: usize,
    /// What breaks a criterion, with its number.
    pub findings: Vec<(&'static str, Finding)>,
    /// What may break one, and only a person can say whether it does.
    pub unsure: Vec<(&'static str, Span)>,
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

/// What is around a program while somebody looks.
struct Around {
    /// How that is said after "seen".
    name: &'static str,
    surroundings: Surroundings,
    is_narrow: bool,
    has_large_text: bool,
}

fn all_around() -> [Around; 4] {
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
            is_narrow: true,
            ..around("320 px wide", wide(320.0))
        },
        Around {
            has_large_text: true,
            ..around(
                "1280 px wide, text at 200%",
                Surroundings {
                    text_scale: 2.0,
                    ..wide(1280.0)
                },
            )
        },
    ]
}

/// Tries the program.
pub(super) fn run(workspace: &Workspace) -> Result<Ran, Refusal> {
    let mut ran = Ran {
        is_in_cells: is_in_cells(workspace),
        ..Ran::default()
    };
    // A terminal has cells: 40 of them are 320 px, and it decides by itself how large its letters are.
    let is_there =
        |around: &Around| !ran.is_in_cells || !(around.is_narrow || around.has_large_text);
    let all_around: Vec<Around> = all_around().into_iter().filter(is_there).collect();
    let subjects = subjects(workspace)?;
    let step = progress::begin(What::Trying);
    step.expect(subjects.len());
    for subject in subjects {
        let mut was_seen = false;
        let mut play: Option<Play> = None;
        for around in &all_around {
            // What is around it doesn't change the program, so it is only made once.
            let next = match &play {
                Some(play) => play.with(workspace, &around.surroundings),
                None => Play::new(workspace, &subject, &around.surroundings),
            };
            let stage = next.and_then(|next| {
                play = Some(next.clone());
                Ok(Stage::to_look_at(next)?)
            });
            let mut stage = match stage {
                Ok(stage) => stage,
                // A test without a window has nothing to look at.
                Err(Refusal::Failure(_)) => break,
                Err(refusal) => return Err(refusal),
            };
            if let Some(stop) = stage.stop() {
                // The other lines list what is on the screen.
                let message = stop.message.lines().next().unwrap_or_default();
                let message = [" On the screen are:", " In it are:"]
                    .iter()
                    .find_map(|list| message.strip_suffix(list))
                    .unwrap_or(message);
                let why = format!("{} stops: {message}", name(&subject));
                ran.not_tried.push(why);
                break;
            }
            was_seen = true;
            for window in stage.windows() {
                stage.session().use_window(window);
                look(workspace, &mut stage, &subject, around, &mut ran);
            }
        }
        ran.states += usize::from(was_seen);
        step.done();
    }
    if ran.states == 0 && ran.not_tried.is_empty() {
        let why = "it shows nothing: no `app`, no component and no test with a window";
        ran.not_tried.push(why.to_owned());
    }
    Ok(ran)
}

/// Whether the program only runs in terminals.
pub(super) fn is_in_cells(workspace: &Workspace) -> bool {
    let app = workspace.checked().program.app.as_ref();
    let targets = app.map_or(&[][..], |app| &app.targets);
    !targets.is_empty() && targets.iter().all(|target| target.as_str() == "terminal")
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
    ran: &mut Ran,
) {
    let mut found: Vec<(&'static str, String, Option<NodeId>)> = Vec::new();
    let mut unsure: Vec<(&'static str, NodeId)> = Vec::new();
    let window = stage.session().scene().root();
    // An exception is about one of them, and not about all that are like it.
    for problem in stage.session().each_problem() {
        // A component alone in a window has no room for a ring, and gets it where it is used.
        let is_alone = !matches!(subject, Subject::App(_));
        if is_alone && problem.kind == ProblemKind::FocusRing && problem.other == Some(window) {
            continue;
        }
        if ran.is_in_cells && problem.kind == ProblemKind::Small {
            continue;
        }
        let Some(number) = criterion_of(problem.kind, around) else {
            continue;
        };
        match problem.is_sure {
            true => found.push((number, problem.message, Some(problem.node))),
            false => unsure.push((number, problem.node)),
        }
    }
    let is_left_out = |number: &str, span: Span| {
        let codes = CRITERIA.iter().find(|one| one.number == number);
        is_allowed(workspace, codes.map_or(&[][..], |one| one.codes), span)
    };
    for (number, node) in unsure {
        if let Some(span) = place(stage, Some(node))
            && !is_left_out(number, span)
            && !ran.unsure.contains(&(number, span))
        {
            ran.unsure.push((number, span));
        }
    }
    let mut placed = Vec::new();
    for (number, message, node) in found {
        placed.push((number, message, place(stage, node)));
    }
    // Colors change nothing about where the focus goes.
    if !around.surroundings.dark {
        walk(workspace, stage, &mut placed);
    }
    let seen = format!("{}, {}", name(subject), around.name);
    for (number, message, span) in placed {
        if span.is_some_and(|span| is_left_out(number, span)) {
            continue;
        }
        // The same place is wrong in many states, and one is enough to find it.
        let is_same = |(other, finding): &(&str, Finding)| {
            *other == number
                && match span {
                    Some(_) => finding.span == span,
                    None => finding.message == message,
                }
        };
        if !ran.findings.iter().any(is_same) {
            let finding = Finding {
                message,
                span,
                seen: Some(seen.clone()),
            };
            ran.findings.push((number, finding));
        }
    }
}

/// Where the program makes a view, or for one inside of the library, what is around it.
fn place(stage: &mut Stage, node: Option<NodeId>) -> Option<Span> {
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
fn criterion_of(kind: ProblemKind, around: &Around) -> Option<&'static str> {
    Some(match kind {
        ProblemKind::Contrast => "1.4.3",
        ProblemKind::NoName => "4.1.2",
        ProblemKind::Small => "2.5.8",
        ProblemKind::Keyboard => "2.1.1",
        ProblemKind::FocusRing => "2.4.7",
        ProblemKind::Outside
        | ProblemKind::Overlap
        | ProblemKind::CutText
        | ProblemKind::BrokenWord => match (around.is_narrow, around.has_large_text) {
            (true, _) => "1.4.10",
            (_, true) => "1.4.4",
            _ => return None,
        },
        ProblemKind::Empty | ProblemKind::Link | ProblemKind::Shortcut => return None,
    })
}

/// Goes through the window with Tab.
fn walk(
    workspace: &Workspace,
    stage: &mut Stage,
    found: &mut Vec<(&'static str, String, Option<Span>)>,
) {
    let mut met: Vec<NodeId> = Vec::new();
    let is_at = |session: &mut Session| (session.windows().len(), session.place());
    let start = is_at(stage.session());
    for _ in 0..MOST {
        let before = stage.session().scene().focused();
        let stops = stage.session().scene().tab_stops();
        if stage.session().act(&tab(false)).is_err() {
            return;
        }
        let now = stage.session().scene().focused();
        if is_at(stage.session()) != start {
            let at = place(stage, now.or(before));
            let message = "the focus alone opens a window or goes to another address";
            found.push(("3.2.1", message.to_owned(), at));
            return;
        }
        let Some(node) = now else { return };
        if now == before && stops.len() > 1 {
            // A field for text may take Tab for itself, if there is a way back.
            if stage.session().act(&tab(true)).is_err() {
                return;
            }
            if stage.session().scene().focused() == now {
                let at = place(stage, now);
                let message = "neither Tab nor Shift+Tab leave this";
                found.push(("2.1.2", message.to_owned(), at));
            }
            return;
        }
        if met.contains(&node) {
            return;
        }
        met.push(node);
        // What is in front may still be coming, so that something is seen through it.
        if stage.session().scene().is_hit(node) || !comes_to_rest(stage, node) {
            continue;
        }
        if stage.session().scene().is_covered(node) {
            let message = "nothing can be seen of this while it has the focus";
            found.push(("2.4.11", message.to_owned(), place(stage, now)));
        } else if let Some(front) = stage.session().scene().unseen_in_front(node) {
            let what = place(stage, Some(front)).map(|span| {
                let file = workspace.sources().file(span.file);
                let name = file.path.rsplit(['/', '\\']).next().unwrap_or_default();
                let line = file.line_col(span.start).line;
                format!("what line {line} of `{name}` makes")
            });
            let what = what.unwrap_or_else(|| "something".to_owned());
            let message = format!(
                "no pointer can press this: {what} lies in front of all of it, though nothing can be seen of that there"
            );
            found.push(("2.5.8", message, place(stage, now)));
        }
    }
}

/// Gives everything the time to come to rest, such as what scrolls to the focus. False if the focus doesn't stay.
fn comes_to_rest(stage: &mut Stage, node: NodeId) -> bool {
    let session = stage.session();
    session.act(&Action::Wait(1000.0)).is_ok() && session.scene().focused() == Some(node)
}

fn tab(is_back: bool) -> Action {
    Action::Press(Keys {
        named: NamedKey::Tab,
        text: String::new(),
        modifiers: Modifiers {
            shift: is_back,
            ..Modifiers::default()
        },
    })
}
