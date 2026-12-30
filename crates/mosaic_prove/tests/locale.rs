//! Programs that write dates and numbers in the language of somebody, or choose colors with the functions of the library, can still be proved.

#![allow(missing_docs)]

use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::prove::Prover;

/// Functions with the answer to whether they are always true.
const SOURCE: &str = r#"
// proved
func weeks_begin_on_some_day(locale: Locale) -> bool = Weekday.cases.contains(locale.first_weekday)
// proved
func prices_have_few_digits(currency: string, price: float) -> bool {
  let text = price.money(currency)
  return text == text
}
// proved
func austria() -> bool {
  let locale = Locale.of("de-AT")
  return locale.tag == "de-AT" && locale.region == "AT" && locale.first_weekday == .monday && locale.has_24_hours
}
// proved
func typed() -> bool = Locale.of("de").number("1.234,5") == 1234.5 && Locale.of("de").number("viel") == none
// proved
func seconds_have_two_digits(seconds: int) -> bool = seconds.clamp(0, 59).padded(2).count == 2
// refuted
func numbers_have_two_digits(number: int) -> bool = number.padded(2).count == 2
// refuted
func every_day_is_written_alike(day: int) -> bool = Date(2026, 12, day).text() == "24.12.2026"
enum Tint {
  case navy, case sand, case poppy
  computed main: Color = match self { case navy => #001441, case sand => #c29b7e, case poppy => #ff5e5e }
}
// proved
func words_can_be_read(tint: Tint) -> bool = tint.main.contrast(tint.main.readable()) >= 4.5
// refuted
func white_can_be_read(tint: Tint) -> bool = tint.main.contrast(#ffffff) >= 4.5
// proved
func links_can_be_read(is_raised: bool) -> bool =
  color.text_accent.contrast(if is_raised { color.surface_raised } else { color.surface }) >= 4.5
import std.locale.{Locale}
import std.time.{Date, Weekday}
import std.ui.{Base}
"#;

#[test]
fn questions_get_the_expected_answers() {
    let project = Project::single("app.mos", SOURCE);
    let checked = mosaic_check::check(&project);
    if let Some(found) = checked.diagnostics.iter().find(|d| d.is_error()) {
        let shown = mosaic_base::render::text(project.sources(), found, false);
        panic!("{shown}");
    }
    let mut program = checked.program;
    program.languages = vec!["en".into(), "de".into()];
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(program, &options).expect("a program that ends");
    let prover = Prover::new(&program);
    let mut lines = SOURCE.lines();
    let mut count = 0;
    while let Some(line) = lines.next() {
        let Some(answer) = line.strip_prefix("// ") else {
            continue;
        };
        let start = lines.next().and_then(|line| line.strip_prefix("func "));
        let name = start.and_then(|line| line.split('(').next()).unwrap_or("");
        let func = program
            .funcs
            .iter_enumerated()
            .find(|(_, f)| f.name == name && !project.is_std(f.span.file));
        let func = func.unwrap_or_else(|| panic!("no {name}")).0;
        let verdict = prover.always(func);
        assert_eq!(verdict.name(), answer, "{name}: {verdict}");
        count += 1;
    }
    assert_eq!(count, 10);
}
