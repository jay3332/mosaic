//! What the command says: short enough to be read whole, with the most important first, for people and for programs.

use std::fmt::Write as _;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::codes::wcag::Level;

use super::{Audit, Finding, Outcome, PAGE, Row, place};
use crate::answer::{Answer, Exit};
use crate::report::count;
use crate::style::{Style, printable, prose};

/// So many findings of a criterion are shown, and so many more places of each.
const FINDINGS: usize = 5;
const PLACES: usize = 5;

/// Findings that one change is likely to solve: the same is measured, and the same has to be done.
pub(super) struct Group<'a> {
    pub first: &'a Finding,
    /// Where the others are.
    pub also: Vec<Span>,
}

/// The ones with the most places first.
pub(super) fn groups(findings: &[Finding]) -> Vec<Group<'_>> {
    let mut all: Vec<Group<'_>> = Vec::new();
    for one in findings {
        let like = all.iter().position(|group| {
            let first = group.first;
            let is_measured = one.measured.is_some() && one.measured == first.measured;
            first.change == one.change && (is_measured || first.message == one.message)
        });
        match (like, one.span) {
            (Some(at), Some(span)) => all[at].also.push(span),
            _ => all.push(Group {
                first: one,
                also: Vec::new(),
            }),
        }
    }
    all.sort_by_key(|group| std::cmp::Reverse(group.also.len()));
    all
}

impl Audit<'_> {
    pub(super) fn summary(&self) -> String {
        let all = [
            Outcome::Broken,
            Outcome::Held,
            Outcome::Open,
            Outcome::Absent,
        ];
        let parts = all.map(|outcome| format!("{} {}", self.count(outcome), outcome.name()));
        format!("{} criteria: {}", self.rows.len(), parts.join(", "))
    }

    /// The criteria that something breaks. Those of level A first, which more people need, and then those with the most places.
    fn failed(&self) -> Vec<&Row> {
        let rows = self.rows.iter();
        let mut rows: Vec<&Row> = rows.filter(|row| row.outcome == Outcome::Broken).collect();
        rows.sort_by_key(|row| {
            let is_second = row.criterion.level != Level::A;
            (is_second, std::cmp::Reverse(row.findings.len()))
        });
        rows
    }

    /// Whether [`overview`](Self::overview) shows only a part of what was found.
    pub fn is_cut(&self) -> bool {
        let rows = self.rows.iter().map(|row| &row.findings);
        rows.chain([&self.advice]).any(|findings| {
            let all = groups(findings);
            all.len() > FINDINGS || all.iter().any(|group| group.also.len() > PLACES)
        })
    }

    /// The numbers of the criteria, what is wrong, and what wasn't tried.
    pub fn overview(&self, style: Style) -> String {
        let failed = self.failed();
        let verdict = match failed.len() {
            0 => "nothing failed".to_owned(),
            1 => "1 criterion failed".to_owned(),
            many => format!("{many} criteria failed"),
        };
        let mut out = format!(
            "WCAG {} for {}: {}\n{}. {} tried, {:.2} s\n",
            self.standard.name(),
            self.workspace.name(),
            match self.exit() {
                Exit::Fine => style.good(&verdict),
                _ => style.error(&verdict),
            },
            self.summary(),
            count(self.states, "state"),
            self.time.as_secs_f64()
        );
        for why in &self.not_tried {
            let _ = writeln!(out, "{}: {}", style.warning("not tried"), printable(why));
        }
        for row in failed {
            let one = row.criterion;
            let _ = write!(
                out,
                "\n{} {}, level {}",
                style.bad(one.number),
                style.bold(one.name),
                one.level.name()
            );
            if row.findings.is_empty() {
                let _ = write!(out, "\n  {}\n", printable(&row.how));
            } else {
                let _ = writeln!(out, ", {}", count(row.findings.len(), "place"));
            }
            self.lines(&mut out, &row.findings, style);
        }
        if !self.advice.is_empty() {
            let _ = writeln!(out, "\n{}, which breaks no criterion", style.bold("Advice"));
            self.lines(&mut out, &self.advice, style);
        }
        out
    }

    fn lines(&self, out: &mut String, findings: &[Finding], style: Style) {
        let mut line = |text: &str, first: usize| {
            let text = style.wrap(&printable(text), first, first + 2);
            let _ = writeln!(out, "{}{text}", " ".repeat(first));
        };
        let all = groups(findings);
        for group in all.iter().take(FINDINGS) {
            let one = group.first;
            let place = one.span.map(|span| self.at(span) + ": ");
            line(&(place.unwrap_or_default() + &one.message), 2);
            if !one.change.is_empty() {
                line(&format!("change: {}", one.change), 4);
            }
            if let Some(seen) = seen(one) {
                line(&format!("seen: {seen}"), 4);
            }
            if !group.also.is_empty() {
                let places = group.also.iter().take(PLACES);
                let places: Vec<String> = places.map(|span| self.at(*span)).collect();
                let more = group.also.len() - places.len();
                let more = match more {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                line(&format!("also: {}{more}", places.join(", ")), 4);
            }
        }
        if all.len() > FINDINGS {
            let left = all[FINDINGS..].iter().map(|group| 1 + group.also.len());
            line(
                &format!("and {} more", count(left.sum::<usize>(), "place")),
                2,
            );
        }
    }
}

/// Where something was seen first, and in how many other states and windows.
pub(super) fn seen(finding: &Finding) -> Option<String> {
    let first = finding.seen.first()?;
    Some(match finding.seen.len() - 1 {
        0 => first.clone(),
        more => format!("{first}, and {more} more"),
    })
}

impl Answer for Audit<'_> {
    fn text(&self, style: Style) -> String {
        let mut out = self.overview(style);
        let is_kept = place(self.workspace).is_some();
        let rest = match is_kept {
            true => style.name(PAGE),
            false => prose("`mosaic audit --json`", style),
        };
        let open = self.rows.iter().filter(|row| row.outcome == Outcome::Open);
        let open: Vec<&str> = open.map(|row| row.criterion.number).collect();
        out.push('\n');
        if !open.is_empty() {
            let numbers = format!("For a person to look at: {}", open.join(", "));
            let _ = writeln!(out, "{}", style.wrap(&numbers, 0, 2));
        }
        let more = match (open.is_empty(), self.is_cut()) {
            (true, true) => "All places of what failed are",
            (false, true) => "The questions, and all places of what failed, are",
            (false, false) => "The questions with their places are",
            (true, false) => "",
        };
        if !more.is_empty() {
            let _ = writeln!(out, "{more} in {rest}");
        }
        if !self.written.is_empty() {
            let names: Vec<_> = self.written.iter().map(|name| style.name(name)).collect();
            let why = match self.written.contains(&PAGE) {
                true => ". Keep `audit.md` with the code, because people answer in it",
                false => "",
            };
            let _ = writeln!(
                out,
                "wrote {} into the package{}",
                names.join(" and "),
                prose(why, style)
            );
        }
        out.truncate(out.trim_end().len());
        out + "\n"
    }

    fn json(&self) -> Json {
        let mut answer = self.data(&|span| self.at(span));
        if let Json::Obj(fields) = &mut answer {
            fields.push(("written".into(), self.written.clone().into()));
        }
        answer
    }

    fn exit(&self) -> Exit {
        let is_open = self.complete && self.count(Outcome::Open) > 0;
        match self.count(Outcome::Broken) > 0 || is_open {
            true => Exit::Problem,
            false => Exit::Fine,
        }
    }
}

impl Audit<'_> {
    /// All of it for programs, with places as `at` writes them. What failed comes first, in the same order as in the text.
    pub(super) fn data(&self, at: &dyn Fn(Span) -> String) -> Json {
        let fields = |findings: &[Finding]| -> Vec<Vec<(String, Json)>> {
            let all = groups(findings).into_iter().map(|group| {
                let one = group.first;
                let mut fields: Vec<(String, Json)> = vec![
                    ("at".to_owned(), one.span.map(at).into()),
                    ("message".to_owned(), one.message.as_str().into()),
                ];
                if let Some((measured, wanted)) = &one.measured {
                    fields.push(("measured".to_owned(), measured.as_str().into()));
                    fields.push(("wanted".to_owned(), wanted.as_str().into()));
                }
                if !one.change.is_empty() {
                    fields.push(("change".to_owned(), one.change.as_str().into()));
                }
                if let Some(first) = one.seen.first() {
                    fields.push(("seen".to_owned(), first.as_str().into()));
                    fields.push(("times_seen".to_owned(), one.seen.len().into()));
                }
                if !group.also.is_empty() {
                    let also: Vec<String> = group.also.iter().map(|span| at(*span)).collect();
                    fields.push(("also_at".to_owned(), also.into()));
                }
                fields
            });
            all.collect()
        };
        let mut findings: Vec<Json> = Vec::new();
        for row in self.failed() {
            for more in fields(&row.findings) {
                let mut all: Vec<(String, Json)> = vec![
                    ("criterion".to_owned(), row.criterion.number.into()),
                    ("name".to_owned(), row.criterion.name.into()),
                    ("level".to_owned(), row.criterion.level.name().into()),
                ];
                all.extend(more);
                findings.push(Json::Obj(all));
            }
        }
        let advice = fields(&self.advice).into_iter().map(Json::Obj);
        let rows = self.rows.iter().map(|row| {
            let mut fields: Vec<(String, Json)> = vec![
                ("number".to_owned(), row.criterion.number.into()),
                ("name".to_owned(), row.criterion.name.into()),
                ("level".to_owned(), row.criterion.level.name().into()),
                ("outcome".to_owned(), row.outcome.name().into()),
                ("how".to_owned(), row.how.as_str().into()),
            ];
            if let Some(asked) = &row.question {
                let places: Vec<String> = asked.places.iter().map(|span| at(*span)).collect();
                fields.push(("question".to_owned(), asked.ask.into()));
                fields.push(("places".to_owned(), places.into()));
            }
            Json::Obj(fields)
        });
        let exceptions = self.exceptions.iter().map(|one| {
            obj! {
                "code" => one.code.as_str(),
                "reason" => one.reason.as_str(),
                "at" => at(one.span),
            }
        });
        obj! {
            "ok" => self.exit() == Exit::Fine,
            "standard" => format!("WCAG {}", self.standard.name()),
            "program" => self.workspace.name(),
            "summary" => obj! {
                "criteria" => self.rows.len(),
                "failed" => self.count(Outcome::Broken),
                "passed" => self.count(Outcome::Held),
                "for_a_person" => self.count(Outcome::Open),
                "not_applicable" => self.count(Outcome::Absent),
                "states" => self.states,
            },
            "not_tried" => self.not_tried.clone(),
            "findings" => Json::Arr(findings),
            "advice" => Json::Arr(advice.collect()),
            "exceptions" => Json::Arr(exceptions.collect()),
            "criteria" => Json::Arr(rows.collect()),
        }
    }
}
