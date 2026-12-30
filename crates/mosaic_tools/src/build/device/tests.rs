//! What a device shows, beside what everything else shows.
//!
//! The same program runs twice: as C on a board that is only played, and as `mosaic render` shows it, for fingers and with less motion. Both are
//! touched at the same places. Then every view must stand at the same place, and the pictures must have the same colors as far as 16 bits have them.

use mosaic_base::json::Json;
use mosaic_check::imports_for;
use mosaic_scene::{
    Button, Input, Key, Modifiers, NamedKey, NodeId, Point, PointerAction, PointerKind,
};

use super::*;
use crate::Answer;
use crate::stage::{Extent, Stage, Surroundings};
use crate::testing::TestFolder;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// How far a view may be from its place, in px, from left to right. A device has no kerning, and the widths of its letters are rounded to 1/64 px,
/// so a text can be a little wider or narrower, and what stands beside it moves. In these two examples that is less than half a pixel.
const ACROSS: f32 = 0.5;
/// The same for how wide a text is, and what is exactly as wide as a text in it. A pair of large letters can have more kerning than all the rest: the
/// two t of the title "Settings" stand 0.94 px closer than on a device.
const KERNING: f32 = 1.0;
/// The same from top to bottom, where nothing depends on letters: 1/64 px is what a device counts in.
const DOWN: f32 = 1.0 / 64.0;
/// How far a color may be off, of 256: 16 bits have only 32 steps of red and blue, and so do the edges and shadows that a device paints. Without
/// shadows and round edges it is one step, 8.
const COLOR: u8 = 32;
/// The same for letters, which can stand up to half a pixel beside their place, and begin at a quarter of a pixel.
const LETTER: u8 = 64;
/// How many pixels of letters may be off by more than that. A letter that is missing or another one has more.
const LETTERS: usize = 20;
/// Views in which a pixel can be a part of a letter or an icon.
const HAS_LETTERS: [&str; 3] = ["Text", "TextInput", "Icon"];

/// What somebody does with it.
#[derive(Clone, Copy, Debug)]
enum Act {
    Tap(i32, i32),
    /// Moves the content up by so many px.
    Scroll(i32),
    /// Tab and Enter.
    Next,
    Enter,
}

impl Act {
    fn on_device(self) -> Vec<Step> {
        match self {
            Self::Tap(x, y) => vec![Step::Down(x, y), Step::Up(x, y)],
            Self::Scroll(by) => vec![
                Step::Down(160, 200),
                Step::Move(160, 200 - by),
                Step::Up(160, 200 - by),
            ],
            Self::Next => vec![Step::Key(key::NEXT)],
            Self::Enter => vec![Step::Key(key::ENTER)],
        }
    }

    fn on_stage(self, stage: &mut Stage) {
        let session = stage.session();
        match self {
            Self::Tap(x, y) => {
                for action in [PointerAction::Down, PointerAction::Up] {
                    session.advance(20.0).expect("it runs");
                    let time = session.now();
                    session.input(Input::Pointer {
                        time,
                        action,
                        position: Point::new(x as f32, y as f32),
                        kind: PointerKind::Touch,
                        id: 1,
                        button: Button::Primary,
                        pressure: 1.0,
                        modifiers: Modifiers::default(),
                    });
                }
            }
            Self::Scroll(by) => {
                let time = session.now();
                session.input(Input::Wheel {
                    time,
                    position: Point::new(160.0, 120.0),
                    delta: Point::new(0.0, by as f32),
                    precise: true,
                    modifiers: Modifiers::default(),
                });
            }
            Self::Next | Self::Enter => {
                session.advance(20.0).expect("it runs");
                let named = match self {
                    Self::Next => NamedKey::Tab,
                    _ => NamedKey::Enter,
                };
                let key = Key {
                    named,
                    ..Key::default()
                };
                for is_down in [true, false] {
                    let (time, key) = (session.now(), key.clone());
                    session.input(match is_down {
                        true => Input::Key { time, key },
                        false => Input::KeyUp { time, key },
                    });
                }
            }
        }
    }
}

/// A view of the normal scene: how deep it is, its kind, and its place, if it has one.
type Normal = (u32, String, Option<[f32; 4]>);

fn views(stage: &mut Stage) -> Vec<Normal> {
    let scene = stage.session().scene();
    let mut all = Vec::new();
    let mut open: Vec<(NodeId, u32)> = vec![(scene.root(), 0)];
    while let Some((node, depth)) = open.pop() {
        let kind = scene.kind(node).expect("it is there").name().to_owned();
        let place = scene
            .rect(node)
            .map(|(at, size)| [at.x, at.y, size.width, size.height]);
        // The stage says that it is a page, and `WholeWords` has words there that are 0px high. A device measures instead.
        if kind == "Text" && place.is_some_and(|[.., height]| height == 0.0) {
            continue;
        }
        all.push((depth, kind, place));
        let inside: Vec<_> = scene.children(node).collect();
        open.extend(inside.into_iter().rev().map(|child| (child, depth + 1)));
    }
    all
}

/// How far a color is outside of what the normal picture has here and at the pixels left and right of it, in steps of 256.
fn off(normal: &[u32], at: usize, reach: usize, seen: &[u8]) -> u8 {
    let width = WIDTH as usize;
    let (row, x) = (at / width * width, at % width);
    let near = &normal[row + x.saturating_sub(reach)..=row + (x + reach).min(width - 1)];
    let channel = |i: usize| {
        let values = near.iter().map(|pixel| (pixel >> (8 * i)) as u8);
        let (low, high) = values.fold((255, 0), |(low, high), value| {
            (value.min(low), value.max(high))
        });
        low.saturating_sub(seen[i])
            .max(seen[i].saturating_sub(high))
    };
    (0..3).map(channel).max().unwrap_or(0)
}

/// Does the same on a device and on a stage, and compares the views and the pictures.
#[track_caller]
fn same(file: &str, all: &[&[Act]]) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(file);
    same_at(file, &path, all);
}

#[track_caller]
fn same_at(file: &str, path: &Path, all: &[&[Act]]) {
    let played = match play(path).expect("there is a C compiler") {
        Ok(played) => played,
        Err(ended) => panic!("{file}: {}", ended.text(crate::style::Style::default())),
    };
    let (workspace, subject) = crate::stage::open(path.to_str()).expect("the example is there");
    let around = Surroundings {
        size: Some(Extent {
            width: WIDTH as f32,
            height: Some(HEIGHT as f32),
        }),
        touch: true,
        reduced_motion: true,
        ..Surroundings::default()
    };
    for acts in all {
        let Ok(mut stage) = Stage::open(&workspace, &subject, &around) else {
            panic!("{file} can't be shown");
        };
        let mut steps = Vec::new();
        for act in *acts {
            act.on_stage(&mut stage);
            steps.extend(act.on_device());
        }
        stage.session().advance(2000.0).expect("it runs");
        steps.extend([Step::Wait(2000), Step::Look]);
        let seen = played
            .run(WIDTH, HEIGHT, &steps)
            .expect("it runs")
            .remove(0);
        let normal = views(&mut stage);
        assert_eq!(normal.len(), seen.views.len(), "{file} {acts:?}");
        for (n, ((depth, kind, place), view)) in normal.iter().zip(&seen.views).enumerate() {
            let say = format!("{file} {acts:?}: {kind} {place:?}, and {view:?}");
            assert_eq!(*depth, view.depth, "{say}");
            // What holds the whole window is nothing of the program.
            assert!(*depth == 0 || *kind == view.kind, "{say}");
            let Some(place) = place else { continue };
            let inside = normal.iter().zip(&seen.views).skip(n + 1);
            let is_text = kind == "Text"
                || inside
                    .take_while(|(it, _)| it.0 > *depth)
                    .any(|(it, on_device)| {
                        it.1 == "Text"
                            && it.2.is_some_and(|it| (it[2] - place[2]).abs() <= DOWN)
                            && on_device.place[2] == view.place[2]
                    });
            for (i, normal) in place.iter().enumerate() {
                let far = (normal - view.place[i] as f32 / 64.0).abs();
                let most = match i {
                    0 => ACROSS,
                    2 if is_text => KERNING,
                    2 => ACROSS,
                    _ => DOWN,
                };
                assert!(far <= most, "{say}");
            }
        }
        let places = normal.iter().filter(|view| HAS_LETTERS.contains(&&*view.1));
        let letters: Vec<_> = places.filter_map(|view| view.2).collect();
        let picture = stage.session().picture();
        let pixels = seen.pixels();
        let (mut wrong, mut letters_wrong) = (Vec::new(), 0);
        for (at, color) in pixels.data.chunks(4).enumerate() {
            let (x, y) = ((at % WIDTH as usize) as f32, (at / WIDTH as usize) as f32);
            let is_letter = letters.iter().any(|[left, top, width, height]| {
                (left - 1.0..left + width + 1.0).contains(&x)
                    && (top - 1.0..top + height).contains(&y)
            });
            if is_letter {
                letters_wrong += usize::from(off(picture.pixels(), at, 2, color) > LETTER);
            } else if off(picture.pixels(), at, 1, color) > COLOR {
                wrong.push((x, y));
            }
        }
        assert!(
            wrong.is_empty(),
            "{file} {acts:?}: {} other colors, from {:?}",
            wrong.len(),
            wrong[0]
        );
        assert!(
            letters_wrong <= LETTERS,
            "{file} {acts:?}: {letters_wrong} pixels of letters"
        );
    }
}

#[test]
fn a_counter_is_the_same_on_a_device() {
    let (less, more) = (Act::Tap(110, 156), Act::Tap(206, 156));
    same(
        "counter.mos",
        &[&[], &[more], &[less, less, less], &[more, more, less]],
    );
    // The same without a finger, for a board that has only keys. The ring shows where they are.
    let (next, enter) = (Act::Next, Act::Enter);
    same(
        "counter.mos",
        &[&[next], &[next, next, enter, enter], &[next, enter, next]],
    );
}

#[test]
fn settings_are_the_same_on_a_device() {
    let end = Act::Scroll(2000);
    same(
        "settings.mos",
        &[
            &[],
            &[Act::Scroll(330)],
            &[Act::Scroll(500)],
            &[end],
            // Enter in the dialog, whose first control is the one that does nothing. Only keys got there.
            &[end, Act::Tap(60, 200), Act::Next],
            // The dialog that asks before an account is deleted.
            &[end, Act::Tap(60, 200)],
        ],
    );
}

/// What the compiler says about a program, and the lines that it names.
#[track_caller]
fn refused(main: &str, expected: &[(&str, usize)]) {
    let folder = TestFolder::package(&format!("{main}\n{}", imports_for(main)));
    let Ok(Err(ended)) = play(folder.path()) else {
        panic!("it is refused: {main}");
    };
    let json = ended.json();
    let all = json.at("diagnostics").and_then(Json::as_arr);
    let found: Vec<(&str, usize)> = (all.expect("a list").iter())
        .map(|one| {
            let message = one.at("message").and_then(Json::as_str).expect("a text");
            let text = message.strip_prefix("a device can't do this: ");
            let line = one.at("line").and_then(Json::as_i64).expect("a line");
            (text.unwrap_or(message), line as usize)
        })
        .collect();
    assert_eq!(
        found,
        expected,
        "{}",
        ended.text(crate::style::Style::default())
    );
}

#[test]
fn what_a_device_cant_do_has_a_place() {
    let app = "app Small { window Main { Home() } }\n";
    let with = |body: &str| format!("{app}component Home {{\n{body}\n}}\n");
    refused(&with("  Box(blur: 4px)"), &[("it can't do `blur`", 3)]);
    refused(
        &with("  Column {\n    Box(backdrop_blur: 4px)\n    Text(\"a\", rotate: 10deg)\n  }"),
        &[
            ("it can't do `backdrop_blur`", 4),
            ("it can't do `rotate`", 5),
        ],
    );
    // The value that everything has anyway asks for nothing, but what the first line asks for counts.
    refused(
        &with("  Column {\n    Box(blur: 0px)\n    Box(blur: 1px)\n  }"),
        &[("it can't do `blur`", 5)],
    );
    refused(
        &with("  Text { \"a\"\n    Span(\"b\") }"),
        &[
            ("a text can't have parts that look different", 3),
            ("a text can't have parts that look different", 4),
        ],
    );
    let has_none = "it can't paint a `draw`, neither with `paint` nor with `pixel`";
    let light = "draw Light {\n  func pixel(at: Point, size: Size) -> Color = #ffffff\n}\nimport std.drawing.{Point, Size}\n";
    refused(
        &format!("{}{light}", with("  Light(width: 9px, height: 9px)")),
        &[(has_none, 3)],
    );
    // Asked for by the program, and done by the library.
    refused(
        &with("  consume clipboard\n  Button(on click => clipboard.write_text(\"a\")) { \"b\" }"),
        &[(
            "it has no clipboard, so `clipboard.write_text` can't work",
            4,
        )],
    );
    refused(
        &with(
            "  consume files\n  async computed all = files.read(\"a.txt\")\n  all.value ?? \"none\"",
        ),
        &[("it has no files, so `files.read` can't work", 4)],
    );
    // By the name that is written there, and once for each place, though the function and its service both ask for it.
    let load = "async func load() -> string needs { http } {\n  return (await http.get(\"https://example.com/a\")).value?.text ?? \"\"\n}\n";
    refused(
        &format!(
            "{}{load}",
            with("  consume http\n  async computed all = load()\n  all.value ?? \"none\"")
        ),
        &[("it has no network, so `http.get` can't work", 8)],
    );
    refused(
        &with("  state size = 1200\n  Text(size.compact())"),
        &[("its runtime doesn't have `.compact()`", 4)],
    );
}

/// What is left out while something is pressed is no error, because the program works without it.
#[test]
fn what_a_device_leaves_out_for_a_moment() {
    let main = "app Small { window Main { Home() } }\n\
                component Home {\n  Box(size: 40px, on click => {}, label: \"a\", when pressed { set scale = 0.9 })\n}\n";
    let notes = played(main).notes;
    let left =
        |note: &String| note.contains("while something is pressed") && note.contains("`scale`");
    assert!(notes.iter().any(left), "{notes:?}");
}

/// Numbers, dates and times are written as everywhere else, in the languages of the program: they look like the same texts written out.
#[test]
fn texts_of_numbers_and_dates() {
    for language in ["en", "de", "de-AT", "en-GB", "pl", "hi"] {
        let all = mosaic_locale::data::whole(&[language]);
        let number = |number: &str| all.number_text(number, language);
        let percent = |part: &str| all.percent_text(part, language);
        let date = |(year, month, day), style| all.date_text(year, month, day, style, language);
        let time = |(h, m, s), seconds| all.time_text(h, m, s, seconds, language);
        let texts = [
            ("(1234567).text()", number("1234567")),
            ("(-1234).text()", number("-1234")),
            ("1234.5678.text()", number("1234.568")),
            ("(-2.5).text(digits: 2)", number("-2.50")),
            ("0.0004.text()", number("0")),
            ("45.6%.text()", percent("0.456")),
            ("(-5%).text()", percent("-0.05")),
            ("0.5%.text()", percent("0.005")),
            ("Date(2026, 12, 24).text()", date((2026, 12, 24), 1)),
            ("Date(2024, 2, 29).text(.full)", date((2024, 2, 29), 3)),
            ("Date(1969, 7, 5).text(.short)", date((1969, 7, 5), 0)),
            (
                "Date(2000, 3, 1).text(.weekday_and_day_short)",
                date((2000, 3, 1), 7),
            ),
            ("Date(1900, 1, 31).text(.month)", date((1900, 1, 31), 8)),
            ("Time(18, 5).text()", time((18, 5, 0), false)),
            ("Time(0, 30, 7).text(seconds: true)", time((0, 30, 7), true)),
            (
                "Instant(1798103100000.0).text(.long)",
                all.moment_text(2026, 12, 24, 9, 5, 2, language),
            ),
            (
                "Weekday.friday.text(length: .short)",
                all.weekday_text(4, 1, language),
            ),
            ("Date.month_name(3)", all.month_text(3, 0, language)),
        ];
        let seen = |texts: Vec<String>| {
            // Two columns, so that all of them are on the display.
            let column = |texts: &[String]| {
                let texts = texts.iter().map(|text| format!("      Text({text})\n"));
                format!("    Column {{\n{}    }}\n", texts.collect::<String>())
            };
            let (left, right) = texts.split_at(8);
            let mut main = format!(
                "app Small {{ window Main {{ Home() }} }}\ncomponent Home {{\n  Row {{\n{}{}  }}\n}}\n",
                column(left),
                column(right),
            );
            main += &imports_for(&main);
            let folder = TestFolder::package(&main);
            folder.write(
                "mosaic.toml",
                format!("name = \"small\"\nversion = \"1.0.0\"\nlanguage = \"{language}\"\n"),
            );
            match play(folder.path()).expect("there is a C compiler") {
                Ok(program) => (program.run(480, 240, &[Step::Look]).expect("it runs")).remove(0),
                Err(wrong) => panic!("{}", wrong.text(crate::style::Style::default())),
            }
        };
        let written = seen(texts.iter().map(|(call, _)| (*call).to_owned()).collect());
        let expected = seen(texts.iter().map(|(_, text)| format!("{text:?}")).collect());
        assert_eq!(written.views, expected.views, "{language}: {texts:?}");
        assert!(written == expected, "{language}: {texts:?}");
    }
}

#[test]
fn random_numbers() {
    let main = "app Small { window Main { Home() } }\n\
                component Home {\n  consume random\n  state all: List<int> = []\n  Column {\n    \
                Button(on click => { all = (1..40).map(_ => random.int(1, 6)) }) { \"Roll\" }\n  \
                Text(if all.is_empty { \"none\" } else { \"${all.min()} to ${all.max()}\" })\n  }\n}\nimport std.ui.{Button}\n";
    let program = played(main);
    assert!(
        program
            .notes
            .iter()
            .any(|note| note.contains("`mcu_random`"))
    );
    let steps = |wait| {
        [
            Step::Wait(wait),
            Step::Down(30, 20),
            Step::Up(30, 20),
            Step::Look,
        ]
    };
    let look = |wait| {
        program
            .run(WIDTH, HEIGHT, &steps(wait))
            .expect("it runs")
            .remove(0)
    };
    // Forty throws have every number.
    let folder = TestFolder::package(&main.replace("(1..40).map(_ => random.int(1, 6))", "[1, 6]"));
    let Ok(expected) = play(folder.path()).expect("there is a C compiler") else {
        panic!("it can't run on a device");
    };
    let expected = expected
        .run(WIDTH, HEIGHT, &steps(1))
        .expect("it runs")
        .remove(0);
    assert_eq!(look(1), expected);
    assert_eq!(look(1), look(1));
}

/// Another window covers the first one, and its button closes it.
#[test]
fn a_window_that_opens_later() {
    let program = played(
        "app Small {
  window Main { Home() }
  window More(title: \"More\") { Text(\"more\") }
}
component Home {
  consume window
  Box(width: .fill, height: .fill, background: #cc0000, on click => window.open(.more)) { \"home\" }
}
",
    );
    let press = |x, y| {
        [
            Step::Down(x, y),
            Step::Up(x, y),
            Step::Wait(1000),
            Step::Look,
        ]
    };
    let steps = [&[Step::Look][..], &press(40, 100), &press(300, 20)].concat();
    let looks = program.run(WIDTH, HEIGHT, &steps).expect("it runs");
    let count = |at: usize| looks[at].views.len();
    assert!(count(1) > count(0) + 3, "it is there");
    assert_ne!(looks[1].display, looks[0].display);
    let other = (looks[2].display.iter().zip(&looks[0].display)).filter(|(a, b)| a != b);
    assert_eq!(other.count(), 0, "it is closed, {:?}", looks[2].views);
}

/// Plays a program whose main file has this in it.
#[track_caller]
fn played(main: &str) -> Played {
    let folder = TestFolder::package(main);
    match play(folder.path()).expect("there is a C compiler") {
        Ok(played) => played,
        Err(ended) => panic!("{}", ended.text(crate::style::Style::default())),
    }
}

const NAMES: &str = "app Names { window Main { Home() } }
component Home {
  state name = \"\"
  state done = 0
  Column(gap: 8px, pad: 12px) {
    TextField(value: bind name, label: \"Name\", on submit => done += 1)
    Text(\"$name, $done\")
  }
}\nimport std.ui.{TextField}
";

#[test]
fn keys_type_into_a_field() {
    let program = played(NAMES);
    let look = |typed: &str| {
        let mut steps = vec![Step::Key(key::NEXT)];
        steps.extend(typed.chars().map(|c| Step::Key(u32::from(c))));
        steps.push(Step::Look);
        program.run(320, 240, &steps).expect("it runs").remove(0)
    };
    let (none, ada) = (look(""), look("Ada"));
    assert_ne!(none.display, ada.display);
    assert_ne!(ada.display, look("Adam").display);
    // The second one has two bytes.
    assert_eq!(ada, look("Adaä\u{8}"));
    assert_eq!(none, look("\u{8}A\u{8}\u{8}"));
    assert_ne!(ada, look("Ada\r"));
    assert_eq!(look("Ada\r"), look("Ad\ra"));
}

#[test]
fn keys_reach_what_is_out_of_sight() {
    let rows = "app Rows { window Main { Home() } }
component Home {
  state last = 0
  Column {
    Text(\"Row $last\")
    Scroll(fill: 1fr) {
      for i in 1..20 {
        Button(on click => last = i) { \"Choose $i\" }
      }
    }
  }
}\nimport std.ui.{Button}
";
    let program = played(rows);
    let look = |steps: &[Step]| {
        let steps = [steps, &[Step::Look]].concat();
        program.run(320, 240, &steps).expect("it runs").remove(0)
    };
    let top = |seen: &Seen, button: usize| {
        let mut buttons = seen.views.iter().filter(|view| view.kind == "Row");
        buttons.nth(button).expect("there are 20").place[1]
    };
    let first = look(&[]);
    assert!(top(&first, 14) > 240 * 64, "the last ones aren't in sight");
    let at_15 = look(&[Step::Key(key::NEXT); 15]);
    assert!(
        (0..240 * 64).contains(&top(&at_15, 14)),
        "{:?}",
        at_15.views
    );
    // Back from the first one is the last one.
    let last = look(&[Step::Key(key::BEFORE)]);
    assert!((0..240 * 64).contains(&top(&last, 19)), "{:?}", last.views);
    assert_eq!(last, look(&[Step::Key(key::NEXT); 20]));
    assert!(top(&look(&[Step::Key(key::DOWN)]), 0) < top(&first, 0));
    let both = [Step::Key(key::DOWN), Step::Key(key::UP)];
    assert_eq!(first, look(&both));
}

/// Limits that aren't a length: a part of what is around a view, and the size of its content.
const LIMITS: &[(&str, &str)] = &[
    (
        "max_width",
        "Column(width: 200px, gap: 4px) {
    Box(max_width: 50%, height: 12px, background: #cc0000)
    Row {
      Box(max_width: 25%, height: 12px, background: #00aa00) { Box(width: 90px, height: 4px) }
      Box(fill: true, height: 12px, background: #0000cc)
    }
    Box(width: 100%, max_width: .hug, background: #cccc00) { Text(\"as wide as this\") }
    Box(max_width: if open { 50% } else { .auto }, height: 12px, background: #cc0000)
    Box(max_width: if open { .auto } else { 50% }, height: 12px, background: #0000cc)
  }",
    ),
    (
        "min_width",
        "Column(width: 200px, gap: 4px, align: .start) {
    Box(min_width: 50%, height: 12px, background: #cc0000)
    Row(width: 150px, gap: 8px) {
      Text(\"Two words\", min_width: .hug)
      Text(\"A long sentence beside it takes all the room\")
    }
    Box(width: 10%, min_width: .hug, background: #cccc00) { Text(\"not cut\") }
    Row(width: 100px) {
      Box(min_width: 0px, height: 12px, background: #00aa00) { Box(width: 90px, height: 4px) }
      Box(width: 60px, height: 12px, background: #0000cc)
    }
  }",
    ),
    (
        "max_height",
        "Column(height: 160px, width: 80px, gap: 4px) {
    Box(max_height: 25%, clip: true, background: #cc0000) { Box(width: 20px, height: 90px) }
    Box(height: 100%, max_height: .hug, background: #cccc00) { Text(\"b\") }
    Box(max_height: if open { 10% } else { .auto }, clip: true, background: #0000cc) { Box(width: 20px, height: 30px) }
  }",
    ),
    (
        "min_height",
        "Row(height: 160px, gap: 4px, align: .start) {
    Column(height: 160px, width: 40px) {
      Box(min_height: 50%, background: #cc0000)
      Box(height: 5%, min_height: .hug, background: #cccc00) { Text(\"b\") }
    }
    // What is as high as its content has nothing that this could be a part of.
    Column(width: 40px) {
      Box(min_height: 100%, background: #00aa00)
      Box(height: 30px, background: #0000cc)
    }
  }",
    ),
];

#[test]
fn limits_are_the_same_on_a_device() {
    for (name, view) in LIMITS {
        let folder = TestFolder::package(&format!(
            "app Limits {{ window Main {{ Home() }} }}
component Home {{
  state open = false
  Box(width: .fill, height: .fill, align: .top_start, on click => open = !open) {{
  {view}
  }}
}}
"
        ));
        same_at(name, folder.path(), &[&[], &[Act::Tap(300, 230)]]);
    }
}

/// `Checkbox` has a `max_width` of 100 % for a label with a digit, and none for others.
#[test]
fn a_number_breaks_only_where_a_device_has_no_room_for_it() {
    let program = played(
        "app Amounts { window Main { Home() } }
component Home {
  Column(align: .start) {
    Amount(label: \"1,234,567,890\", wide: 240px)
    Amount(label: \"1,234,567,890\", wide: 100px)
    Amount(label: \"Two words\", wide: 300px)
  }
}
component Amount {
  property label: string
  property wide: px
  state on = false
  Row(width: wide, gap: 8px) {
    Checkbox(label, value: bind on)
    Text(\"A long sentence beside it\")
  }
}
import std.ui.{RadioGroup}
import std.ui.{Checkbox}
",
    );
    let seen = (program.run(320, 240, &[Step::Look]))
        .expect("it runs")
        .remove(0);
    let texts = seen.views.iter().filter(|view| view.kind == "Text");
    let labels: Vec<_> = texts.step_by(2).map(|view| view.place).collect();
    let [whole, broken, words] = labels[..] else {
        panic!("{:?}", seen.views);
    };
    // A line is 20px high.
    assert_eq!([whole[3], words[3]], [20 * 64; 2], "{labels:?}");
    assert!(broken[3] > 20 * 64, "{labels:?}");
    assert!(broken[0] + broken[2] <= 100 * 64, "{labels:?}");
}

/// Lets a program go on until it waits for something else than this time.
fn rest(playing: &mut Playing, now: u32) {
    let begun = Instant::now();
    loop {
        let next = playing.pass(now);
        if playing.is_resting() && next.is_none_or(|next| next > now) {
            return;
        }
        assert!(begun.elapsed() < PATIENCE, "it never rests");
        assert_eq!(playing.end().map(|end| end.message), None);
        thread::sleep(Duration::from_millis(1));
    }
}

/// `run.py` measures the same two on a chip: 5040 and 42280 bytes. Larger pointers need more, but never twice as much.
/// Since then, buttons need less, and nobody has measured it on a chip again. So a quarter less is right as well.
#[test]
fn memory_is_counted_as_on_a_chip() {
    for (file, chip) in [("counter.mos", 5040), ("settings.mos", 42280)] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(file);
        let Ok(Ok(program)) = play(&path) else {
            panic!("{file} can't run on a device");
        };
        let memory = program.memory().expect("it runs");
        assert_eq!(memory.lines, 10240);
        assert!(
            (chip * 3 / 4..chip * 3 / 2).contains(&memory.heap),
            "{file}: {memory:?}"
        );
        assert_eq!(program.memory().expect("it runs"), memory);
    }
}

#[test]
fn a_device_that_is_used_shows_the_same() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/settings.mos");
    let Ok(Ok(program)) = play(&path) else {
        panic!("it can't run on a device");
    };
    let steps = [
        Step::Down(160, 200),
        Step::Move(160, 100),
        Step::Move(160, -2000),
        Step::Up(160, -2000),
        Step::Down(60, 200),
        Step::Up(60, 200),
        Step::Key(key::NEXT),
    ];
    let mut playing = program.start(WIDTH, HEIGHT, || {}).expect("it runs");
    rest(&mut playing, 0);
    assert!(playing.is_changed() && !playing.is_changed());
    let mut now = 0;
    for step in steps {
        now += 20;
        playing.touch(step);
        rest(&mut playing, now);
    }
    rest(&mut playing, now + 1000);
    let all = [&steps[..], &[Step::Wait(1000), Step::Look]].concat();
    let expected = program.run(WIDTH, HEIGHT, &all).expect("it runs").remove(0);
    assert_eq!(playing.seen().display, expected.display);
    assert_eq!(playing.size(), (WIDTH, HEIGHT));
}

#[test]
fn a_program_that_stops_says_why() {
    let program = played(
        "app Stops { window Main { Home() } }
component Home {
  state all = [1]
  Button(on click => all[7] = 2) { \"Stop\" }
}\nimport std.ui.{Button}
",
    );
    let mut playing = program.start(200, 100, || {}).expect("it runs");
    rest(&mut playing, 0);
    let shown = playing.seen();
    playing.touch(Step::Key(key::NEXT));
    playing.touch(Step::Key(key::ENTER));
    let begun = Instant::now();
    let end = loop {
        playing.pass(20);
        if let Some(end) = playing.end() {
            break end;
        }
        assert!(begun.elapsed() < PATIENCE, "it goes on");
        thread::sleep(Duration::from_millis(1));
    };
    assert!(
        end.message
            .starts_with("on the device, the program stops: "),
        "{end:?}"
    );
    assert_eq!(playing.seen().display.len(), shown.display.len());
}
