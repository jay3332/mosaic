//! Pressing and dragging in a field.

use super::*;

fn click(desk: &mut Desk, index: usize, clicks: i32) {
    let (x, y) = desk.place(index);
    // A little to the right, so that it is the character after that place.
    desk.press(x + 1.0, y, clicks);
}

#[test]
fn a_press_moves_the_caret() {
    let spec = field().size(200.0, 40.0).pad(8.0);
    let mut desk = Desk::new("|hello world", spec);
    click(&mut desk, 3, 1);
    assert_eq!(desk.state(), "hel|lo world");
    desk.press(-50.0, 100.0, 1);
    assert_eq!(desk.state(), "|hello world");
    assert!(desk.press(1000.0, -100.0, 1));
    assert_eq!(desk.state(), "hello world|");
    // With Shift it selects from where the caret was.
    let (x, y) = desk.place(5);
    assert!(desk.press_with(x, y, with_shift()));
    assert_eq!(desk.state(), "hello| world^");
    let (x, y) = desk.place(2);
    desk.drag(x, y);
    assert_eq!(desk.state(), "he|llo world^");
    desk.world.check();
}

#[test]
fn more_clicks_select_more() {
    let text = "one, two  three\nfour five";
    let mut desk = Desk::new(&format!("|{text}"), area().size(300.0, 80.0));
    let rows = [
        (1, 2, "^one|, two  three\nfour five"),
        (3, 2, "one^,| two  three\nfour five"),
        (6, 2, "one, ^two|  three\nfour five"),
        (9, 2, "one, two^  |three\nfour five"),
        (6, 3, "^one, two  three|\nfour five"),
        (18, 3, "one, two  three\n^four five|"),
        (18, 4, "one, two  three\n^four five|"),
    ];
    for (at, clicks, after) in rows {
        click(&mut desk, at, clicks);
        assert_eq!(desk.state(), after, "{clicks} at {at}");
        desk.world.check();
    }
}

#[test]
fn dragging_selects() {
    let mut desk = Desk::new("|one two three four", field().size(300.0, 30.0));
    click(&mut desk, 5, 1);
    let (x, y) = desk.place(9);
    desk.drag(x, y);
    assert_eq!(desk.state(), "one t^wo t|hree four");
    let (x, _) = desk.place(1);
    desk.drag(x, 500.0);
    assert_eq!(desk.state(), "o|ne t^wo three four");
    desk.world.check();
    desk.release();
    desk.drag(0.0, 0.0);
    assert_eq!(desk.state(), "o|ne t^wo three four");

    // By words after a double click. The first one stays selected.
    click(&mut desk, 5, 2);
    assert_eq!(desk.state(), "one ^two| three four");
    let (x, y) = desk.place(9);
    desk.drag(x, y);
    assert_eq!(desk.state(), "one ^two three| four");
    let (x, y) = desk.place(1);
    desk.drag(x, y);
    assert_eq!(desk.state(), "|one two^ three four");
    let (x, y) = desk.place(5);
    desk.drag(x, y);
    assert_eq!(desk.state(), "one ^two| three four");

    // By lines after a triple click.
    let mut desk = Desk::new("|one two\nthree\nfour", area().size(300.0, 100.0));
    click(&mut desk, 9, 3);
    let (x, y) = desk.place(1);
    desk.drag(x, y);
    assert_eq!(desk.state(), "|one two\nthree^\nfour");
    let (x, y) = desk.place(16);
    desk.drag(x, y);
    assert_eq!(desk.state(), "one two\n^three\nfour|");
    desk.world.check();
}

/// The pointer is still down when something is typed. The selection doesn't come back when it moves.
#[test]
fn typing_ends_dragging() {
    let mut desk = Desk::new("|one two", field().size(300.0, 30.0));
    click(&mut desk, 0, 1);
    let (x, y) = desk.place(3);
    desk.drag(x, y);
    desk.run("'x'");
    assert_eq!(desk.state(), "x| two");
    desk.drag(x + 9.0, y);
    assert_eq!(desk.state(), "x| two");
}

#[test]
fn a_menu_for_what_is_selected() {
    let mut desk = Desk::new("one ^two| three", field().size(300.0, 30.0));
    let (x, y) = desk.place(5);
    assert!(!desk.press_with(x, y, right_button()));
    assert_eq!(desk.state(), "one ^two| three");
    let (x, y) = desk.place(1);
    assert!(!desk.press_with(x, y, right_button()));
    assert_eq!(desk.state(), "o|ne two three");
}

#[test]
fn secrets_have_no_words() {
    let spec = field()
        .size(300.0, 30.0)
        .p(PropId::Secure, Value::Bool(true));
    let mut desk = Desk::new("|one two", spec);
    click(&mut desk, 5, 2);
    assert_eq!(desk.state(), "^one two|");
}

/// The placeholder is no text.
#[test]
fn an_empty_field() {
    let spec = field()
        .size(300.0, 30.0)
        .p(PropId::Placeholder, string("What do you want?"));
    let mut desk = Desk::new("|", spec);
    for clicks in 1..4 {
        desk.press(60.0, 10.0, clicks);
        desk.drag(100.0, 10.0);
        assert_eq!(desk.state(), "|");
        desk.run("Shift-End Shift-Control-Right Control-a");
        assert_eq!(desk.state(), "|");
        desk.world.check();
    }
    desk.run("'x'");
    assert_eq!(desk.state(), "x|");
}

/// The caret stays in sight, in a field with one line and in one with many.
#[test]
fn a_field_scrolls() {
    let words = "many words that don't fit into such a small field";
    let mut desk = Desk::new(&format!("|{words}"), field().size(100.0, 30.0).pad(6.0));
    let inside = |desk: &Desk, height: f32| {
        let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
        let (x, y) = desk.place(input.selection().caret.index);
        assert!((5.9..=94.1).contains(&x), "{x} at {}", desk.state());
        assert!((6.0..=height - 6.0).contains(&y), "{y} at {}", desk.state());
    };
    for _ in 0..words.len() {
        desk.key("Right");
        desk.world.check();
        inside(&desk, 30.0);
    }
    for _ in 0..words.len() {
        desk.key("Left");
        desk.world.check();
        inside(&desk, 30.0);
    }
    assert!(desk.place(0).0 >= 6.0);
    desk.key("End");
    desk.world.check();
    // There is no empty room behind the end when something is deleted.
    let end = desk.place(words.len()).0;
    desk.run("Backspace Backspace Backspace");
    desk.world.check();
    assert!((desk.place(words.len() - 3).0 - end).abs() < 1.0);
    // Without the focus the start is shown.
    desk.focus(false);
    desk.world.check();
    assert_eq!(desk.place(0).0, 6.0);

    let lines = "1\n2\n3\n4\n5\n6\n7\n8\n9";
    let mut desk = Desk::new(&format!("|{lines}"), area().size(100.0, 70.0).pad(6.0));
    for key in [
        "Down",
        "Down",
        "Down",
        "Down",
        "Down",
        "Up",
        "Control-End",
        "PageUp",
        "PageDown",
    ] {
        desk.key(key);
        desk.world.check();
        inside(&desk, 70.0);
    }
    // A wheel can move it out of sight, until something is typed.
    let ix = desk.ix();
    let scene = &mut desk.world.scene;
    assert!(crate::edit::scroll_by(scene, ix, Point::new(0.0, -1000.0)));
    assert!(!crate::edit::scroll_by(scene, ix, Point::new(0.0, -1.0)));
    desk.world.check();
    assert!(desk.place(0).1 > 0.0);
    desk.run("'x'");
    desk.world.check();
    inside(&desk, 70.0);
    // Shift with a wheel, or a field that shows everything.
    assert!(!crate::edit::scroll_by(
        &mut desk.world.scene,
        ix,
        Point::new(5.0, 0.0)
    ));
}

/// What was typed is visible in the page around, also when the field grows with its lines.
#[test]
fn a_page_scrolls() {
    let mut desk = Desk::new("|", area().wide());
    let page = desk.world.add(view(NodeKind::Scroll).size(200.0, 100.0));
    desk.world.scene.insert(page, desk.field, None);
    desk.focus(true);
    for n in 0..20 {
        desk.run("Enter 'a'");
        desk.world.check();
        let [_, y, _, height] = desk.world.at(desk.field);
        let bottom = desk.world.at(page)[1] + 100.0;
        assert!(
            (y + height - bottom).abs() <= 1.0 || y + height < bottom,
            "line {n}: {y} {height} {bottom}"
        );
    }
    desk.key("Control-Home");
    desk.world.check();
    assert_eq!(desk.world.at(desk.field)[1], desk.world.at(page)[1]);
}

/// A pointer that is held beyond an edge goes on selecting.
#[test]
fn dragging_beyond_an_edge() {
    let mut desk = Desk::new("|1\n2\n3\n4\n5\n6\n7\n8\n9", area().size(100.0, 60.0));
    let (x, y) = desk.place(2);
    desk.press(x, y, 1);
    desk.drag(50.0, 90.0);
    let mut last = 0;
    let mut frames = 0;
    loop {
        let frame = desk.world.check();
        frames += 1;
        let (from, to) = desk.world.scene.selection(desk.field).unwrap();
        assert_eq!(from, 2);
        assert!(to >= last);
        last = to;
        if frame.next.is_none_or(|next| next > desk.world.now) {
            break;
        }
        assert!(frames < 500);
    }
    assert_eq!(last, 17);
    assert!(frames > 10, "too fast: {frames}");
    desk.drag(0.0, -40.0);
    for _ in 0..500 {
        desk.world.check();
    }
    assert_eq!(desk.world.scene.selection(desk.field), Some((2, 0)));
    desk.release();

    // The same in a page around a field that shows all of its lines.
    let mut desk = Desk::new("|1\n2\n3\n4\n5\n6\n7\n8\n9", area().wide());
    let page = desk.world.add(view(NodeKind::Scroll).size(100.0, 60.0));
    desk.world.scene.insert(page, desk.field, None);
    desk.focus(true);
    desk.world.check();
    desk.press(5.0, 5.0, 1);
    desk.drag(50.0, 90.0);
    for _ in 0..500 {
        desk.world.check();
    }
    assert_eq!(desk.world.scene.selection(desk.field).unwrap().1, 17);
}

#[test]
fn turned_and_scaled_fields() {
    let spec = field().size(200.0, 30.0).f(PropId::Rotate, 90.0);
    let mut desk = Desk::new("|one two three", spec);
    desk.world.allowed = 2;
    click(&mut desk, 5, 1);
    let (x, y) = desk.place(9);
    desk.drag(x, y);
    assert_eq!(desk.state(), "one t^wo t|hree");
    for _ in 0..8 {
        desk.world.now += 300.0;
        desk.world.check();
    }
    desk.key("Right");
    for _ in 0..8 {
        desk.world.now += 300.0;
        desk.world.check();
    }
}

fn handles(desk: &Desk) -> Vec<mosaic_paint::IRect> {
    let mut all = Vec::new();
    desk.world.scene.edit.handles.areas(&mut all);
    all
}

#[test]
fn fingers() {
    for system in [System::Other, System::Apple] {
        let apple = system == System::Apple;
        let spec = field().size(300.0, 30.0);
        let mut desk = Desk::new("|one two three four", spec).system(system);
        desk.world.check();
        assert_eq!(handles(&desk).len(), 0);
        // A tap.
        let (x, y) = desk.place(5);
        assert!(!desk.press_with(x, y, finger(1)));
        desk.world.check();
        assert_eq!(desk.state(), "one t|wo three four");
        assert_eq!(handles(&desk).len(), usize::from(!apple));
        // A long press.
        assert!(desk.press_with(x, y, finger(2)));
        desk.world.check();
        assert_eq!(desk.state(), "one ^two| three four");
        assert_eq!(handles(&desk).len(), 2);
        desk.release();

        // Moving the end, by where the handle is and not where the text is.
        let (end, _) = desk.place(7);
        let below = Point::new(end + if apple { 0.0 } else { 10.0 }, 30.0);
        let scene = &mut desk.world.scene;
        assert_eq!(crate::edit::grab(scene, Point::new(290.0, 100.0)), None);
        let node = crate::edit::grab(scene, below).expect("no handle there");
        assert_eq!(node, desk.ix());
        let by = desk.place(10).0 - end;
        desk.drag(below.x + by, below.y);
        assert_eq!(desk.state(), "one ^two th|ree four");
        desk.world.check();
        // Beyond the other end.
        let by = desk.place(1).0 - end;
        desk.drag(below.x + by, below.y);
        assert_eq!(desk.state(), "o|ne ^two three four");
        desk.world.check();
        // Never nothing.
        let by = desk.place(4).0 - end;
        desk.drag(below.x + by, below.y);
        assert_eq!(desk.state(), "o|ne ^two three four");
        desk.release();
        desk.world.check();
        // Typing makes them go away.
        desk.run("'x'");
        desk.world.check();
        assert_eq!(handles(&desk).len(), 0);
        assert_eq!(desk.state(), "ox|two three four");
    }
}

#[test]
fn the_caret_has_a_handle() {
    let mut desk = Desk::new("|one two three four", field().size(300.0, 30.0));
    let (x, y) = desk.place(5);
    desk.press_with(x, y, finger(1));
    desk.world.check();
    let node = crate::edit::grab(&mut desk.world.scene, Point::new(x, 40.0));
    assert_eq!(node, Some(desk.ix()));
    let to = desk.place(8).0;
    desk.drag(to, 40.0);
    assert_eq!(desk.state(), "one two |three four");
    desk.world.check();
    desk.focus(false);
    desk.world.check();
    assert_eq!(handles(&desk).len(), 0);
}

/// Handles lie above everything, so whatever moves below them has to be painted again.
#[test]
fn handles_over_a_page_that_scrolls() {
    let mut world = World::new(300.0, 200.0);
    let page = world.add(
        view(NodeKind::Scroll)
            .grow()
            .wide()
            .fill(0xffff_ffff)
            .with([
                crate::tests::text("a line"),
                crate::tests::block(200.0, 60.0, 0xddee_ffff),
                crate::tests::text("some more words").p(PropId::Selectable, Value::Bool(true)),
                crate::tests::block(200.0, 600.0, 0xffee_ddff),
            ]),
    );
    world.check();
    let label = world.scene.nodes.find(world.child(page, 2)).unwrap();
    assert!(crate::edit::press(
        &mut world.scene,
        label,
        Point::new(5.0, 5.0),
        &finger(2)
    ));
    crate::edit::release(&mut world.scene, label);
    world.check();
    for y in [3.0, 20.0, 22.5, 70.0, 100.0, 60.0, 0.0] {
        world.scene.scroll_to(page, Point::new(0.0, y));
        let frame = world.check();
        assert_eq!(frame.moves.len(), 1, "at {y}");
    }
}
