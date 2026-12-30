//! `wait` in a try: what is asked for, and what came of it, in words.

use mosaic_base::json::Json;
use mosaic_interp::tools::{Action, Awaited};
use mosaic_live::{Open, Until, Wait, Waited};

use super::Seen;
use super::answer::time;
use super::changes::called;
use super::refusal;

/// So many things that go on are named.
const NAMED: usize = 3;

/// What somebody waited for is there.
#[derive(Clone, Debug)]
pub struct Came {
    /// `"Saved" came after 340ms`
    pub text: String,
    /// How many ms it took.
    pub time: f64,
    /// The view that says the text, if it says more than that: `text "Saved at 12:40"`.
    pub view: Option<String>,
    /// What is left all the same, for somebody who waited for nothing to go on: `never ends: a timer every 1s at src/clock.mos:12:9`.
    pub goes_on: Vec<String>,
}

/// What to ask a program for, if the action waits.
pub(super) fn of(action: &Action) -> Option<Wait> {
    Some(match action {
        Action::Wait(ms) => Wait {
            within: *ms,
            ..Wait::default()
        },
        Action::WaitFor(what, within) => Wait {
            until: match what {
                Awaited::Idle => Until::Idle,
                Awaited::Text(text) => Until::Text(text.clone()),
                Awaited::Gone(text) => Until::Gone(text.clone()),
            },
            within: within.unwrap_or(Awaited::USUAL),
            gives_up: within.is_none(),
        },
        _ => return None,
    })
}

/// Says what came of waiting, or why it didn't come. If the program is `alone` on a stage, nobody answers its requests.
pub(super) fn came(
    what: &Awaited,
    waited: &Waited,
    seen: &Seen,
    is_alone: bool,
) -> Result<Came, String> {
    let quoted = |text: &str| Json::from(text).to_string();
    let after = time(waited.time);
    // Whether it was so before anybody waited.
    let is_old = waited.time <= 0.0;
    let view = waited.view.and_then(|view| seen.tree.line_of(view));
    if waited.came {
        let text = match what {
            Awaited::Idle if is_old => "idle already".to_owned(),
            Awaited::Idle => format!("idle after {after}"),
            Awaited::Text(text) if is_old => format!("{} is there already", quoted(text)),
            Awaited::Text(text) => format!("{} came after {after}", quoted(text)),
            Awaited::Gone(text) if is_old => {
                format!("nothing said {} when this began", quoted(text))
            }
            Awaited::Gone(text) => format!("{} is gone after {after}", quoted(text)),
        };
        let wanted = match what {
            Awaited::Text(text) => text.as_str(),
            _ => "",
        };
        let is_more =
            |view: &&super::TreeLine| view.view.text != wanted && view.view.label != wanted;
        return Ok(Came {
            text,
            time: waited.time,
            view: view.filter(is_more).map(|line| called(&line.view)),
            goes_on: match what {
                Awaited::Idle => waited.open.iter().map(|open| left(open, seen)).collect(),
                _ => Vec::new(),
            },
        });
    }
    // On a stage nothing else can happen, so it is over early.
    let is_over_early = is_alone && !waited.open.iter().any(|open| comes(open, is_alone));
    let mut why = match what {
        Awaited::Idle => format!("the program isn't idle after {after}"),
        Awaited::Text(text) if is_over_early => {
            format!(
                "nothing says {}, and nothing goes on that could change it",
                quoted(text)
            )
        }
        Awaited::Text(text) => format!("nothing says {} after {after}", quoted(text)),
        Awaited::Gone(text) => {
            let who = view.map_or("something".to_owned(), |line| called(&line.view));
            let still = format!("{who} still says {}", quoted(text));
            match is_over_early {
                true => format!("{still}, and nothing goes on that could change it"),
                false => format!("{still} after {after}"),
            }
        }
    };
    if let Awaited::Text(text) = what {
        let near = refusal::near_text(text, seen);
        if !near.is_empty() {
            why.push_str(&format!(". There is {}", near.join(", ")));
        }
    }
    let is_awaited = |open: &&Open| match what {
        Awaited::Idle => !open.is_endless,
        _ => true,
    };
    let (unanswered, open): (Vec<&Open>, Vec<&Open>) = waited
        .open
        .iter()
        .filter(is_awaited)
        .partition(|open| is_alone && open.kind == "request");
    for (all, before) in [
        (unanswered, "Nobody answers on a stage"),
        (open, "What goes on is"),
    ] {
        if all.is_empty() {
            continue;
        }
        let more = all.len().saturating_sub(NAMED);
        let named: Vec<String> = all
            .iter()
            .take(NAMED)
            .map(|open| tell(open, seen))
            .collect();
        why.push_str(&format!(". {before} {}", named.join(", ")));
        if more > 0 {
            why.push_str(&format!(" and {more} more"));
        }
    }
    Err(why)
}

/// Something that nobody waits for, and why.
fn left(open: &Open, seen: &Seen) -> String {
    let why = match open.kind.as_str() {
        "request" => "has no answer on a stage",
        _ if open.is_endless => "never ends",
        _ => "comes later",
    };
    format!("{why}: {}", tell(open, seen))
}

/// Whether something can change anything.
fn comes(open: &Open, is_alone: bool) -> bool {
    let is_only_motion = open.is_endless && open.kind == "motion";
    !(is_only_motion || is_alone && open.kind == "request")
}

/// `a timer every 1s at src/clock.mos:12:9`
fn tell(open: &Open, seen: &Seen) -> String {
    let what = match open.kind.as_str() {
        "timer" => {
            let long = open.every.map_or(String::new(), time);
            match (open.times > 0 || open.is_endless, open.due) {
                (true, _) | (_, None) => format!("a timer every {long}"),
                (false, Some(due)) => format!("a timer of {long} with {} left", time(due)),
            }
        }
        "frames" => "something for each frame".to_owned(),
        "work" => "code that runs in the background".to_owned(),
        "request" if open.what.is_empty() => "a request without an answer".to_owned(),
        "request" => format!("`{}`", open.what),
        "picture" => format!("the picture `{}`", open.what),
        "motion" => {
            let line = open.view.and_then(|view| seen.tree.line_of(view));
            let of = line.map_or(String::new(), |line| format!(" of {}", called(&line.view)));
            format!("the motion{of}")
        }
        "pointer" => "a hint or a long press that comes soon".to_owned(),
        "change" => "a change that isn't on the window yet".to_owned(),
        // A newer program can say more than what is known here.
        other => format!("{other} {}", open.what).trim_end().to_owned(),
    };
    let place = open.place.as_ref();
    let place = place.map_or(String::new(), |place| format!(" at {place}"));
    let more = match open.more {
        0 => String::new(),
        more => format!(" and {more} more there"),
    };
    format!("{what}{place}{more}")
}
