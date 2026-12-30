//! What programs really show, against what [`Shown`] says of them. A letter that is missing there would be an empty box in a finished program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mosaic_interp::tools::{Action, Target};
use mosaic_ir::Optimize;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_locale::{Date, DateStyle, Join, Locale, Time, TimeUnit, Weekday, Width, data};

use super::{Look, Shown};
use crate::stage::{Stage, Subject, Surroundings};
use crate::testing::TestFolder;
use crate::workspace::Workspace;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The packages in a folder, and the programs that are a single file.
fn programs(folder: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(folder).expect("a folder");
    let mut places: Vec<PathBuf> = entries.map(|e| e.expect("a file").path()).collect();
    places.sort();
    for place in places {
        if place.is_dir() {
            if place.join("mosaic.toml").exists() {
                out.push(place);
            } else {
                programs(&place, out);
            }
        } else if place.extension().is_some_and(|ending| ending == "mos") {
            out.push(place);
        }
    }
}

/// What a finished program for this target is said to show, and its languages. `None` for a component that needs values.
fn said(workspace: &Workspace, target: &str) -> Option<(Shown, Vec<String>)> {
    let mut checked = mosaic_check::check(workspace.project());
    let wrong = checked.diagnostics.iter().find(|found| found.is_error());
    assert!(wrong.is_none(), "{wrong:?}");
    mosaic_check::start(workspace.project(), &mut checked).ok()?;
    let only = MonoOptions {
        target: Some(target.into()),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &only).expect("a program");
    let program = opt(program, &OptOptions::release(Optimize::Balanced));
    let languages = program.languages.iter().map(|l| l.as_str().to_owned());
    let languages = languages.collect();
    Some((Shown::of(&program), languages))
}

/// Adds the letters on the screen, each with a text that has it.
fn look(stage: &mut Stage, found: &mut BTreeMap<char, String>) {
    for line in stage.session().lines(&mut |_| None) {
        let is_field = line.name.as_str() == "TextInput";
        let value = if is_field { &line.value } else { "" };
        for text in [&*line.text, value, &line.placeholder] {
            for c in text.chars().filter(|c| !c.is_control()) {
                found.entry(c).or_insert_with(|| text.to_owned());
            }
        }
    }
}

/// Everything that a program shows at an address in a language, also after pressing what is there, one thing after the other.
fn seen(
    workspace: &Workspace,
    address: Option<&str>,
    language: &str,
    presses: usize,
    found: &mut BTreeMap<char, String>,
) {
    let subject = match address {
        Some(address) => Subject::find(workspace, address),
        None => Subject::of_package(workspace),
    };
    let around = Surroundings {
        language: language.to_owned(),
        ..Surroundings::default()
    };
    let subject = subject.expect("an app");
    let mut stage = Stage::open(workspace, &subject, &around)
        .unwrap_or_else(|refusal| panic!("{}: {refusal:?}", workspace.name()));
    look(&mut stage, found);
    let mut pressed: Vec<String> = Vec::new();
    while pressed.len() < presses && stage.stop().is_none() {
        let lines = stage.session().lines(&mut |_| None);
        let next = lines.iter().find_map(|line| {
            let name = format!("{:?} {} {}", line.role, line.label, line.id);
            let is_new = !line.events.is_empty() && !pressed.contains(&name);
            is_new.then_some((line.node, name))
        });
        let Some((node, name)) = next else {
            break;
        };
        pressed.push(name);
        // What can't be pressed is no matter here.
        _ = stage.session().act(&Action::Click(Target::View(node)));
        _ = stage.session().advance(400.0);
        look(&mut stage, found);
    }
}

/// A program with translations, and with everything that the library writes in a language, because no example has any.
fn speaking() -> TestFolder {
    let main = r#"
app Speaking {
  title = "Speaking"
  window Main { Home() }
}

component Home {
  state count = 1
  let day = Date(2026, 12, 24)
  Column {
    Button("More", on click => count += 1)
    Text("$count files")
    Text("Größe".upper())
    Text((1234567.891 * float(count)).text())
    Text(1234567.compact())
    Text((float(count) * 0.256).money("EUR"))
    Text(12.5.unit(.kilometer))
    Text((90min * count).text(length: .long))
    Text(day.text(.full))
    Text(day.weekday.text())
    Text(["Ada", "Grace", "Edith"].listed())
    Text("$count and $day")
  }
}
import std.time.{Date}
import std.ui.{Button}
"#;
    let folder = TestFolder::package(main);
    for (tag, files) in [
        ("de", r#"{ one = "Eine Datei", other = "$count Dateien" }"#),
        (
            "ru",
            r#"{ one = "$count файл", few = "$count файла", many = "$count файлов", other = "$count файла" }"#,
        ),
        ("ja", r#"{ other = "ファイル${count}件" }"#),
        ("hi", r#"{ one = "$count फ़ाइल", other = "$count फ़ाइलें" }"#),
        (
            "ar-EG",
            r#"{ zero = "لا ملفات", one = "ملف واحد", two = "ملفان", few = "$count ملفات", many = "$count ملفًا", other = "$count ملف" }"#,
        ),
    ] {
        let text = format!("\"$count files\" = {files}\n\"More\" = \"{tag}\"\n");
        folder.write(&format!("languages/{tag}.toml"), text);
    }
    folder
}

#[test]
fn examples_show_no_letter_that_is_missing() {
    let mut all = Vec::new();
    programs(&root().join("examples"), &mut all);
    let speaking = speaking();
    all.push(speaking.path().to_owned());
    let (mut wrong, mut count) = (Vec::new(), 0);
    for place in &all {
        let name = place.file_name().unwrap_or_default().to_string_lossy();
        let workspace = Workspace::open(place).expect("a program");
        let Some((of_page, mut languages)) = said(&workspace, "web") else {
            assert!(!place.starts_with(speaking.path()), "it has mistakes");
            continue;
        };
        count += 1;
        // Nearly none has any, and what it shows can still depend on that of the person.
        if !languages.iter().any(|own| own == "de") {
            languages.push("de".to_owned());
        }
        let (letters, others) = (&of_page.letters, &of_page.others);
        eprintln!("{name}: {} letters, {others:?}", letters.count());
        for language in &languages {
            let mut found = BTreeMap::new();
            seen(&workspace, None, language, 12, &mut found);
            for (c, text) in found {
                if !letters.has(c) {
                    wrong.push(format!("{name} in {language}: {c:?} of {text:?}"));
                }
            }
        }
    }
    assert!(count > 20, "only {count} programs");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Everything that one function of the library writes with a table.
fn written(function: &str, locale: &Locale<'_>) -> Vec<String> {
    let mut all = Vec::new();
    let widths = [Width::Long, Width::Short, Width::Narrow];
    let day = |month, day| Date {
        year: 2026,
        month,
        day,
    };
    let times = [0, 5, 11, 12, 17, 23].map(|hour| Time {
        hour,
        minute: 47,
        second: 38,
    });
    let numbers = [
        "0",
        "-1234567.895",
        "1",
        "2",
        "-0.5",
        "98765432101234",
        "NaN",
        "inf",
    ];
    match function {
        "number_text" => all.extend(numbers.map(|n| locale.number(n))),
        "percent_text" => all.extend(numbers.map(|n| locale.percent(n))),
        "compact_text" => all.extend(numbers.map(|n| locale.compact(n))),
        "money_text" => {
            for currency in ["EUR", "USD", "JPY", "GBP", "INR", "CHF", "XYZ"] {
                all.extend(numbers[..6].iter().map(|n| locale.money(n, currency)));
            }
        }
        "duration_text" => {
            for width in widths {
                for time in [0, 1, -1000, 61_000, 7_384_000, 90_061_001, 987_654_321_012] {
                    all.extend([1, 2, 4].map(|units| locale.duration(time, units, width)));
                }
            }
        }
        "list_text" => {
            for join in [Join::And, Join::Or] {
                for count in 0..5 {
                    all.push(locale.listed(&["1", "2", "3", "4", "5"][..count], join));
                }
            }
        }
        "ago_text" | "days_ago_text" => {
            use TimeUnit::*;
            for width in widths {
                for unit in [Minute, Hour, Day, Week, Month, Year] {
                    let amounts = [-12_345, -11, -5, -3, -2, -1, 0, 1, 2, 3, 5, 11, 100];
                    all.extend(amounts.map(|amount| locale.ago_in(amount, unit, width)));
                }
                all.push(locale.ago(0, day(3, 1), day(3, 1), width));
                all.push(locale.days_ago(day(3, 1), day(3, 2), width));
            }
        }
        "month_text" => {
            let months = widths
                .into_iter()
                .flat_map(|width| (1..=12).map(move |month| (month, width)));
            all.extend(months.map(|(month, width)| locale.month(month, width).to_owned()));
        }
        "weekday_text" => {
            let days = widths
                .into_iter()
                .flat_map(|width| Weekday::ALL.map(|day| (day, width)));
            all.extend(days.map(|(day, width)| locale.weekday(day, width).to_owned()));
        }
        "time_text" => {
            all.extend(times.map(|time| locale.time(time, true)));
            all.extend(times.map(|time| locale.time(time, false)));
        }
        "times_text" => {
            for first in times {
                all.extend(times.map(|last| locale.times(first, last)));
            }
        }
        "date_text" | "dates_text" | "moment_text" => {
            for style in DateStyle::ALL {
                for month in 1..=12 {
                    let date = day(month, 9 + month);
                    match function {
                        "date_text" => all.push(locale.date(date, style)),
                        "moment_text" => all.push(locale.moment(date, times[4], style)),
                        _ => {
                            for last in [day(month, 25), day(12, 31)] {
                                all.push(locale.dates(date, last, style));
                            }
                        }
                    }
                }
            }
        }
        _ => panic!("nobody has said what `{function}` writes"),
    }
    all
}

#[test]
fn the_library_writes_no_letter_that_is_missing() {
    let functions = [
        "ago_text",
        "compact_text",
        "date_text",
        "dates_text",
        "days_ago_text",
        "duration_text",
        "list_text",
        "moment_text",
        "money_text",
        "month_text",
        "number_text",
        "percent_text",
        "time_text",
        "times_text",
        "weekday_text",
    ];
    let mut wrong = Vec::new();
    for language in data::languages() {
        for function in functions {
            let mut program = mosaic_ir::builder::Builder::new().finish();
            program.languages = vec![language.into()];
            let mut look = Look::new(&program);
            look.language(&[function.to_owned()]);
            // The code of a currency is a text of the program.
            look.shown.add("EURUSDJPYGBPINRCHFXYZ");
            let shown = look.shown.letters;
            let packed = data::packed(&[language], &[function], &[]);
            let regions = data::regions(language).into_iter();
            let tags = regions.map(|region| format!("{language}-{region}"));
            for tag in tags.chain([language.to_owned()]) {
                for text in written(function, &Locale::new(&packed.tables[0].1, &tag)) {
                    if let Some(c) = text.chars().find(|c| !shown.has(*c)) {
                        wrong.push(format!("{function} {tag}: {c:?} of {text:?}"));
                    }
                }
            }
        }
    }
    wrong.dedup_by_key(|text| text.split(':').next().map(str::to_owned));
    assert!(
        wrong.is_empty(),
        "{} {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(60)]
    );
}
