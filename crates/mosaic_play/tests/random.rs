//! Examples with random mistakes in them: every place in every answer is one in the text, and every fix can be made.

use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_play::Play;

/// A small generator, so that the same programs come up every time.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// What gets into a text.
const PIECES: &[&str] = &[
    "(",
    ")",
    "{",
    "}",
    "\"",
    "${",
    "😀",
    "é",
    "\r\n",
    "\n",
    " ",
    ",",
    ":",
    "=>",
    "=",
    ".",
    "?",
    "1",
    "px",
    "x",
    "int",
    "if ",
    "not ",
    "let ",
    "state a = 1\n",
    "Text(\"a\")",
    "import a.{b}\n",
    "//",
    "/*",
    "\u{feff}",
    "\u{2028}",
];

/// The text with some things put in, taken out, or said twice.
fn with_mistakes(text: &str, random: &mut Random) -> String {
    let mut text = text.to_owned();
    for _ in 0..=random.below(4) {
        let place = |random: &mut Random| {
            let at = random.below(text.len() + 1);
            (0..=at)
                .rev()
                .find(|at| text.is_char_boundary(*at))
                .unwrap_or(0)
        };
        let (from, to) = (place(random), place(random));
        let (from, to) = (from.min(to), to.max(from));
        match random.below(4) {
            0 | 1 => text.insert_str(from, PIECES[random.below(PIECES.len())]),
            2 => {
                let to = text[from..]
                    .char_indices()
                    .nth(random.below(12))
                    .map_or(from, |(at, _)| from + at);
                text.replace_range(from..to, "");
            }
            _ if to - from < 300 => {
                let again = text[from..to].to_owned();
                text.insert_str(to, &again);
            }
            _ => {}
        }
    }
    text
}

struct Units<'a> {
    text: &'a str,
    units: Vec<u16>,
}

impl<'a> Units<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            units: text.encode_utf16().collect(),
        }
    }

    /// Checks `from` and `to` against lines and columns, and bytes if there are some.
    fn check(&self, place: &Json) {
        let number = |name| place.get(name).and_then(Json::as_i64).map(|n| n as usize);
        let (from, to) = (number("from").unwrap(), number("to").unwrap());
        assert!(from <= to && to <= self.units.len(), "{place}");
        let before =
            String::from_utf16(&self.units[..from]).expect("not in the middle of a character");
        if let (Some(start), Some(end)) = (number("start"), number("end")) {
            assert_eq!(before.len(), start, "{place}");
            assert_eq!(
                String::from_utf16(&self.units[from..to]).unwrap(),
                self.text[start..end]
            );
        }
        if let (Some(line), Some(column)) = (number("line"), number("column")) {
            let lines = before.matches('\n').count();
            let last = before.rsplit('\n').next().unwrap();
            let last = if lines == 0 {
                last.trim_start_matches('\u{feff}')
            } else {
                last
            };
            assert_eq!(
                (lines + 1, last.chars().count() + 1),
                (line, column),
                "{place}"
            );
        }
    }

    /// Checks that the pieces make the new text.
    fn check_changed(&self, changed: &Json) {
        let (mut out, mut at) = (Vec::new(), 0);
        for change in changed.get("changes").and_then(Json::as_arr).unwrap() {
            let number = |name| change.get(name).and_then(Json::as_i64).unwrap() as usize;
            out.extend(&self.units[at..number("from")]);
            out.extend(
                change
                    .get("text")
                    .and_then(Json::as_str)
                    .unwrap()
                    .encode_utf16(),
            );
            at = number("to");
        }
        out.extend(&self.units[at..]);
        let new = changed.get("text").and_then(Json::as_str).unwrap();
        assert!(out.into_iter().eq(new.encode_utf16()), "{changed}");
        assert_ne!(new, self.text);
    }
}

fn list<'a>(json: &'a Json, name: &str) -> &'a [Json] {
    json.get(name).and_then(Json::as_arr).unwrap_or_default()
}

#[test]
fn every_place_is_there() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "mos"))
        .collect();
    examples.sort();
    let examples: Vec<String> = examples
        .iter()
        .map(|p| std::fs::read_to_string(p).unwrap())
        .collect();
    let rounds = std::env::var("ROUNDS").map_or(60, |n| n.parse().unwrap());
    let seed = std::env::var("SEED").map_or(1, |n| n.parse().unwrap());
    let mut play = Play::new();
    let mut fixes = 0;
    for round in 0..rounds {
        let mut random = Random((seed + round) * 7919);
        let text = with_mistakes(&examples[random.below(examples.len())], &mut random);
        let units = Units::new(&text);
        if std::env::var_os("SHOW").is_some() {
            eprintln!("seed {}\n{text}", seed + round);
        }
        let files = || vec![obj! { "path" => "main.mos", "text" => &*text }];
        let mut ask = |request: Json| Json::parse(&play.ask(&request.to_string())).unwrap();
        let found = ask(obj! { "do" => "check", "files" => files(), "limit" => 1000 });
        let is_ours = |place: &&Json| {
            place
                .get("file")
                .is_none_or(|file| file.as_str() == Some("main.mos"))
        };
        for problem in list(&found, "diagnostics") {
            units.check(problem);
            list(problem, "related")
                .iter()
                .filter(is_ours)
                .for_each(|place| units.check(place));
            for fix in list(problem, "fixes") {
                let edits = list(fix, "edits");
                edits
                    .iter()
                    .filter(is_ours)
                    .for_each(|edit| units.check(edit));
                let answer =
                    ask(obj! { "do" => "apply", "files" => files(), "edits" => edits.to_vec() });
                assert!(
                    answer.get("error").is_none(),
                    "seed {}: {answer} for {fix}",
                    seed + round
                );
                list(&answer, "changed")
                    .iter()
                    .for_each(|changed| units.check_changed(changed));
                fixes += 1;
            }
        }
        for what in ["fix", "format", "outline"] {
            let answer = ask(obj! { "do" => what, "files" => files(), "likely" => round % 2 == 0 });
            list(&answer, "changed")
                .iter()
                .for_each(|changed| units.check_changed(changed));
            for declaration in list(&answer, "files")
                .iter()
                .flat_map(|file| list(file, "declarations"))
            {
                units.check(&without_line(declaration));
                list(declaration, "parts")
                    .iter()
                    .for_each(|part| units.check(part));
            }
        }
    }
    assert!(fixes > rounds as usize / 2, "only {fixes} fixes");
}

/// Declarations say their line, but no column.
fn without_line(declaration: &Json) -> Json {
    let name = |name| declaration.get(name).cloned().unwrap_or_default();
    obj! { "from" => name("from"), "to" => name("to") }
}
