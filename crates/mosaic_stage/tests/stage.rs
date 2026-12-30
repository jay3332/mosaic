//! What a page says, and what it hears about it.

use mosaic_abi::{NodeKind, PropId, Shot};
use mosaic_stage::Stage;

const SCENE: f32 = 1.0;
const BALL: f32 = 2.0;
const SHOT: Shot = Shot {
    width: 100,
    height: 100,
    room: [0, 0, 100, 100],
};

fn kind(kind: NodeKind) -> f32 {
    f32::from(kind as u8)
}

fn value(name: f32, prop: PropId, numbers: &[f32]) -> Vec<f32> {
    let mut all = vec![
        3.0,
        name,
        f32::from(prop as u8),
        1.0,
        numbers.len() as f32,
    ];
    all.extend(numbers);
    all
}

/// A scene with a ball in it.
fn stage() -> Stage {
    let mut stage = Stage::default();
    let mut said = vec![0.0, SCENE, kind(NodeKind::SceneView)];
    said.extend([0.0, BALL, kind(NodeKind::Mesh)]);
    said.extend([2.0, SCENE, 1.0, BALL]);
    said.extend([6.0, SCENE, 1.0]);
    said.extend(value(SCENE, PropId::Distance, &[4.0]));
    said.extend(value(BALL, PropId::Shape, &[1.0, 0.5]));
    assert_eq!(stage.frame(0.0, false, &said), f64::INFINITY);
    assert!(stage.has_changed(1));
    stage.look(1, &SHOT);
    stage
}

#[test]
fn a_ball_in_a_scene() {
    let mut stage = stage();
    let (name, met) = stage.meet(1, [50.0, 50.0], 0).expect("it is there");
    assert_eq!(name, 2);
    assert!((met.normal[2] - 1.0).abs() < 0.05, "{:?}", met.normal);
    assert!(stage.meet(1, [2.0, 2.0], 0).is_none());
    // Nothing is said and nothing moves.
    assert_eq!(stage.frame(16.0, false, &[]), f64::INFINITY);
    assert!(!stage.has_changed(1));
    // It isn't there any more, and neither is what is asked about it.
    stage.frame(32.0, false, &[1.0, BALL]);
    stage.look(1, &SHOT);
    assert!(stage.meet(1, [50.0, 50.0], 0).is_none());
    assert!(stage.area(2).is_none());
}

#[test]
fn a_ball_that_moves() {
    let mut stage = stage();
    // A curve that is a line, for 100 ms.
    let motion = [0.0, 1.0, 100.0, 0.0, 0.0, 1.0, 1.0, 0.0];
    let mut said = value(BALL, PropId::Animate, &motion);
    said.extend(value(BALL, PropId::At, &[1.0, 0.0, 0.0]));
    let next = stage.frame(100.0, false, &said);
    let is_moving = stage.is_moving();
    assert!(is_moving && next < 200.0, "{next}");
    stage.frame(300.0, false, &[]);
    assert!(!stage.is_moving());
    // Answers are about the picture that was painted last.
    stage.look(1, &SHOT);
    let spot = stage.spot(2).expect("it is there");
    assert_eq!(spot.place, [1.0, 0.0, 0.0]);
}
