//! What a device shows, beside what everything else shows.
//!
//! The same program runs twice: as C on a board that is only played, and as `mosaic render` shows it, for fingers and with less motion. Both are
//! touched at the same places. Then every view must stand at the same place, and the pictures must have the same colors as far as 16 bits have them.

use mosaic_base::json::Json;
use mosaic_scene::{Button, Input, Modifiers, NodeId, Point, PointerAction, PointerKind};

use super::*;
use crate::Answer;
use crate::stage::{Extent, Stage, Surroundings};
use crate::testing::TestFolder;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;

/// How far a view may be from its place, in px, from left to right. A device has no kerning, and the widths of its letters are rounded to 1/64 px,
/// so a text can be a little wider or narrower, and what stands beside it moves. In these two examples that is less than half a pixel.
const ACROSS: f32 = 0.5;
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
    let Ok(played) = play(&path).expect("there is a C compiler") else {
        panic!("{file} can't run on a device");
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
        for ((depth, kind, place), view) in normal.iter().zip(&seen.views) {
            let say = format!("{file} {acts:?}: {kind} {place:?}, and {view:?}");
            assert_eq!(*depth, view.depth, "{say}");
            // What holds the whole window is a `Box` there, and nothing of the program.
            assert!(*depth == 0 || *kind == view.kind, "{say}");
            let Some(place) = place else { continue };
            for (i, normal) in place.iter().enumerate() {
                let far = (normal - view.place[i] as f32 / 64.0).abs();
                let most = if i % 2 == 0 { ACROSS } else { DOWN };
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
            "{file} {acts:?}: other colors at {wrong:?}"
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
            // The dialog that asks before an account is deleted.
            &[end, Act::Tap(60, 200)],
        ],
    );
}

/// What the compiler says about a program, and the lines that it names.
#[track_caller]
fn refused(main: &str, expected: &[(&str, usize)]) {
    let folder = TestFolder::package(main);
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
    let light = "draw Light {\n  func pixel(at: Point, size: Size) -> Color = #ffffff\n}\n";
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
}

#[test]
fn an_app_with_more_than_a_display() {
    let home = "component Home { \"a\" }\n";
    let two = "app Small {\n  window Main { Home() }\n  window Other { Home() }\n}\n";
    refused(
        &format!("{two}{home}"),
        &[("it has one display, and this app has 2 windows", 1)],
    );
}
