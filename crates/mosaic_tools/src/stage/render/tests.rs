use super::*;

const PROGRAM: &str = "\
component Save {
  property label: string = \"Save\"
  Button(label, on click {})
}
component Whole {
  Column(width: .fill, height: .fill) { \"top\" }
}
component Broken {
  property count: int = 0
  Text(\"${10 / count}\")
}
";

fn shots(what: &str, given: &[(&str, &str)]) -> Shots {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", PROGRAM)]);
    let subject = Subject::find(&workspace, what).unwrap();
    let around = Surroundings::read(given.iter().copied()).unwrap();
    match Shots::take(&workspace, &subject, &around) {
        Ok(shots) => shots,
        Err(refusal) => panic!("{refusal:?}"),
    }
}

/// The pixels of a part of a picture.
fn cut(picture: &Pixmap, area: IRect) -> Vec<u32> {
    let rows = area.top..area.bottom;
    let pixels = rows.flat_map(|y| (area.left..area.right).map(move |x| (x, y)));
    pixels.map(|(x, y)| picture.get(x, y)).collect()
}

#[test]
fn a_sheet_has_the_pictures_as_they_are() {
    for scale in [None, Some(1.0), Some(1.5)] {
        let mut shots = shots("Save", &[("size", "120x40,200x50"), ("dark", "both")]);
        let sheet = shots.sheet(scale);
        assert_eq!(sheet.scale, scale.unwrap_or(2.0));
        assert_eq!(sheet.places.len(), 4);
        for (shot, place) in sheet.places.iter().enumerate() {
            assert!(sheet.pixels.bounds().contains(&place.grow(1)));
            let single = shots.single(shot, Some(sheet.scale));
            assert_eq!(cut(&sheet.pixels, *place), single.pixels.pixels(), "{shot}");
        }
    }
}

#[test]
fn labels_say_what_differs() {
    let labels = |given: &[(&str, &str)]| {
        let shots = shots("Save", given);
        let labels = (0..shots.all.len()).map(|shot| shots.label(shot));
        (
            shots.common.clone(),
            labels.collect::<Vec<_>>(),
            shots.group,
        )
    };
    let size = ("size", "120x40");
    assert_eq!(labels(&[size]), (vec!["120x40".into()], vec!["".into()], 1));
    let (common, all, group) = labels(&[size, ("dark", "both"), ("locale", "de")]);
    assert_eq!(common, ["120x40", "de"]);
    assert_eq!((&all[..], group), (&["light".into(), "dark".into()][..], 2));
    let props = r#"[{"label": "Go"}, {"label": "Stop"}, {}]"#;
    let (_, all, group) = labels(&[size, ("props", props), ("text-scale", "1,2")]);
    let expected = [
        "label: \"Go\", text 1x",
        "label: \"Go\", text 2x",
        "label: \"Stop\", text 1x",
        "label: \"Stop\", text 2x",
        "text 1x",
        "text 2x",
    ];
    assert_eq!((all, group), (expected.map(String::from).to_vec(), 2));
}

#[test]
fn there_is_room_for_everything() {
    let mut pen = Pen::new();
    let title = [Words {
        text: "Something with a name that is longer than the sheet is wide",
        is_strong: true,
    }];
    let cell = |width, height, label: &str| Cell {
        size: Size::new(width, height),
        label: vec![label.into(), "dark".into()],
    };
    let long = "a label with so many words that it needs several lines, and then some more words";
    let sheets: [Vec<Cell>; 5] = [
        (0..12).map(|_| cell(20.0, 20.0, "20x20")).collect(),
        (0..7).map(|_| cell(8.0, 8.0, long)).collect(),
        vec![cell(1280.0, 800.0, "wide"), cell(390.0, 844.0, "narrow")],
        (0..40)
            .map(|n| cell(300.0, 40.0 * n as f32, "tall"))
            .collect(),
        vec![cell(1.0, 9000.0, "a line"), cell(9000.0, 1.0, "another")],
    ];
    for (number, cells) in sheets.iter().enumerate() {
        for group in [1, cells.len()] {
            let mut sheet = Sheet {
                pen: &mut pen,
                title: &title,
                cells,
                group,
            };
            let room = Room {
                width: SIDE,
                height: SIDE,
                pixels: f32::INFINITY,
            };
            let plan = sheet.plan(1.0, room);
            assert!(plan.width.max(plan.height) as f32 <= SIDE, "{number}");
            let all = IRect::new(0, 0, plan.width, plan.height);
            let areas = plan.cells.iter().flat_map(|(place, label, (x, y))| {
                let size = label.size();
                let label = IRect::new(*x, *y, size.width.ceil() as i32, size.height as i32);
                [*place, label]
            });
            let areas: Vec<IRect> = areas.collect();
            for (at, area) in areas.iter().enumerate() {
                assert!(all.contains(area), "{number}: {area:?} in {all:?}");
                for other in &areas[..at] {
                    assert!(
                        area.intersect(other).is_empty(),
                        "{number}: {area:?} {other:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn phones_stand_next_to_each_other_and_rows_below() {
    let columns = |size: &str| {
        let mut shots = shots("Whole", &[("size", size), ("dark", "both")]);
        let sheet = shots.sheet(None);
        let first = sheet.places[0].top;
        sheet
            .places
            .iter()
            .filter(|place| place.top == first)
            .count()
    };
    assert_eq!(columns("390x844"), 2);
    assert_eq!(columns("390x60"), 1);
    // A row for light, and one for dark.
    assert_eq!(columns("390x844,1280x800"), 2);
}

#[test]
fn what_is_empty_is_left_out() {
    let sizes = [("size", "300x800,300x50"), ("dark", "both")];
    let mut shots = shots("Save", &sizes);
    let sheet = shots.sheet(None);
    let [empty, full, ..] = sheet.empty_below[..] else {
        panic!();
    };
    let from = empty.expect("a button isn't 800 px high");
    assert!((20.0..60.0).contains(&from), "{from}");
    assert_eq!(full, None);
    // It is still as it was down to there.
    let place = sheet.places[0];
    assert_eq!(place.height() as f32, (from + EDGE) * sheet.scale);
    let single = shots.single(0, Some(sheet.scale));
    assert_eq!(single.pixels.height() as f32, 800.0 * sheet.scale);
    let top = IRect::new(0, 0, place.width() as i32, place.height() as i32);
    assert_eq!(cut(&sheet.pixels, place), cut(&single.pixels, top));
    // Whoever says how large it is gets all of it.
    let sheet = shots.sheet(Some(1.0));
    assert_eq!(
        (sheet.empty_below[0], sheet.places[0].height()),
        (None, 800)
    );
}

#[test]
fn a_terminal_has_little_room() {
    let mut shots = shots("Save", &[("size", "300x100,900x100"), ("dark", "both")]);
    let sheet = shots.sheet_within(1.0, (500, 700));
    assert!(sheet.is_smaller && sheet.pixels.width() <= 500 && sheet.pixels.height() <= 700);
    let sheet = shots.sheet_within(1.0, (2000, 2000));
    assert_eq!(sheet.scale, 1.0);
}

#[test]
fn motion_ends_before_the_picture() {
    let colors = |after: &str| {
        let mut shots = shots("Save", &[("size", "300x100"), ("after", after)]);
        shots.single(0, None).pixels.pixels().to_vec()
    };
    let hovered = colors("hover button");
    assert_ne!(hovered, colors(""));
    assert_eq!(hovered, colors("hover button; wait 5s"));
    assert_ne!(colors("focus button"), hovered);
}

#[test]
fn what_stopped_has_a_picture_too() {
    let mut shots = shots("Broken", &[]);
    assert!(shots.all[0].notes.stop.is_some());
    assert!(shots.sheet(None).pixels.width() > 0);
}
