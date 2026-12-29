//! The two forms of the answers.

use mosaic_base::json::Json;
use mosaic_base::{SourceMap, Span};

use super::value::number_of;
use super::{Now, Origin, Ran, Reason, Said, Step, Update, Updates, Used, Why};
use crate::answer::{Answer, Exit};
use crate::stage::{Notes, stop_text};
use crate::style::{Style, printable, width};

/// Columns with two spaces between them. The last one has no end. Cells that are too long don't push the others away.
pub(crate) fn columns(rows: &[Vec<String>], indent: usize) -> String {
    const LONGEST: usize = 44;
    let count = rows.iter().map(Vec::len).max().unwrap_or_default();
    let widest = |column: usize| {
        let widths = rows
            .iter()
            .filter_map(|row| row.get(column))
            .map(|cell| width(cell));
        widths
            .filter(|width| *width <= LONGEST)
            .max()
            .unwrap_or_default()
    };
    let widths: Vec<usize> = (0..count).map(widest).collect();
    let mut out = String::new();
    for row in rows {
        let mut line = " ".repeat(indent);
        for (cell, room) in row.iter().zip(&widths) {
            line.push_str(cell);
            line.push_str(&" ".repeat(room.saturating_sub(width(cell)) + 2));
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

pub(crate) fn place_of(sources: &SourceMap, place: Span) -> String {
    sources.locate(place)
}

/// Everything about a stage that matters for the answer. Problems of the program are for `tree`.
pub(crate) fn notes_json(notes: &Notes) -> Vec<(String, Json)> {
    let mut fields = notes.json();
    fields.retain(|(name, _)| name != "problems");
    fields
}

pub(crate) fn notes_text(notes: &Notes, style: Style) -> String {
    let stop = notes.stop.as_ref().map(|stop| stop_text(stop, style));
    stop.unwrap_or_default() + &notes.rest_text(style)
}

impl Why {
    /// `the template Danger, src/look.mos:3:22`
    fn origin(&self, said: &Said, style: Style) -> String {
        let when = said.when.as_ref().map(|when| format!(" when {when}"));
        let place = place_of(&self.sources, said.place);
        printable(&format!("{}{}, ", said.origin, when.unwrap_or_default())).into_owned()
            + &style.dim(&place)
    }

    fn said_text(&self, said: &Said, value: &str, style: Style) -> Vec<String> {
        let name = said.now.name();
        let name = match said.now {
            Now::Decides => style.good(name),
            Now::Perhaps => style.warning(name),
            Now::No | Now::Weaker => style.dim(name),
        };
        let text = printable(&short(&said.text)).into_owned();
        // What it is now is in the heading already for what decides.
        let now = said
            .value
            .as_deref()
            .filter(|now| *now != value && !said.text.ends_with(now));
        let text = match now.filter(|_| said.now != Now::Decides) {
            Some(now) => format!("{text} {}", style.dim(&format!("= {}", printable(now)))),
            None => text,
        };
        vec![name, text, self.origin(said, style)]
    }

    fn reason_text(&self, reason: &Reason, style: Style) -> String {
        let own = reason.component.as_ref();
        let own = own.map(|component| format!(", a property of {component}"));
        let mut out = format!(
            "{} of {} is {}{}\n",
            style.bold(&reason.property),
            printable(&self.view),
            style.bold(&printable(&reason.value)),
            own.unwrap_or_default()
        );
        if let Some(around) = &reason.around {
            out.push_str(&format!("  from {} around it\n", printable(around)));
        }
        let rows = reason
            .chain
            .iter()
            .map(|said| self.said_text(said, &reason.value, style));
        out.push_str(&columns(&rows.collect::<Vec<_>>(), 2));
        if reason.chain.is_empty() && reason.steps.is_empty() {
            out.push_str("  nothing says anything about it, so it has its default\n");
        }
        if !reason.steps.is_empty() {
            out.push_str("steps\n");
            let rows = reason.steps.iter().map(|step| {
                let size = step.size.map(|size| number_of(size) + "px");
                vec![
                    step.name.to_owned(),
                    size.unwrap_or_default(),
                    printable(&step.text).into_owned(),
                ]
            });
            out.push_str(&columns(&rows.collect::<Vec<_>>(), 2));
        }
        if !reason.uses.is_empty() {
            out.push_str("made from\n");
            let rows = reason.uses.iter().map(|used| {
                let value = used
                    .value
                    .as_ref()
                    .map(|value| format!(" = {}", printable(&short(value))));
                let mut rest = format!("{} of {}", used.kind, used.of);
                if let Some(text) = &used.text
                    && used.value.as_ref() != Some(text)
                {
                    rest.push_str(&format!(": {}", printable(text)));
                }
                if let Some(place) = used.place {
                    rest.push_str(&format!(", {}", style.dim(&place_of(&self.sources, place))));
                }
                vec![format!("{}{}", used.name, value.unwrap_or_default()), rest]
            });
            out.push_str(&columns(&rows.collect::<Vec<_>>(), 2));
        }
        out
    }

    /// One line for each property.
    fn overview_text(&self, style: Style) -> String {
        let rows = self.reasons.iter().map(|reason| {
            let mut row = vec![
                reason.property.clone(),
                printable(&short(&reason.value)).into_owned(),
            ];
            let decides = reason.decides();
            match (decides, &reason.around) {
                (Some(said), around) => {
                    let mut text = printable(&short(&said.text)).into_owned();
                    if text == reason.value {
                        text.clear();
                    } else {
                        text.push_str(", ");
                    }
                    let around = around.as_ref().map(|around| format!("{around}: "));
                    row.push(
                        printable(&around.unwrap_or_default()).into_owned()
                            + &text
                            + &self.origin(said, style),
                    );
                }
                (None, _) if reason.chain.iter().any(|said| said.now == Now::Perhaps) => {
                    let many = reason.chain.iter().filter(|said| said.now == Now::Perhaps);
                    row.push(format!("one of {} that depend on conditions", many.count()));
                }
                (None, _) => {
                    // The step before the result says how it came about.
                    let last = reason
                        .steps
                        .iter()
                        .rev()
                        .find(|step| step.name != "result" && step.name != "limit");
                    row.push(match last {
                        Some(step) => format!("{}: {}", step.name, printable(&step.text)),
                        None => "its default, because nothing that is said counts now".to_owned(),
                    });
                }
            }
            row
        });
        columns(&rows.collect::<Vec<_>>(), 2)
    }
}

/// At most 60 characters of a text.
fn short(text: &str) -> String {
    match text.char_indices().nth(60) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl Answer for Why {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        let mut place = format!(
            "{}, {} {}",
            place_of(&self.sources, self.place),
            self.name,
            self.around
        );
        if self.others > 0 {
            place.push_str(&format!(", and {} more like it", self.others));
        }
        if self.is_overview {
            out.push_str(&format!(
                "{}  {}\n",
                style.bold(&printable(&self.view)),
                style.dim(&printable(&place))
            ));
            out.push_str(&self.overview_text(style));
        } else {
            let reasons = self
                .reasons
                .iter()
                .map(|reason| self.reason_text(reason, style));
            out.push_str(&reasons.collect::<Vec<_>>().join("\n"));
            out.push_str(&format!(
                "{}\n",
                style.dim(&printable(&format!("seen at {place}")))
            ));
        }
        out + &notes_text(&self.notes, style)
    }

    fn json(&self) -> Json {
        let mut fields = vec![
            ("ok".into(), (self.exit() == Exit::Fine).into()),
            ("name".into(), self.name.as_str().into()),
            ("around".into(), self.around.as_str().into()),
            ("view".into(), self.view.as_str().into()),
            ("source".into(), place_of(&self.sources, self.place).into()),
            ("others".into(), self.others.into()),
        ];
        let reasons = self.reasons.iter().map(|reason| reason.json(&self.sources));
        fields.push(("properties".into(), Json::Arr(reasons.collect())));
        fields.extend(notes_json(&self.notes));
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        self.notes.exit()
    }
}

impl Reason {
    fn json(&self, sources: &SourceMap) -> Json {
        let mut fields = vec![
            ("name".into(), self.property.as_str().into()),
            ("value".into(), self.value.as_str().into()),
        ];
        if let Some(component) = &self.component {
            fields.push(("property_of".into(), component.as_str().into()));
        }
        if let Some(around) = &self.around {
            fields.push(("inherited_from".into(), around.as_str().into()));
        }
        let chain = self.chain.iter().map(|said| said.json(sources));
        fields.push(("chain".into(), Json::Arr(chain.collect())));
        let uses = self.uses.iter().map(|used| used.json(sources));
        fields.push(("made_from".into(), Json::Arr(uses.collect())));
        if !self.steps.is_empty() {
            fields.push((
                "steps".into(),
                Json::Arr(self.steps.iter().map(Step::json).collect()),
            ));
        }
        Json::Obj(fields)
    }
}

impl Said {
    fn json(&self, sources: &SourceMap) -> Json {
        let kind = match &self.origin {
            Origin::Argument(_) => "argument",
            Origin::Template { theme: None, .. } => "template",
            Origin::Template { .. } => "theme",
            Origin::Root(_) => "root",
            Origin::Default(_) => "default",
        };
        let mut fields = vec![
            ("counts".into(), self.now.name().into()),
            ("text".into(), self.text.as_str().into()),
            ("kind".into(), kind.into()),
            ("from".into(), self.origin.to_string().into()),
            ("source".into(), place_of(sources, self.place).into()),
        ];
        if let Some(value) = &self.value {
            fields.push(("value".into(), value.as_str().into()));
        }
        if let Some(when) = &self.when {
            fields.push(("when".into(), when.as_str().into()));
        }
        Json::Obj(fields)
    }
}

impl Used {
    fn json(&self, sources: &SourceMap) -> Json {
        let mut fields = vec![
            ("kind".into(), self.kind.into()),
            ("name".into(), self.name.as_str().into()),
            ("of".into(), self.of.as_str().into()),
        ];
        for (name, text) in [("value", &self.value), ("text", &self.text)] {
            if let Some(text) = text {
                fields.push((name.into(), text.as_str().into()));
            }
        }
        if let Some(place) = self.place {
            fields.push(("source".into(), place_of(sources, place).into()));
        }
        Json::Obj(fields)
    }
}

impl Step {
    fn json(&self) -> Json {
        let mut fields = vec![("name".into(), self.name.into())];
        if let Some(size) = self.size {
            let rounded = (f64::from(size) * 100.0).round() / 100.0;
            fields.push(("size".into(), rounded.into()));
        }
        if !self.text.is_empty() {
            fields.push(("text".into(), self.text.as_str().into()));
        }
        Json::Obj(fields)
    }
}

impl Update {
    fn text(&self, sources: &SourceMap, style: Style) -> String {
        let mut out = format!("{}\n", style.bold(&printable(&self.action)));
        if let Some(refused) = &self.refused {
            return out + &format!("  {}: {}\n", style.error("not done"), printable(refused));
        }
        let causes: Vec<Vec<String>> = self
            .states
            .iter()
            .map(|state| {
                let by = state.by.iter().map(|(function, place)| {
                    format!("{function}, {}", style.dim(&place_of(sources, *place)))
                });
                let change = format!("{} → {}", short(&state.from), short(&state.to));
                vec![
                    state.name.clone(),
                    printable(&change).into_owned(),
                    by.collect::<Vec<_>>().join("; "),
                ]
            })
            .collect();
        if !causes.is_empty() {
            out.push_str(&format!("  {}\n", style.dim("changed")));
            out.push_str(&columns(&causes, 4));
        }
        if !self.ran.is_empty() {
            out.push_str(&format!("  {}\n", style.dim("updated")));
            let rows = self.ran.iter().map(|ran| {
                let times = if ran.count > 1 {
                    format!(", {} views", ran.count)
                } else {
                    String::new()
                };
                let same = if ran.is_seen {
                    ""
                } else {
                    ", with nothing new to see"
                };
                vec![
                    ran.view.clone(),
                    ran.part.clone(),
                    format!(
                        "because of {}{times}{same}, {}",
                        ran.because.join(", "),
                        style.dim(&place_of(sources, ran.place))
                    ),
                ]
            });
            out.push_str(&columns(&rows.collect::<Vec<_>>(), 4));
        }
        for (name, views) in [("new", &self.made), ("gone", &self.removed)] {
            if !views.is_empty() {
                out.push_str(&format!("  {}\n", style.dim(name)));
                views
                    .iter()
                    .for_each(|view| out.push_str(&format!("    {}\n", printable(view))));
            }
        }
        if self.is_nothing() {
            out.push_str("  no view was updated\n");
        }
        out
    }

    fn is_nothing(&self) -> bool {
        self.ran.is_empty() && self.made.is_empty() && self.removed.is_empty()
    }

    pub(crate) fn json(&self, sources: &SourceMap) -> Json {
        let texts =
            |all: &[String]| Json::Arr(all.iter().map(|text| text.as_str().into()).collect());
        let states = self.states.iter().map(|state| {
            let by = state.by.iter().map(|(function, place)| {
                Json::Obj(vec![
                    ("function".into(), function.as_str().into()),
                    ("source".into(), place_of(sources, *place).into()),
                ])
            });
            Json::Obj(vec![
                ("name".into(), state.name.as_str().into()),
                ("from".into(), state.from.as_str().into()),
                ("to".into(), state.to.as_str().into()),
                ("by".into(), Json::Arr(by.collect())),
            ])
        });
        let ran = self.ran.iter().map(|ran: &Ran| {
            Json::Obj(vec![
                ("view".into(), ran.view.as_str().into()),
                ("part".into(), ran.part.as_str().into()),
                ("because".into(), texts(&ran.because)),
                ("source".into(), place_of(sources, ran.place).into()),
                ("count".into(), ran.count.into()),
                ("seen".into(), ran.is_seen.into()),
            ])
        });
        let mut fields = vec![
            ("action".into(), self.action.as_str().into()),
            ("changed".into(), Json::Arr(states.collect())),
            ("updated".into(), Json::Arr(ran.collect())),
            ("new".into(), texts(&self.made)),
            ("gone".into(), texts(&self.removed)),
        ];
        if let Some(refused) = &self.refused {
            fields.push(("refused".into(), refused.as_str().into()));
        }
        Json::Obj(fields)
    }
}

impl Answer for Updates {
    fn text(&self, style: Style) -> String {
        let steps = self
            .steps
            .iter()
            .map(|step| step.text(&self.sources, style));
        let mut out = steps.collect::<Vec<_>>().join("\n");
        if self.steps.is_empty() {
            out.push_str(&format!("nothing was done to {}\n", self.name));
        }
        out + &notes_text(&self.notes, style)
    }

    fn json(&self) -> Json {
        let steps = self.steps.iter().map(|step| step.json(&self.sources));
        let mut fields = vec![
            ("ok".into(), (self.exit() == Exit::Fine).into()),
            ("name".into(), self.name.as_str().into()),
            ("steps".into(), Json::Arr(steps.collect())),
        ];
        fields.extend(notes_json(&self.notes));
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        let is_refused = self.steps.iter().any(|step| step.refused.is_some());
        self.notes.exit().max(if is_refused {
            Exit::Problem
        } else {
            Exit::Fine
        })
    }
}
