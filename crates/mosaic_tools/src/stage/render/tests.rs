use super::*;

const PROGRAM: &str = "\
import std.scene3d.{Camera, Material, Mesh, Scene3D}

component Save {
  property label: string = \"Save\"
  Button(label, on click {})
}
component Whole {
  Column(width: .fill, height: .fill) { \"top\" }
}
component Rows {
  Column(gap: 10px) {
    for i in 0..<100 key i { Text(\"Row $i\") }
  }
}
component Words {
  property label: string
  Text(label)
}
component Nothing {
  if false { \"x\" }
}
component Broken {
  property count: int = 0
  Text(\"${10 / count}\")
}
component Plate {
  Scene3D(\"A plate\", camera: Camera(tilt: 0deg, shows: 1, parallel: true), size: 60px) {
    Mesh(.panel(1, 1), material: Material(#ff0000, lit: false))
  }
}\nimport std.ui.{Button}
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
            assert!(sheet.pixels.bounds().contains(&place.area.grow(1)));
            let single = shots.single(shot, Some(sheet.scale));
            assert_eq!(
                cut(&sheet.pixels, place.area),
                single.pixels.pixels(),
                "{shot}"
            );
        }
    }
}

/// The picture of a scene in space is made again for each scale, and not a small one made larger.
#[test]
fn things_in_space_are_sharp_at_each_scale() {
    const RED: u32 = 0xff00_00ff;
    let mut shots = shots("Plate", &[("size", "60x60")]);
    for scale in [1.0, 3.0] {
        let picture = shots.single(0, Some(scale)).pixels;
        let side = picture.bounds().right;
        let row: Vec<u32> = (0..side).map(|x| picture.get(x, side / 2)).collect();
        // The plate is 28.2px wide.
        let red = row.iter().filter(|pixel| **pixel == RED).count() as f32 / scale;
        assert!((26.0..=29.0).contains(&red), "{scale}: {red}");
        let edges = row
            .iter()
            .filter(|pixel| **pixel != RED && **pixel != row[0]);
        assert!(edges.count() <= 2, "{scale}");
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
        "text 1x, label: \"Go\"",
        "text 2x, label: \"Go\"",
        "text 1x, label: \"Stop\"",
        "text 2x, label: \"Stop\"",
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
        columns: Vec::new(),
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
            let cells = plan.cells.iter();
            let areas = cells.flat_map(|cell| [cell.area, cell.label_area()]);
            let areas: Vec<IRect> = areas.collect();
            for cell in &plan.cells {
                let inside = |(_, part): &(usize, IRect)| cell.area.contains(part);
                assert!(cell.parts.iter().all(inside), "{number}");
            }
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
        let first = sheet.places[0].area.top;
        sheet
            .places
            .iter()
            .filter(|place| place.area.top == first)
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
    let from = sheet.places[0]
        .empty_below
        .expect("a button isn't 800 px high");
    assert!((20.0..60.0).contains(&from), "{from}");
    assert_eq!(sheet.places[1].empty_below, None);
    // It is still as it was down to there.
    let place = sheet.places[0].area;
    assert_eq!(place.height() as f32, (from + EDGE) * sheet.scale);
    let single = shots.single(0, Some(sheet.scale));
    assert_eq!(single.pixels.height() as f32, 800.0 * sheet.scale);
    let top = IRect::new(0, 0, place.width() as i32, place.height() as i32);
    assert_eq!(cut(&sheet.pixels, place), cut(&single.pixels, top));
    // Whoever says how large it is gets all of it.
    let sheet = shots.sheet(Some(1.0));
    assert_eq!(
        (sheet.places[0].empty_below, sheet.places[0].area.height()),
        (None, 800)
    );
}

#[test]
fn what_is_too_high_comes_in_columns() {
    let mut one = shots("Rows", &[("size", "300")]);
    let height = one.all[0].size.height;
    assert!(height > 3000.0, "{height}");
    let sheet = one.sheet(None);
    let [place] = &sheet.places[..] else {
        panic!();
    };
    assert!(
        place.columns > 1 && sheet.scale > 0.7,
        "{place:?} {}",
        sheet.scale
    );
    assert!(sheet.pixels.width().max(sheet.pixels.height()) as f32 <= SIDE);
    // Below its last column the paper is seen, and not another line.
    let corner = |x: i32, y: i32| sheet.pixels.get(x, y);
    let (right, bottom) = (
        sheet.pixels.width() as i32 - 1,
        sheet.pixels.height() as i32 - 1,
    );
    assert_eq!(corner(0, 0), corner(right, bottom));
    assert_eq!(corner(0, 0), corner(place.area.left, place.area.bottom + 2));
    // Every row is in one of them, and none is cut in two.
    let whole = one.single(0, Some(1.0));
    let free: Vec<bool> = whole.pixels.pixels().chunks(300).map(is_even).collect();
    let cell = Cell {
        size: Size::new(300.0, height),
        label: Vec::new(),
        columns: Vec::new(),
    };
    let folded = one.folded(0, &[cell]);
    assert!(folded.len() > 3);
    for cells in folded {
        let columns = &cells[0].columns;
        assert_eq!((columns[0].0, columns[columns.len() - 1].1), (0.0, height));
        for two in columns.windows(2) {
            assert_eq!(two[0].1, two[1].0);
            assert!(two[0].1 > two[0].0 && free[two[0].1 as usize], "{two:?}");
        }
    }
    // Whoever wants all pixels has them in one piece.
    assert_eq!(whole.places[0].columns, 1);
    assert_eq!(whole.pixels.height() as f32, height);
    // Light and dark next to each other too.
    let sheet = shots("Rows", &[("size", "300"), ("dark", "both")]).sheet(None);
    assert!(sheet.places.iter().all(|place| place.columns > 1));
}

#[test]
fn rows_begin_with_the_same_size_also_if_heights_differ() {
    let props =
        r#"[{"label": "A"}, {"label": "A label with so many words that it needs a second line"}]"#;
    let shots = shots("Words", &[("props", props), ("size", "100,300,500")]);
    assert_ne!(shots.all[0].size.height, shots.all[3].size.height);
    assert_eq!(shots.group, 3);
}

#[test]
fn each_window_has_its_name() {
    let mut workspace = Workspace::in_memory("app");
    let app = "app Desk {\n  window Main() { \"one\" }\n  window Other() { \"two\" }\n}\n";
    workspace.set_modules(&[("a.mos", app)]);
    let around = Surroundings::read([("dark", "both")]).unwrap();
    let shots = Shots::take(&workspace, &Subject::App(None), &around).unwrap();
    let labels: Vec<String> = (0..4).map(|shot| shots.label(shot)).collect();
    let expected = [
        "Desk Main, light",
        "Desk Other, light",
        "Desk Main, dark",
        "Desk Other, dark",
    ];
    assert_eq!(
        (&labels[..], shots.group),
        (&expected.map(String::from)[..], 2)
    );
}

#[test]
fn nothing_to_be_seen() {
    let mut nothing = shots("Nothing", &[("dark", "both")]);
    assert!(
        nothing
            .sheet(None)
            .places
            .iter()
            .all(|place| place.is_blank)
    );
    assert!(!shots("Save", &[]).sheet(None).places[0].is_blank);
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
