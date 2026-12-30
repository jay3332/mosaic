//! What a program that the interpreter runs says to a tool, in the words of [`mosaic_live`].
//!
//! A [stage](crate::stage::Stage) and a program in a window are both a [`Session`] with something different around it. What comes from the
//! session is here, so that both say the same of the same program: what is on the window, what has changed, and why something can't be
//! done. What comes from around it, such as pictures or what the program has asked the outside for, they add themselves.

mod act;
mod journal;
mod log;
mod notation;
mod outside;
mod running;
mod secrets;
mod state;
mod views;
mod wait;

use mosaic_base::{SourceMap, Span};
use mosaic_interp::tools::Session;
use mosaic_interp::{Code, Trap};
use mosaic_live::{Moment, Place, Problem, Question, Stop, Window};
use mosaic_scene::{NodeId, ProblemKind};

pub use act::{Acted, act, act_of, named};
pub use journal::Journal;
pub use log::Log;
pub use notation::read_value;
pub(crate) use outside::{OTHER_WINDOW, request_of};
pub use outside::{Trace, Watched};
pub use running::{App, Meant, Running, failure, is_number, open};
pub use secrets::hide;
pub(crate) use secrets::{SECRET, act_aloud, aloud, types_secret, without_text};
use views::Views;
pub use wait::{lookout, waited};

use crate::position::{MARK, line_col};
use crate::report;

/// Where a program comes from, as far as it matters for what is said about it.
#[derive(Clone, Copy)]
pub struct Origin<'a> {
    /// The texts of all its files.
    pub sources: &'a SourceMap,
    /// The file of the component that is shown by itself. Its name is above everything already, and what is in this file isn't the
    /// library's, even if it is one of its files.
    pub looked_at: Option<&'a str>,
    /// It is as large as its component, which leaves no room around it.
    pub fits: bool,
    /// It is used with fingers.
    pub touch: bool,
}

impl Origin<'_> {
    /// Whether something isn't the library's.
    pub(crate) fn is_own(&self, span: Span) -> bool {
        let path = &self.sources.file(span.file).path;
        !path.starts_with("std/") || Some(path.as_str()) == self.looked_at
    }

    /// Where something is, for tools and people.
    pub fn place(&self, span: Span) -> Place {
        let file = self.sources.file(span.file);
        let place = |offset| {
            let at = line_col(file, offset);
            (at.line, at.col)
        };
        Place {
            file: file.path.as_str().into(),
            from: place(span.start),
            to: place(span.end),
        }
    }

    /// The line that something begins in, as people see it.
    fn line(&self, span: Span) -> String {
        let file = self.sources.file(span.file);
        let line = file.line_text(file.line_index(span.start));
        line.trim_start_matches(MARK).to_owned()
    }

    /// Why a program has stopped. The one who asks may have more to say to it, such as what to do about it.
    pub fn stop(&self, trap: &Trap) -> Stop {
        let message = match trap.code() {
            Code::Interrupted => "this doesn't end, or needs far too long".to_owned(),
            _ => trap.message().to_owned(),
        };
        let place = report::stop_place(self.sources, trap, |span| self.is_own(span));
        let (span, hint) = place.unzip();
        Stop {
            code: trap.code().name().to_owned(),
            message,
            hint: hint.flatten(),
            place: span.map(|span| self.place(span)),
            line: span.map_or(String::new(), |span| self.line(span)),
        }
    }
}

/// Answers a question as far as the session knows the answer, for the window that it is about. Nothing happens in the program.
///
/// What was to be done has to be done before, and a picture is up to the caller, who knows how many pixels the window has.
pub fn tell(
    session: &mut Session,
    origin: Origin<'_>,
    journal: &Journal,
    question: &Question,
) -> Moment {
    let window = session.window();
    let mut moment = Moment {
        window,
        windows: windows(session),
        now: session.now(),
        next: session.next_code(),
        entry: journal.last(),
        stop: session.stopped().map(|trap| origin.stop(trap)),
        ..Moment::default()
    };
    if let Some(since) = question.since {
        journal.tell(since, session.program(), origin, &mut moment);
    }
    if !moment.windows.iter().any(|open| open.number == window) {
        moment.found = vec![Vec::new(); question.find.len()];
        return moment;
    }
    let scene = session.scene();
    let focus = scene.focused();
    moment.focus = around(session, focus);
    let find = |named| act::find(session, named);
    let found: Vec<Vec<NodeId>> = question.find.iter().map(find).collect();
    if let Some(look) = &question.look {
        let needed = found.iter().flatten().copied().chain(focus);
        let views = Views::of(session, origin);
        (moment.views, moment.left_out) = views.most_important(session, look, needed);
    }
    let numbers = |found: Vec<NodeId>| found.into_iter().map(NodeId::to_u64).collect();
    moment.found = found.into_iter().map(numbers).collect();
    if let Some(name) = &question.state {
        (moment.state, moment.state_left_out) = state::tell(session, origin, name);
    }
    if question.notes {
        moment.problems = problems(session, origin);
    }
    moment
}

/// A view and all that is around it, from the inside out.
fn around(session: &mut Session, view: Option<NodeId>) -> Vec<u64> {
    let scene = session.scene();
    let all = std::iter::successors(view, |view| scene.parent(*view));
    all.map(NodeId::to_u64).collect()
}

fn windows(session: &mut Session) -> Vec<Window> {
    let now = session.window();
    let windows = session.windows().into_iter().map(|number| {
        session.use_window(number);
        let name = session.component().map(|comp| {
            // `Two.Settings` is the window `Settings` of the app `Two`.
            let name = session.program().comps[comp].name.as_str();
            name.rsplit('.').next().unwrap_or_default().to_owned()
        });
        let scene = session.scene();
        let (size, scale) = (scene.window_size(), scene.scale());
        Window {
            number,
            name: name.unwrap_or_default(),
            title: String::new(),
            size: [size.width, size.height],
            scale,
            bottom: bottom(session),
        }
    });
    let windows = windows.collect();
    session.use_window(now);
    windows
}

/// How far what is in the window reaches down. Nothing if something is in front of it.
pub(crate) fn bottom(session: &mut Session) -> Option<f32> {
    let scene = session.scene();
    let bottom = |node| scene.rect(node).map(|(at, size)| at.y + size.height);
    let lowest = scene
        .children(scene.root())
        .filter_map(bottom)
        .fold(0.0, f32::max);
    scene.open_layers().next().is_none().then_some(lowest)
}

/// What people will have trouble with.
fn problems(session: &mut Session, origin: Origin<'_>) -> Vec<Problem> {
    let window = session.scene().root();
    let mut problems = session.problems(origin.touch);
    // A ring needs room around the component.
    let is_cut = |problem: &mosaic_scene::Problem| {
        problem.kind == ProblemKind::FocusRing && problem.other == Some(window)
    };
    problems.retain(|problem| !(origin.fits && is_cut(problem)));
    let problems = problems.into_iter().map(|problem| {
        // Where it is written, or used if it is of the library, says most about what is wrong.
        let places = session.sources_of(problem.node);
        let is_own = |span: &&Span| origin.is_own(**span);
        let users = session.users_of(problem.node);
        let own = places.iter().chain(&users).find(is_own);
        let place = own.or(places.last());
        Problem {
            kind: problem.kind.name().to_owned(),
            message: problem.message,
            view: problem.node.to_u64(),
            place: place.map(|span| origin.place(*span)),
        }
    });
    problems.collect()
}
