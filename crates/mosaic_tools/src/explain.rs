//! What a diagnostic means, with a wrong and a right example.

use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_base::{Severity, obj};
use mosaic_check::codes::wcag::{Criterion, criteria};
use mosaic_check::codes::{self, Entry, files};

use crate::answer::{Answer, Failure};
use crate::format::NOT_FORMATTED;
use crate::style::{Style, prose, table};

/// Codes that the tools give, and the compiler doesn't.
const OWN: &[Entry] = &[Entry {
    code: NOT_FORMATTED,
    severity: Severity::Warning,
    title: "The file isn't formatted",
    text: "`mosaic fmt --check` compares a file with its formatted form, which is the same for everybody. There is nothing to \
           decide: `mosaic fmt` writes it. Editors do so when a file is saved.",
    wrong: "const  a=1\n",
    right: "const a = 1\n",
}];

/// Every code there is.
pub fn all() -> impl Iterator<Item = &'static Entry> {
    codes::all().chain(codes::stops()).chain(OWN)
}

/// An answer about codes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Explained {
    /// One code.
    One(&'static Entry),
    /// All codes that belong to something, such as `type`, or all there are.
    Many(Vec<&'static Entry>),
}

/// Explains a code: `type.mismatch`, also the way it stands in a message. The first part of codes gives all with it, and
/// nothing gives all there are.
pub fn explain(question: &str) -> Result<Explained, Failure> {
    // `error[type.mismatch]: …` is what people copy.
    let question = question.trim();
    let code = match (question.find('['), question.find(']')) {
        (Some(from), Some(to)) if from < to => &question[from + 1..to],
        _ => question,
    };
    let code = code.to_lowercase();
    if code.is_empty() {
        let mut every: Vec<_> = all().collect();
        every.sort_by_key(|entry| entry.code);
        return Ok(Explained::Many(every));
    }
    if let Some(entry) = all().find(|entry| entry.code == code) {
        return Ok(Explained::One(entry));
    }
    let area = code.trim_end_matches(['.', '*']);
    let is_in = |entry: &&Entry| {
        entry
            .code
            .strip_prefix(area)
            .is_some_and(|rest| rest.starts_with('.'))
    };
    let mut found: Vec<_> = all().filter(is_in).collect();
    if found.is_empty() {
        // Without the first part, if there is only one that ends so.
        let ending = format!(".{area}");
        found = all()
            .filter(|entry| entry.code.ends_with(&ending))
            .collect();
        if let [entry] = found[..] {
            return Ok(Explained::One(entry));
        }
    }
    if !found.is_empty() {
        found.sort_by_key(|entry| entry.code);
        return Ok(Explained::Many(found));
    }
    let failure = Failure::usage(format!("there is no code `{code}`"));
    let areas = all().filter_map(|entry| entry.code.split('.').next());
    Err(
        match closest(&code, all().map(|entry| entry.code).chain(areas)) {
            Some(name) => failure.hint(format!("Is it `mosaic explain {name}`?")),
            None => failure.hint("`mosaic explain` without a code lists all of them."),
        },
    )
}

fn severity(entry: &Entry, style: Style) -> String {
    let name = entry.severity.name();
    match entry.severity {
        Severity::Error => style.error(name),
        Severity::Warning => style.warning(name),
        _ => style.info(name),
    }
}

/// `WCAG 2.2: 1.4.3 Contrast (Minimum), AA, decided by the compiler`
fn criterion(one: &Criterion) -> String {
    let (number, name) = (one.number, one.name);
    let (level, by) = (one.level.name(), one.by.name());
    format!("WCAG 2.2: {number} {name}, {level}, decided by {by}")
}

/// Adds an example with a heading.
fn example(heading: &str, example: &str, style: Style, out: &mut String) {
    let files = files(example);
    let is_one = files.len() == 1;
    out.push_str(&format!("\n{heading}\n"));
    for (name, text) in files {
        if !is_one {
            out.push_str(&format!("  {}\n", style.dim(name)));
        }
        for line in text.trim_matches('\n').lines() {
            out.push_str(format!("  {line}").trim_end());
            out.push('\n');
        }
    }
}

impl Answer for Explained {
    fn text(&self, style: Style) -> String {
        match self {
            Self::One(entry) => {
                let mut out = format!(
                    "{}[{}]: {}\n\n{}\n",
                    severity(entry, style),
                    entry.code,
                    style.bold(&prose(entry.title, Style::default())),
                    style.wrap(&prose(entry.text, style), 0, 0)
                );
                for (i, one) in criteria(entry.code).enumerate() {
                    let gap = if i == 0 { "\n" } else { "" };
                    out.push_str(&format!("{gap}{}\n", style.wrap(&criterion(one), 0, 0)));
                }
                example(&style.bad("wrong"), entry.wrong, style, &mut out);
                example(&style.good("right"), entry.right, style, &mut out);
                out
            }
            Self::Many(entries) => {
                let rows = entries
                    .iter()
                    .map(|entry| (style.name(entry.code), prose(entry.title, style)));
                let mut out = table(&rows.collect::<Vec<_>>(), style, 0);
                if let Some(first) = entries.first() {
                    let command = format!("mosaic explain {}", first.code);
                    out.push_str(&format!("\n{} says more about it\n", style.name(&command)));
                }
                out
            }
        }
    }

    fn json(&self) -> Json {
        match self {
            Self::One(entry) => {
                let mut answer = obj! {
                    "ok" => true,
                    "code" => entry.code,
                    "severity" => entry.severity.name(),
                    "title" => entry.title,
                    "text" => entry.text,
                    "wrong" => entry.wrong,
                    "right" => entry.right,
                };
                let wcag = criteria(entry.code).map(|one| {
                    obj! {
                        "number" => one.number,
                        "name" => one.name,
                        "level" => one.level.name(),
                        "decided_by" => one.by.name(),
                    }
                });
                let wcag: Vec<Json> = wcag.collect();
                if !wcag.is_empty()
                    && let Json::Obj(fields) = &mut answer
                {
                    fields.push(("wcag".into(), Json::Arr(wcag)));
                }
                answer
            }
            Self::Many(entries) => {
                let codes = entries.iter().map(|entry| {
                    obj! {
                        "code" => entry.code,
                        "severity" => entry.severity.name(),
                        "title" => entry.title,
                    }
                });
                obj! { "ok" => true, "codes" => Json::Arr(codes.collect()) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_interp::tools::Outcome;

    use super::*;
    use crate::workspace::Workspace;

    #[test]
    fn a_code_however_it_is_written() {
        let code = |question| match explain(question).unwrap() {
            Explained::One(entry) => entry.code,
            Explained::Many(many) => panic!("{many:?}"),
        };
        for question in [
            "type.mismatch",
            " Type.Mismatch ",
            "error[type.mismatch]: `a` needs `int`",
        ] {
            assert_eq!(code(question), "type.mismatch");
        }
        // The end is enough when only one code has it.
        assert_eq!(code("not_callable"), "call.not_callable");
        assert_eq!(code("format.style"), "format.style");
    }

    #[test]
    fn codes_of_wcag_name_their_criteria() {
        let shown = |code| explain(code).unwrap();
        let text = shown("access.contrast").text(Style::default());
        let line = "WCAG 2.2: 1.4.3 Contrast (Minimum), AA, decided by the compiler\n";
        assert!(text.contains(line), "{text}");
        assert!(
            !shown("type.mismatch")
                .text(Style::default())
                .contains("WCAG")
        );
        let json = shown("access.only_drag").json().to_string();
        assert!(json.contains("\"2.5.7\""), "{json}");
        assert!(!shown("type.mismatch").json().to_string().contains("wcag"));
    }

    #[test]
    fn many_codes() {
        let codes = |question| match explain(question).unwrap() {
            Explained::One(entry) => panic!("{entry:?}"),
            Explained::Many(many) => many.iter().map(|entry| entry.code).collect::<Vec<_>>(),
        };
        assert!(codes("type").contains(&"type.mismatch"));
        assert!(codes("type").iter().all(|code| code.starts_with("type.")));
        assert_eq!(codes("").len(), all().count());
        assert!(codes("").is_sorted());
    }

    #[test]
    fn misspelled_codes() {
        let failure = explain("type.mismach").unwrap_err();
        assert_eq!(failure.hints, ["Is it `mosaic explain type.mismatch`?"]);
        assert!(!explain("qqqqqq").unwrap_err().hints.is_empty());
    }

    #[test]
    fn every_code_can_be_shown() {
        for entry in all() {
            let text = explain(entry.code).unwrap().text(Style::default());
            assert!(
                text.contains("\nwrong\n  ") && text.contains("\nright\n  "),
                "{text}"
            );
            assert!(
                !text.contains("# file:") && !text.contains("// file:"),
                "{text}"
            );
        }
    }

    /// Stops whose examples need more than a test has, and what.
    const NOT_RUN: &[(&str, &str)] = &[
        ("extern.argument", "a library"),
        ("extern.callback", "a library"),
        ("extern.closed", "a library"),
        ("extern.failed", "a library"),
        ("extern.result", "a library"),
        ("gpu.too_long", "a graphics card"),
        ("program.interrupted", "half a minute"),
        ("program.out_of_memory", "all memory"),
        ("text.unmeasured", "JavaScript without a page"),
    ];

    /// Codes with which the tests of an example stop, or what the checker says about it.
    fn stops_with(example: &str) -> Result<Vec<&'static str>, String> {
        let mut workspace = Workspace::in_memory("example");
        workspace.set_modules(&[("main.mos", example)]);
        let found = mosaic_check::check(workspace.project()).diagnostics;
        let own = found.iter();
        let own = own.filter(|one| !workspace.project().is_std(one.span.file));
        // A mistake can leave something behind that is worth a warning.
        let own: Vec<_> = own.filter(|one| one.is_error()).collect();
        if !own.is_empty() {
            return Err(format!("{own:?}"));
        }
        let tested = crate::test::run(&workspace, None, None).map_err(|why| format!("{why:?}"))?;
        assert!(tested.passed + tested.failed <= 1, "one test is enough");
        let failed = tested
            .results
            .iter()
            .filter_map(|result| match &result.outcome {
                Outcome::Failed(failure) => Some(failure.trap.code().name()),
                _ => None,
            });
        Ok(failed.collect())
    }

    #[test]
    fn examples_stop_with_their_code() {
        let mut wrong = Vec::new();
        for entry in codes::stops() {
            let runs = NOT_RUN.iter().all(|(code, _)| *code != entry.code);
            assert!(!runs || entry.wrong.contains("test \""), "{}", entry.code);
            for (example, expected) in [
                (entry.wrong, Ok(vec![entry.code])),
                (entry.right, Ok(Vec::new())),
            ] {
                let found = stops_with(example);
                if found != expected && (runs || found.is_err()) {
                    wrong.push(format!("{}: {found:?} in\n{example}", entry.code));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    /// The examples of the codes here are right about them.
    #[test]
    fn own_examples_fit() {
        for entry in OWN {
            let codes = |text| crate::format::check_text("main.mos", text).problems.len();
            assert_eq!((codes(entry.wrong), codes(entry.right)), (1, 0));
        }
    }
}
