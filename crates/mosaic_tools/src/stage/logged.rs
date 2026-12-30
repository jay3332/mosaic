//! The answer of `mosaic log`: what has happened in a program that is running.

use std::time::{SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::tools::Action;
use mosaic_live::{Logged, Program, Question, Stop};
#[cfg(not(target_family = "wasm"))]
use mosaic_tui::utc_offset;

use super::notes::{stop_json, stop_text};
use super::seen::OLD;
use super::trying::{difference, state_json, time};
use crate::answer::{Answer, Exit, Failure};
use crate::live;
use crate::report::count;
use crate::style::{Style, printable};

/// The playground in a browser has no programs that run elsewhere, so nobody reads a time there.
#[cfg(target_family = "wasm")]
fn utc_offset(_: f64) -> f64 {
    0.0
}

/// So many lines are shown to people. Programs get all of them.
const MOST: usize = 200;

/// Longer than any program runs, in ms. JSON has no infinity.
const EVER: f64 = 1e15;

/// What has happened, the oldest first.
#[derive(Clone, Debug)]
pub struct Lines {
    /// What the program is called.
    pub name: String,
    /// See [`Logged`].
    pub lines: Vec<Logged>,
    /// How many there were before.
    pub left_out: u64,
    /// For how many ms everything is noted.
    pub noted: f64,
    /// When this was asked, in ms since 1970.
    pub now: f64,
    /// The files have been changed since, but have mistakes now.
    pub is_old: bool,
    /// Why the program has stopped.
    pub stop: Option<Stop>,
}

impl Lines {
    /// Reads `30s` as a time in ms.
    ///
    /// # Errors
    /// When it isn't one.
    pub fn since(text: &str) -> Result<f64, Failure> {
        Action::duration(text).ok_or_else(|| {
            let failure = Failure::usage(format!("`{text}` isn't a time"));
            failure.hint("Write it like `--since 30s`, `500ms` or `5min`.")
        })
    }

    /// What has happened in the last so many ms, or since it is noted.
    ///
    /// # Errors
    /// When the program doesn't answer.
    pub fn of(program: &mut dyn Program, within: Option<f64>) -> Result<Self, Failure> {
        let moment = program.ask(&Question {
            log: Some(within.unwrap_or(EVER)),
            ..Question::default()
        });
        let moment = moment.map_err(live::failure)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        Ok(Self {
            name: super::heading(&moment),
            lines: moment.log,
            left_out: moment.log_left_out,
            noted: moment.log_noted,
            now: now.unwrap_or_default().as_secs_f64() * 1000.0,
            is_old: moment.is_old,
            stop: moment.stop,
        })
    }

    /// When a line began, as a clock in this place shows it: `14:02:11.250`.
    fn clock(&self, line: &Logged) -> String {
        let at = self.now - line.ago;
        let ms = (at + utc_offset(at)).max(0.0) as u64;
        let (s, ms) = (ms / 1000, ms % 1000);
        let (hours, minutes) = (s / 3600 % 24, s / 60 % 60);
        format!("{hours:02}:{minutes:02}:{:02}.{ms:03}", s % 60)
    }
}

/// What a line says about its time: `3 views updated, 1.2 ms`.
fn beside(line: &Logged) -> String {
    let mut parts = Vec::new();
    if line.by_tool {
        parts.push("by a tool".to_owned());
    }
    if line.again > 0 {
        let times = line.again + 1;
        parts.push(match line.lasted {
            lasted if lasted < 1.0 => format!("{times} times"),
            lasted => format!("{times} times in {}", time(lasted)),
        });
    }
    if line.updated > 0 {
        parts.push(format!("{} updated", count(line.updated as usize, "view")));
    }
    if line.took >= 0.1 {
        parts.push(match line.took {
            took if took < 10.0 => format!("{took:.1}ms"),
            took => time(took),
        });
    }
    parts.join(", ")
}

impl Answer for Lines {
    fn text(&self, style: Style) -> String {
        let mut out = format!("{}\n", style.bold(&printable(&self.name)));
        if self.is_old {
            out.push_str(&format!("{OLD}\n"));
        }
        let shown = &self.lines[self.lines.len().saturating_sub(MOST)..];
        let before = self.left_out + (self.lines.len() - shown.len()) as u64;
        if before > 0 {
            let text = format!("… {} before", count(before as usize, "line"));
            out.push_str(&format!("{}\n", style.dim(&text)));
        }
        for line in shown {
            let mut text = line.what.clone();
            if !line.data.is_empty() {
                text.push_str(&format!(" {}", line.data));
            }
            let beside = beside(line);
            let beside = match beside.is_empty() {
                true => String::new(),
                false => style.dim(&format!("  {beside}")),
            };
            let clock = style.dim(&self.clock(line));
            out.push_str(&format!("{clock}  {}{beside}\n", printable(&text)));
            let mut add = |text: &str| out.push_str(&format!("  {text}\n"));
            for state in &line.changed {
                for part in &state.parts {
                    let text = format!("{}{}", state.name, difference(part));
                    add(&printable(&text));
                }
            }
            for sent in &line.sent {
                add(&printable(&format!("{} sent {}", sent.name, sent.event)));
            }
            if let Some(why) = &line.why {
                add(&style.warning(&printable(why)));
            }
        }
        if shown.is_empty() {
            let noted = time(self.noted);
            out.push_str(&format!(
                "nothing has happened that is noted, for {noted}\n"
            ));
            out.push_str(&style.dim(
                "A program notes what happens from the first time on that a tool looks at it.\n",
            ));
        }
        if let Some(stop) = &self.stop {
            out.push_str(&stop_text(stop, style));
        }
        out
    }

    fn json(&self) -> Json {
        let line = |line: &Logged| {
            let states = line.changed.iter().flat_map(state_json);
            let sent = line.sent.iter().map(|sent| {
                obj! {
                    "name" => sent.name.as_str(),
                    "path" => sent.path.as_str(),
                    "event" => sent.event.as_str(),
                    "before" => sent.before,
                }
            });
            obj! {
                "at" => (self.now - line.ago).round(),
                "what" => line.what.as_str(),
                "data" => line.data.as_str(),
                "by_tool" => line.by_tool,
                "times" => line.again + 1,
                "lasted_ms" => line.lasted,
                "took_ms" => line.took,
                "views_updated" => line.updated,
                "states" => Json::Arr(states.collect()),
                "sent" => Json::Arr(sent.collect()),
                "why" => line.why.as_deref(),
            }
        };
        let mut fields = vec![
            ("ok".to_owned(), Json::from(self.exit() == Exit::Fine)),
            ("name".into(), self.name.as_str().into()),
            (
                "lines".into(),
                Json::Arr(self.lines.iter().map(line).collect()),
            ),
            ("left_out".into(), (self.left_out as f64).into()),
            ("noted_ms".into(), self.noted.into()),
        ];
        fields.extend(self.is_old.then(|| ("is_old".into(), true.into())));
        fields.extend(
            self.stop
                .iter()
                .map(|stop| ("stopped".into(), stop_json(stop))),
        );
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        match self.stop {
            None => Exit::Fine,
            Some(_) => Exit::Problem,
        }
    }
}
