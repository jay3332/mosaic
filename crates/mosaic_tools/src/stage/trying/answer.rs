//! The answer of `mosaic try`: what was done, and after each action what is different.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::value::{Difference, Differs};

use super::super::Notes;
use super::{Changes, Happened, Moved, Step, Tried, ViewChange};
use crate::answer::{Answer, Exit};
use crate::files::shown;
use crate::style::{Style, printable};

/// Lines about views after one action, at most. A new page can have hundreds.
const LINES: usize = 40;

/// Views that only moved, each with its place, at most. Of more, only their number is told.
const MOVED: usize = 3;

/// Differences of one state after one action, at most.
const PARTS: usize = 6;

/// Names of what somebody could use, at most.
const USABLE: usize = 30;

/// The longest value of a state that is shown whole.
const LONG: usize = 90;

impl Tried {
    /// Whether every action could be done, and the program runs.
    pub fn is_done(&self) -> bool {
        self.left.is_empty() && self.notes.stop.is_none() && self.steps.iter().all(Step::is_done)
    }

    /// `Counter 390x844, dark`
    fn heading(&self) -> String {
        let around = crate::stage::Surroundings {
            size: None,
            ..self.around.clone()
        };
        let mut out = format!("{} {}x{}", self.name, self.size.width, self.size.height);
        let around = around.describe();
        if !around.is_empty() {
            out.push_str(&format!(", {around}"));
        }
        out
    }
}

impl Step {
    /// Whether it could be done, and the program still runs.
    pub fn is_done(&self) -> bool {
        self.refused.is_none() && self.stop.is_none()
    }

    /// Whether nothing at all is different.
    pub fn is_without_effect(&self) -> bool {
        self.is_done()
            && self.states.is_empty()
            && self.sent.is_empty()
            && self.outside.is_empty()
            && self.changes.is_empty()
            && self.focus.is_none()
            && self.problems.is_empty()
    }

    fn text(&self, tried: &Tried, style: Style, out: &mut String) {
        out.push_str(&style.bold(&format!("> {}", printable(&self.action))));
        out.push('\n');
        let mut line = |text: &str| {
            out.push_str("  ");
            out.push_str(text);
            out.push('\n');
        };
        if let Some(window) = &self.window {
            line(&printable(&format!("in the window {window}")));
        }
        if let Some(refused) = &self.refused {
            line(&format!(
                "{} {}",
                style.error("can't be done:"),
                printable(refused)
            ));
        }
        for state in &self.states {
            for part in state.parts.iter().take(PARTS) {
                line(&printable(&format!("{}{}", state.name, difference(part))));
            }
            if state.parts.len() > PARTS {
                let more = state.parts.len() - PARTS;
                line(&format!(
                    "{} is different in {more} more places",
                    state.name
                ));
            }
        }
        for sent in &self.sent {
            let before = match sent.before {
                0 => String::new(),
                1 => ", and one before it".to_owned(),
                count => format!(", and {count} before it"),
            };
            let event = format!("{} sent {}{before}", sent.name, short(&sent.event));
            line(&printable(&event));
        }
        outside(&self.outside, style, &mut line);
        views(&self.changes, style, &mut line);
        if let Some(focus) = &self.focus {
            match focus.as_str() {
                "" => line("nothing has the focus"),
                focus => line(&printable(&format!("focus: {focus}"))),
            }
        }
        if self.is_without_effect() {
            let why = self.why.as_ref().map(|why| format!(": {why}"));
            let text = format!("nothing changed{}", why.unwrap_or_default());
            line(&style.warning(&printable(&text)));
        }
        for problem in &self.problems {
            line(&tried.problem(problem, style));
        }
        if let Some(ms) = self.goes_on {
            line(&style.dim(&format!("goes on by itself after {}", time(ms))));
        }
        if let Some(stop) = &self.stop {
            out.push_str(&stop.text(&tried.notes.sources, style));
        }
    }
}

/// What is different about a value: `.name: "" -> "Ana"`.
fn difference(Differs { at, kind }: &Differs) -> String {
    let some = |items: &[String], count: usize| {
        let mut text = items
            .iter()
            .map(|item| short(item))
            .collect::<Vec<_>>()
            .join(", ");
        if count > items.len() {
            text.push_str(&format!(" and {} more", count - items.len()));
        }
        text
    };
    match kind {
        Difference::Other { from, to } => format!("{at}: {} -> {}", short(from), short(to)),
        Difference::New { items, count } => format!("{at}: + {}", some(items, *count)),
        Difference::Gone { items, count } => format!("{at}: - {}", some(items, *count)),
    }
}

/// What went out of the program.
fn outside(all: &[Happened], style: Style, line: &mut dyn FnMut(&str)) {
    for Happened { kind, what } in all {
        line(&format!("{} {}", style.info(kind), printable(&short(what))));
    }
}

/// What is different on the screen.
fn views(changes: &Changes, style: Style, line: &mut dyn FnMut(&str)) {
    let mut lines = Vec::new();
    for change in &changes.views {
        match change {
            ViewChange::New(tree) => {
                let text = tree.to_string();
                let new = text.lines().map(|text| {
                    let mark = if text.starts_with(' ') { " " } else { "+" };
                    style.good(&printable(&format!("{mark} {text}")))
                });
                lines.extend(new);
            }
            ViewChange::Gone { name, inside } => {
                let inside = match inside {
                    0 => String::new(),
                    1 => " with a view in it".to_owned(),
                    count => format!(" with {count} views in it"),
                };
                lines.push(style.bad(&printable(&format!("- {name}{inside}"))));
            }
            ViewChange::Other { name, parts, .. } => {
                let mut text = format!("~ {name}");
                let mut parts = parts.iter().peekable();
                if let Some(first) = parts.next_if(|part| part.name == "text") {
                    text.push_str(&format!(" -> {}", first.to));
                }
                for part in parts {
                    let (from, to) = (short(&part.from), short(&part.to));
                    text.push_str(&match (part.name, part.from.as_str(), part.to.as_str()) {
                        ("states", from, "") => format!(", no longer {from}"),
                        ("states", "", to) => format!(", now {to}"),
                        ("states", ..) => format!(", {from} -> {to}"),
                        (name, ..) => format!(", {name} {from} -> {to}"),
                    });
                }
                lines.push(printable(&text).into_owned());
            }
        }
    }
    let count = lines.len();
    lines.iter().take(LINES).for_each(|text| line(text));
    if count > LINES {
        line(&style.dim(&format!("… and {} more lines", count - LINES)));
    }
    match &changes.moved[..] {
        [] => {}
        few if few.len() <= MOVED && changes.views.is_empty() => {
            few.iter().for_each(|moved| line(&moved.text()));
        }
        many => {
            let names = many.iter().take(MOVED).map(|moved| moved.name.as_str());
            let mut text = format!("moved or resized: {}", names.collect::<Vec<_>>().join(", "));
            if many.len() > MOVED {
                text.push_str(&format!(" and {} more", many.len() - MOVED));
            }
            line(&style.dim(&printable(&text)));
        }
    }
}

impl Moved {
    fn text(&self) -> String {
        let ((from, small), (to, large)) = (self.from, self.to);
        let mut text = printable(&self.name).into_owned();
        if from != to {
            text.push_str(&format!(
                " moved {},{} -> {},{}",
                from.x, from.y, to.x, to.y
            ));
        }
        if small != large {
            text.push_str(&format!(
                " size {}x{} -> {}x{}",
                small.width, small.height, large.width, large.height
            ));
        }
        text
    }
}

impl Tried {
    fn problem(&self, (text, span): &(String, Option<mosaic_base::Span>), style: Style) -> String {
        let place = span.map(|span| format!("  at {}", self.notes.sources.locate(span)));
        let (kind, text) = text.split_once(": ").unwrap_or(("", text));
        format!(
            "{} {}{}",
            style.warning(&format!("problem: {kind}:")),
            printable(text),
            style.dim(&place.unwrap_or_default())
        )
    }
}

/// The middle of a long value is left out.
fn short(text: &str) -> String {
    let count = text.chars().count();
    if count <= LONG {
        return text.to_owned();
    }
    let start: String = text.chars().take(LONG * 2 / 3).collect();
    let end: String = text.chars().skip(count - LONG / 3).collect();
    format!("{start} … {end}")
}

/// A time for people.
fn time(ms: f64) -> String {
    match ms {
        ms if ms < 1000.0 => format!("{}ms", ms.ceil()),
        ms if ms < 60_000.0 => format!("{}s", (ms / 100.0).ceil() / 10.0),
        ms => format!("{}min", (ms / 6000.0).ceil() / 10.0),
    }
}

impl Answer for Tried {
    fn text(&self, style: Style) -> String {
        let mut out = format!("{}\n", style.bold(&printable(&self.heading())));
        let mut line = |text: &str| {
            out.push_str("  ");
            out.push_str(text);
            out.push('\n');
        };
        outside(&self.start, style, &mut line);
        match self.start_problems.len() {
            0 => {}
            // They have nothing to do with what is tried.
            count => {
                let text = format!("problems at the start: {count}. `mosaic tree` shows them");
                line(&style.warning(&text));
            }
        }
        if let Some(stop) = &self.start_stop {
            out.push_str(&stop.text(&self.notes.sources, style));
        }
        for step in &self.steps {
            step.text(self, style, &mut out);
        }
        if !self.usable.is_empty() {
            let mut names = self
                .usable
                .iter()
                .take(USABLE)
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            if self.usable.len() > USABLE {
                names.push_str(&format!(" and {} more", self.usable.len() - USABLE));
            }
            out.push_str(&format!("there is: {}\n", printable(&names)));
        } else if self.steps.is_empty() && self.left.is_empty() && self.start_stop.is_none() {
            out.push_str("there is nothing to click, to type into or to choose\n");
        }
        if !self.left.is_empty() {
            out.push_str(&format!(
                "not tried: {}\n",
                printable(&self.left.join("; "))
            ));
        }
        if self.with_tree {
            out.push_str(&style.bold("at the end:"));
            out.push('\n');
            out.push_str(&self.tree.to_string());
        }
        let refused = self
            .steps
            .iter()
            .filter(|step| step.refused.is_some())
            .count();
        if refused > 0 && self.steps.len() > 1 {
            let count = self.steps.len();
            out.push_str(&style.error(&format!("{refused} of {count} actions can't be done")));
            out.push('\n');
        }
        let is_calm = |step: &Step| step.is_done() && step.problems.is_empty();
        let is_calm_before = self.start_problems.is_empty() && self.start_stop.is_none();
        if is_calm_before && self.steps.iter().all(is_calm) {
            out.push_str("problems: none\n");
        }
        for file in &self.files {
            out.push_str(&file.text(style));
        }
        // What it printed stands with the action that made it do so.
        let rest = Notes {
            printed: Vec::new(),
            ..self.notes.clone()
        };
        out.push_str(&rest.rest_text(style));
        out
    }

    fn json(&self) -> Json {
        let sources = &self.notes.sources;
        let problems = |all: &[(String, Option<mosaic_base::Span>)]| {
            let all = all.iter().map(|(text, span)| {
                let (kind, message) = text.split_once(": ").unwrap_or(("", text));
                let mut fields = vec![
                    ("kind".to_owned(), Json::from(kind)),
                    ("message".to_owned(), message.into()),
                ];
                fields.extend(span.map(|span| ("source".into(), sources.locate(span).into())));
                Json::Obj(fields)
            });
            Json::Arr(all.collect())
        };
        let outside = |all: &[Happened]| {
            let all = all.iter();
            let all = all.map(|one| obj! { "kind" => one.kind, "what" => one.what.as_str() });
            Json::Arr(all.collect())
        };
        let steps = self.steps.iter().map(|step| {
            let states = step.states.iter().flat_map(|state| {
                state.parts.iter().map(|part| {
                    let mut fields = vec![
                        (
                            "name".to_owned(),
                            Json::from(format!("{}{}", state.name, part.at)),
                        ),
                        ("path".into(), state.path.as_str().into()),
                    ];
                    let mut add = |name: &str, value: Json| fields.push((name.to_owned(), value));
                    let texts = |all: &[String]| {
                        Json::Arr(all.iter().map(|text| text.as_str().into()).collect())
                    };
                    match &part.kind {
                        Difference::Other { from, to } => {
                            add("from", from.as_str().into());
                            add("to", to.as_str().into());
                        }
                        Difference::New { items, count } => {
                            add("new", texts(items));
                            add("count", (*count as u32).into());
                        }
                        Difference::Gone { items, count } => {
                            add("gone", texts(items));
                            add("count", (*count as u32).into());
                        }
                    }
                    Json::Obj(fields)
                })
            });
            let sent = step.sent.iter().map(|sent| {
                obj! {
                    "name" => sent.name.as_str(),
                    "path" => sent.path.as_str(),
                    "event" => sent.event.as_str(),
                    "before" => sent.before as u32,
                }
            });
            let mut fields = vec![
                ("action".to_owned(), Json::from(step.action.as_str())),
                ("ok".into(), step.is_done().into()),
                ("states".into(), Json::Arr(states.collect())),
                ("sent".into(), Json::Arr(sent.collect())),
                ("outside".into(), outside(&step.outside)),
                ("views".into(), step.changes.json(sources)),
                ("problems".into(), problems(&step.problems)),
            ];
            let mut add = |name: &str, value: Option<Json>| {
                fields.extend(value.map(|value| (name.to_owned(), value)));
            };
            add("window", step.window.as_deref().map(Json::from));
            add("error", step.refused.as_deref().map(Json::from));
            add("focus", step.focus.as_deref().map(Json::from));
            add("why", step.why.as_deref().map(Json::from));
            add("goes_on_after_ms", step.goes_on.map(Json::from));
            add("stopped", step.stop.as_ref().map(|stop| stop.json(sources)));
            Json::Obj(fields)
        });
        let mut fields = vec![
            ("ok".to_owned(), Json::from(self.exit() == Exit::Fine)),
            ("name".into(), self.name.as_str().into()),
            ("around".into(), self.around.describe().into()),
            ("width".into(), f64::from(self.size.width).into()),
            ("height".into(), f64::from(self.size.height).into()),
            ("start".into(), outside(&self.start)),
            ("start_problems".into(), problems(&self.start_problems)),
            ("steps".into(), Json::Arr(steps.collect())),
            (
                "not_tried".into(),
                Json::Arr(self.left.iter().map(|text| text.as_str().into()).collect()),
            ),
            ("tree".into(), self.tree.json(sources)),
        ];
        let pictures = self.files.iter().map(|file| {
            let path = file.path.as_ref().map(|path| shown(path));
            obj! {
                "path" => path,
                "width" => file.width,
                "height" => file.height,
                "scale" => f64::from(file.scale),
                "smaller" => file.is_smaller,
                "steps" => Json::Arr(file.shots.iter().map(|(at, _)| (*at as u32).into()).collect()),
            }
        });
        fields.push(("pictures".into(), Json::Arr(pictures.collect())));
        fields.extend(self.notes.json());
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        match self.is_done() {
            true => Exit::Fine,
            false => Exit::Problem,
        }
    }
}
