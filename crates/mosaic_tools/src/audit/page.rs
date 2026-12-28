//! `audit.md`: what people read and answer.

use std::fmt::Write as _;

use super::{Asked, Audit, Outcome, Row};
use crate::report::count;

/// The first line. A file without it was written by somebody else.
const MARK: &str =
    "<!-- mosaic audit writes this file. Only what stands behind `Answer:` stays. -->";
const ABOUT: &str = "<!-- about ";
const ANSWER: &str = "Answer:";

/// What somebody has said to a question.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reply {
    /// Nothing yet.
    None,
    /// All is well.
    Yes {
        /// Who has looked.
        who: String,
        /// When, as `2027-01-31`.
        day: String,
    },
    /// It isn't.
    No {
        /// Who has looked.
        who: String,
        /// When.
        day: String,
    },
    /// The answer is about something that has changed since.
    Old(String),
    /// It can't be read, with the reason.
    Unclear(String),
}

/// An answer as it stands in the file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Given {
    /// The number of the criterion.
    pub number: String,
    /// What the question was about.
    about: String,
    /// All that stands behind `Answer:`, which can go on over several lines.
    pub text: String,
}

impl Given {
    /// What it means if the question is about this now.
    pub fn reply(&self, about: &str) -> Reply {
        if self.text.is_empty() {
            return Reply::None;
        }
        if self.about != about {
            return Reply::Old(self.text.clone());
        }
        let first = self.text.lines().next().unwrap_or_default();
        let mut parts = first.splitn(2, ',').map(str::trim);
        let word = parts.next().unwrap_or_default().to_lowercase();
        let is_yes = match word.as_str() {
            "yes" => true,
            "no" => false,
            _ => return Reply::Unclear("the answer has to begin with `yes` or `no`".to_owned()),
        };
        // What follows the day is up to whoever writes it, and names have no commas.
        let mut rest = parts
            .next()
            .unwrap_or_default()
            .splitn(2, ',')
            .map(str::trim);
        let who = rest.next().unwrap_or_default().to_owned();
        let day = rest.next().unwrap_or_default();
        let day = day
            .split([' ', ',', '.', ';', ':'])
            .next()
            .unwrap_or_default()
            .to_owned();
        if who.is_empty() || !is_day(&day) {
            let why = "the answer needs a name and a day: `yes, Ada Lovelace, 2027-01-31`";
            return Reply::Unclear(why.to_owned());
        }
        match is_yes {
            true => Reply::Yes { who, day },
            false => Reply::No { who, day },
        }
    }
}

/// `2027-01-31`
fn is_day(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts[..] else {
        return false;
    };
    let number = |part: &str, length: usize| {
        let is_number = part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit());
        is_number.then(|| part.parse::<u32>().ok()).flatten()
    };
    number(year, 4).is_some()
        && number(month, 2).is_some_and(|month| (1..=12).contains(&month))
        && number(day, 2).is_some_and(|day| (1..=31).contains(&day))
}

/// Whether `mosaic audit` has written this, so that it may be written again.
pub fn is_ours(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with(MARK)
}

/// The answers in the file.
pub(super) fn read(text: &str) -> Vec<Given> {
    let mut all: Vec<Given> = Vec::new();
    let mut number = None;
    let mut about = String::new();
    let mut is_answer = false;
    for line in text.lines() {
        if line.starts_with('#') {
            let words = line.trim_start_matches('#').split_whitespace().next();
            let is_number = |word: &&str| {
                word.contains('.') && word.chars().all(|c| c.is_ascii_digit() || c == '.')
            };
            number = words.filter(is_number).map(str::to_owned);
            is_answer = false;
        } else if let Some(rest) = line.strip_prefix(ABOUT) {
            about = rest.trim_end().trim_end_matches("-->").trim().to_owned();
        } else if let (Some(rest), Some(number), false) =
            (line.strip_prefix(ANSWER), &number, is_answer)
        {
            is_answer = true;
            all.push(Given {
                number: number.clone(),
                about: std::mem::take(&mut about),
                text: rest.trim().to_owned(),
            });
        } else if line.starts_with("<!--") {
            // Written by the command itself, such as what is wrong with the answer.
            is_answer = false;
        } else if let (true, Some(last)) = (is_answer, all.last_mut()) {
            last.text.push('\n');
            last.text.push_str(line.trim_end());
        }
    }
    for one in &mut all {
        one.text = one.text.trim().to_owned();
    }
    all
}

impl Audit<'_> {
    /// All of `audit.md`.
    pub fn page(&self) -> String {
        let mut out = format!(
            "{MARK}\n\n# WCAG {} for {}\n\n{}. {} tried.\n",
            self.standard.name(),
            self.workspace.name(),
            self.summary(),
            count(self.states, "state")
        );
        for why in &self.not_tried {
            let _ = writeln!(out, "\nNot tried: {why}.");
        }
        self.section(&mut out, "Broken", Outcome::Broken, "");
        let how = "Write `yes` or `no` behind `Answer:`, with your name and the day: `Answer: yes, Ada Lovelace, 2027-01-31`. What \
                   follows in the next lines is up to you. An answer counts until what it is about changes.";
        self.section(&mut out, "For a person", Outcome::Open, how);
        self.section(&mut out, "Held", Outcome::Held, "");
        self.table(&mut out, "Held without a question", Outcome::Held);
        self.table(&mut out, "Nothing here is about these", Outcome::Absent);
        if !self.exceptions.is_empty() {
            out.push_str("\n## Exceptions\n\n");
            for one in &self.exceptions {
                let at = self.at(one.span);
                let _ = writeln!(out, "- `{at}`: `{}`, {}", one.code, one.reason);
            }
        }
        out
    }

    /// The criteria with something to read or to answer.
    fn section(&self, out: &mut String, title: &str, outcome: Outcome, intro: &str) {
        let rows = self.rows.iter().filter(|row| row.outcome == outcome);
        let rows = rows.filter(|row| row.question.is_some() || !row.findings.is_empty());
        let mut rows = rows.peekable();
        if rows.peek().is_none() {
            return;
        }
        let _ = write!(out, "\n## {title}\n");
        if !intro.is_empty() {
            let _ = write!(out, "\n{intro}\n");
        }
        for row in rows {
            let one = row.criterion;
            let _ = write!(
                out,
                "\n### {} {}, {}\n",
                one.number,
                one.name,
                one.level.name()
            );
            self.findings(out, row);
            if let Some(asked) = &row.question {
                self.question(out, asked);
            }
        }
    }

    fn findings(&self, out: &mut String, row: &Row) {
        if row.findings.is_empty() {
            return;
        }
        out.push('\n');
        for finding in &row.findings {
            out.push_str("- ");
            if let Some(span) = finding.span {
                let _ = write!(out, "`{}`: ", self.at(span));
            }
            out.push_str(&finding.message.replace('\n', " "));
            if let Some(seen) = &finding.seen {
                let _ = write!(out, " ({seen})");
            }
            out.push('\n');
        }
    }

    fn question(&self, out: &mut String, asked: &Asked) {
        let _ = write!(out, "\n{}\n", asked.ask);
        if !asked.places.is_empty() {
            out.push('\n');
        }
        for place in &asked.places {
            let _ = writeln!(out, "- `{}`", self.at(*place));
        }
        let _ = write!(out, "\n{ABOUT}{} -->\n", asked.about);
        match &asked.reply {
            Reply::None => {
                let _ = writeln!(out, "{ANSWER}");
            }
            Reply::Old(text) => {
                let text = text.replace('\n', "\n> ");
                let _ = write!(out, "\n> Before the last change: {text}\n\n{ANSWER}\n");
            }
            Reply::Unclear(why) => {
                let _ = writeln!(out, "{ANSWER} {}", asked.written);
                let _ = write!(out, "\n<!-- {why} -->\n");
            }
            Reply::Yes { .. } | Reply::No { .. } => {
                let _ = writeln!(out, "{ANSWER} {}", asked.written);
            }
        }
    }

    /// The criteria that need nobody.
    fn table(&self, out: &mut String, title: &str, outcome: Outcome) {
        let rows = self.rows.iter().filter(|row| row.outcome == outcome);
        let mut rows = rows.filter(|row| row.question.is_none()).peekable();
        if rows.peek().is_none() {
            return;
        }
        let _ = write!(out, "\n## {title}\n\n| | | |\n| --- | --- | --- |\n");
        for row in rows {
            let one = row.criterion;
            let _ = writeln!(out, "| {} | {} | {} |", one.number, one.name, row.how);
        }
    }
}
