//! The two forms of the answer.

use std::time::Duration;

use mosaic_base::Span;
use mosaic_base::json::Json;
use mosaic_interp::tools::Took;

use super::{Cost, Profile};
use crate::answer::{Answer, Exit};
use crate::style::{Style, printable};
use crate::why::{columns, notes_json, notes_text, place_of};

/// Lines with less than this part of all steps aren't worth a look.
const LEAST: f64 = 0.02;

/// How many lines there are of each kind at most.
const MOST: usize = 8;

fn milliseconds(time: Duration) -> f64 {
    (time.as_secs_f64() * 1e5).round() / 100.0
}

/// `1,204,000`
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn steps(n: u64) -> String {
    match n {
        1 => "1 step".to_owned(),
        n => format!("{} steps", grouped(n)),
    }
}

impl Profile {
    /// What is worth a look among places or functions: those with the most steps, and those that take long.
    fn worth<'a>(
        &self,
        all: &'a [(String, Span, Took)],
        whole: Took,
    ) -> Vec<&'a (String, Span, Took)> {
        if self.shows_all {
            return all.iter().collect();
        }
        let part = |took: &Took| {
            let steps = took.steps as f64 / whole.steps.max(1) as f64;
            let time = took.time.as_secs_f64() / whole.time.as_secs_f64().max(1e-9);
            steps.max(time)
        };
        let mut worth: Vec<_> = all.iter().filter(|one| part(&one.2) >= LEAST).collect();
        worth.sort_by(|a, b| part(&b.2).total_cmp(&part(&a.2)));
        worth.truncate(MOST);
        worth
    }

    fn table(&self, all: &[(String, Span, Took)], whole: Took, style: Style) -> String {
        let rows = self
            .worth(all, whole)
            .into_iter()
            .map(|(name, place, took)| {
                let percent = 100.0 * took.time.as_secs_f64() / whole.time.as_secs_f64().max(1e-9);
                vec![
                    format!("{:>3}%", percent.round().min(100.0)),
                    format!("{:>9}", grouped(took.steps)),
                    printable(name).into_owned(),
                    style.dim(&place_of(&self.sources, *place)),
                ]
            });
        columns(&rows.collect::<Vec<_>>(), 4)
    }

    fn cost_text(&self, cost: &Cost, style: Style) -> String {
        let update = &cost.update;
        let mut out = format!("{}\n", style.bold(&printable(&update.action)));
        if let Some(refused) = &update.refused {
            return out + &format!("  {}: {}\n", style.error("not done"), printable(refused));
        }
        let code = &cost.code;
        out.push_str(&format!(
            "  {} ms, {} ms of it in code, which took {}\n",
            milliseconds(cost.time),
            milliseconds(code.all.time),
            steps(code.all.steps)
        ));
        if code.all.steps > 0 {
            let own = |all: &[(String, Span, Took)]| -> Vec<(String, Span, Took)> {
                let own = all.iter().filter(|(_, place, _)| self.is_own(*place));
                own.cloned().collect()
            };
            for (title, list) in [
                ("time, steps and place", code.places.clone()),
                ("functions with all that they call", own(&code.functions)),
            ] {
                let table = self.table(&list, code.all, style);
                if !table.is_empty() {
                    out.push_str(&format!("  {}\n{table}", style.dim(title)));
                }
            }
        }
        let vain = update.ran.iter().filter(|ran| !ran.is_seen);
        let vain: Vec<Vec<String>> = vain
            .map(|ran| {
                let times = match ran.count {
                    1 => "once".to_owned(),
                    n => format!("{} times", grouped(n as u64)),
                };
                vec![
                    ran.view.clone(),
                    ran.part.clone(),
                    format!(
                        "{times}, because of {}, {}",
                        ran.because.join(", "),
                        style.dim(&place_of(&self.sources, ran.place))
                    ),
                ]
            })
            .collect();
        if !vain.is_empty() {
            let title = "ran again and gave the same as before";
            out.push_str(&format!("  {}\n{}", style.dim(title), columns(&vain, 4)));
        }
        out
    }

    fn cost_json(&self, cost: &Cost) -> Json {
        let list = |all: &[(String, Span, Took)]| {
            let all = self.worth(all, cost.code.all).into_iter();
            let all = all.map(|(name, place, took)| {
                Json::Obj(vec![
                    ("function".into(), name.as_str().into()),
                    ("source".into(), place_of(&self.sources, *place).into()),
                    ("steps".into(), (took.steps as f64).into()),
                    ("ms".into(), milliseconds(took.time).into()),
                ])
            });
            Json::Arr(all.collect())
        };
        let code = &cost.code;
        let mut fields = vec![
            ("action".into(), cost.update.action.as_str().into()),
            ("ms".into(), milliseconds(cost.time).into()),
            ("code_ms".into(), milliseconds(code.all.time).into()),
            ("steps".into(), (code.all.steps as f64).into()),
            ("places".into(), list(&code.places)),
            ("functions".into(), list(&code.functions)),
        ];
        // What changed and what ran again is written as `mosaic why --updates` has it.
        if let Json::Obj(update) = cost.update.json(&self.sources) {
            let wanted = ["changed", "updated", "refused"];
            fields.extend(
                update
                    .into_iter()
                    .filter(|(name, _)| wanted.contains(&&**name)),
            );
        }
        Json::Obj(fields)
    }
}

impl Answer for Profile {
    fn text(&self, style: Style) -> String {
        let actions = self.actions.iter().map(|cost| self.cost_text(cost, style));
        let mut out = actions.collect::<Vec<_>>().join("\n");
        if self.actions.len() == 1 {
            let hint = "name what somebody does, to see what it costs: `mosaic profile App 'click button \"Add\"'`";
            out.push_str(&format!("\n{}\n", style.dim(hint)));
        }
        out + &notes_text(&self.notes, style)
    }

    fn json(&self) -> Json {
        let actions = self.actions.iter().map(|cost| self.cost_json(cost));
        let mut fields = vec![
            ("ok".into(), (self.exit() == Exit::Fine).into()),
            ("name".into(), self.name.as_str().into()),
            ("actions".into(), Json::Arr(actions.collect())),
        ];
        fields.extend(notes_json(&self.notes));
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        let mut updates = self.actions.iter().map(|cost| &cost.update);
        let is_refused = updates.any(|update| update.refused.is_some());
        self.notes.exit().max(if is_refused {
            Exit::Problem
        } else {
            Exit::Fine
        })
    }
}
