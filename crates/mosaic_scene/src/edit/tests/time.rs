//! The caret over time, and what the window hears.

use super::*;
use crate::edit::caret::{BLINK, TIRED};
use crate::{Host, Input, TextInputState};

/// Runs frames only when they are asked for. The result is when that was, and whether the caret is there.
fn run(desk: &mut Desk, until: f64) -> Vec<(f64, bool)> {
    let mut frames = Vec::new();
    let world = &mut desk.world;
    let mut frame = world.scene.frame(world.scene.now, &mut world.host);
    loop {
        for &area in &frame.damage {
            world.paint(area);
        }
        let Some(at) = frame.next.filter(|&at| at <= until) else {
            break;
        };
        assert!(at > world.scene.now, "it asks for the same time again");
        frame = world.scene.frame(at, &mut world.host);
        for area in &frame.damage {
            assert!(
                area.width() <= 8 && area.height() <= 40,
                "too much: {area:?}"
            );
        }
        let ix = world.scene.nodes.find(desk.field).unwrap();
        let input = crate::edit::field::field(&world.scene, ix).unwrap();
        frames.push((at, input.editor.as_ref().unwrap().caret_on));
    }
    desk.world.now = until;
    frames
}

#[test]
fn a_caret_blinks_and_gets_tired() {
    let mut desk = Desk::new("ab|c", field());
    let start = desk.world.scene.now;
    let frames = run(&mut desk, start + 10_000.0);
    assert!((17..20).contains(&frames.len()), "{} frames", frames.len());
    for pair in frames.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= 500.0);
        assert_ne!(pair[0].1, pair[1].1);
    }
    assert!(!frames[0].1);
    // Typing makes it visible at once, and for a whole while.
    if frames.last().unwrap().1 {
        run(&mut desk, start + 10_000.0 + BLINK);
    }
    desk.run("'x'");
    let now = desk.world.scene.now;
    let frames = run(&mut desk, now + BLINK + 1.0);
    assert_eq!(frames, [(now + BLINK, false)]);
    // In the end it stays, and nothing wakes up anymore.
    let frames = run(&mut desk, now + 1e6);
    let (last, on) = *frames.last().unwrap();
    assert!(on && last <= now + TIRED + BLINK, "{last} {on}");
    desk.world.check();
}

#[test]
fn a_still_caret() {
    let mut desk = Desk::new("ab|c", field());
    desk.world.scene.set_reduced_motion(true);
    let now = desk.world.scene.now;
    assert_eq!(run(&mut desk, now + 1e6), []);
    let input = crate::edit::field::field(&desk.world.scene, desk.ix()).unwrap();
    assert!(input.editor.as_ref().unwrap().caret_on);
    // With something selected there is none.
    let mut desk = Desk::new("^ab|c", field());
    let now = desk.world.scene.now;
    assert_eq!(run(&mut desk, now + 1e6), []);
    // Nor without the focus.
    let mut desk = Desk::new("ab|c", field());
    desk.focus(false);
    let now = desk.world.scene.now;
    assert_eq!(run(&mut desk, now + 1e6), []);
}

/// Every picture is the same as if it had been painted at once, also while the caret blinks and things move.
#[test]
fn blinking_paints_enough() {
    for scale in [1.0, 1.5, 2.0] {
        let spec = field().size(60.0, 30.0).pad(4.0).border(1.0, 0x0000_00ff);
        let mut desk = Desk::new("some words that are too long|", spec);
        desk.world.resize(400.0, 300.0, scale);
        for step in 0..60 {
            desk.world.now += 200.0;
            desk.world.check();
            match step % 9 {
                3 => desk.run("Left Left"),
                5 => desk.run("Control-Left"),
                7 => desk.run("End"),
                _ => {}
            }
        }
    }
}

fn told(desk: &mut Desk) -> Vec<Option<TextInputState>> {
    desk.asks()
        .into_iter()
        .filter_map(|ask| match ask {
            Ask::TextInput(state) => Some(state),
            _ => None,
        })
        .collect()
}

#[test]
fn the_window_knows_what_is_typed() {
    let spec = field()
        .p(
            PropId::Input,
            Value::Enum(mosaic_abi::InputKind::Email as u8),
        )
        .size(100.0, 30.0)
        .pad(5.0);
    let mut desk = Desk::new("ab|c", spec);
    let all = told(&mut desk);
    let state = all.last().unwrap().clone().unwrap();
    assert_eq!((&*state.text, state.selection), ("abc", (2, 2)));
    assert_eq!(state.kind, mosaic_abi::InputKind::Email);
    assert!(!state.multiline);
    let (at, size) = state.caret;
    let place = desk.place(2);
    assert!(
        (at.x - place.0).abs() <= 1.0 && at.y >= 5.0,
        "{at:?} {place:?}"
    );
    assert!(size.height > 5.0);
    // Nothing is new.
    desk.world.now += 5000.0;
    desk.world.check();
    assert_eq!(told(&mut desk), []);

    desk.run("Shift-Left");
    desk.world.check();
    let state = told(&mut desk).pop().unwrap().unwrap();
    assert_eq!(state.selection, (2, 1));

    // What an input method works on isn't part of the text.
    desk.run("Right");
    desk.compose("xyz", Some((3, 3)));
    desk.world.check();
    let state = told(&mut desk).pop().unwrap().unwrap();
    assert_eq!((&*state.text, state.selection), ("abc", (2, 2)));
    assert!(state.caret.0.x > at.x + 5.0);

    desk.focus(false);
    desk.world.check();
    assert_eq!(told(&mut desk), [None]);
    desk.world.check();
    assert_eq!(told(&mut desk), []);
    // Gone with the field.
    desk.focus(true);
    desk.world.check();
    assert_eq!(told(&mut desk).len(), 1);
    desk.world.scene.remove(desk.field);
    desk.world.check();
    assert_eq!(told(&mut desk), [None]);
}

/// A keyboard on the screen makes the window smaller, and the caret stays in sight.
#[test]
fn a_smaller_window() {
    let mut world = World::new(200.0, 300.0);
    let page = world.add(view(NodeKind::Scroll).grow().wide().with([
        crate::tests::block(100.0, 250.0, 0xff00_00ff),
        field().size(100.0, 30.0),
        crate::tests::block(100.0, 400.0, 0x00ff_00ff),
    ]));
    world.check();
    let input = world.child(page, 1);
    let ix = world.scene.nodes.find(input).unwrap();
    crate::edit::focused(&mut world.scene, ix, true);
    world.check();
    assert_eq!(world.at(input)[1], 250.0);
    world.resize(200.0, 150.0, 1.0);
    world.check();
    let [_, y, _, _] = world.at(input);
    assert!(y >= 0.0 && y + 15.0 <= 150.0, "{y}");
}

/// A program that removes the field, or takes the focus away, while it hears of a change.
#[test]
fn programs_that_take_the_field_away() {
    for what in 0..3 {
        let mut desk = Desk::new("ab|c", field());
        let field = desk.field;
        desk.world.host.event = Some(Box::new(move |scene, _, event, _| {
            if event != EventId::Change {
                return;
            }
            match what {
                0 => scene.remove(field),
                1 => {
                    let ix = scene.nodes.find(field).unwrap();
                    crate::edit::focused(scene, ix, false);
                }
                _ => {
                    // Somewhere else in the tree.
                    let root = scene.root();
                    let row = view(NodeKind::Row).build(scene);
                    scene.insert(root, row, None);
                    scene.insert(row, field, None);
                }
            }
        }));
        let ix = desk.ix();
        let World { scene, host, .. } = &mut desk.world;
        crate::edit::insert(scene, ix, &"x".into(), host);
        crate::edit::compose(scene, ix, &"abc".into(), None, None, host);
        host.settle(scene, 0.0);
        desk.world.check();
        desk.world.input(Input::WindowFocus(false));
        desk.world.check();
    }
}
