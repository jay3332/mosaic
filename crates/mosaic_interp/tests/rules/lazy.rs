//! A lazy column whose items change in every way. What is near the visible part has to be there, in the right order, and keep its state.

use crate::common::shown::Shown;
use mosaic_abi::{NodeKind, PropId};
use mosaic_scene::{Input, Modifiers, NodeId, Point, Value as Prop};

const APP: &str = r#"
component App {
  state keys: List<int> = []
  state seed = 1
  state fresh = 100
  func any(below: int) -> int {
    seed = (seed * 75 + 74) % 65537
    return seed % below
  }
  func add(count: int) {
    for _ in 0..<count { fresh += 1; keys.insert(fresh, any(keys.count + 1)) }
  }
  func drop(count: int) {
    for _ in 0..<count { if keys.count > 0 { let gone = keys.remove(any(keys.count)) } }
  }
  func move(count: int) {
    for _ in 0..<count {
      if keys.count > 0 {
        let from = any(keys.count)
        let key = keys[from]
        let gone = keys.remove(from)
        keys.insert(key, any(keys.count + 1))
      }
    }
  }
  func again() {
    if keys.count > 0 { keys.insert(keys[any(keys.count)], any(keys.count + 1)) }
  }
  func back() {
    let old = keys
    for i in 0..<old.count { keys[i] = old[old.count - 1 - i] }
  }
  func tell() { for key in keys { print("$key") } }
  Column {
    Row {
      Box(width: 20px, height: 20px, on click { add(1); tell() })
      Box(width: 20px, height: 20px, on click { add(20); tell() })
      Box(width: 20px, height: 20px, on click { drop(1); tell() })
      Box(width: 20px, height: 20px, on click { drop(any(keys.count + 1)); tell() })
      Box(width: 20px, height: 20px, on click { move(1); tell() })
      Box(width: 20px, height: 20px, on click { move(10); tell() })
      Box(width: 20px, height: 20px, on click { again(); tell() })
      Box(width: 20px, height: 20px, on click { back(); tell() })
      Box(width: 20px, height: 20px, on click { add(3); drop(3); tell() })
    }
    Scroll(id: "list", width: 200px, height: 90px) {
      Column(lazy: true) { for key in keys key key { Item(key: key) } }
    }
  }
}
component Item {
  property key: int
  state clicks = 0
  Box(width: 200px, height: 20px, on click => clicks += 1) { Text("$key:$clicks", height: 20px) }
}
"#;

/// Where the scroll begins and ends.
const LIST: (f32, f32) = (20.0, 110.0);

/// The items that can be seen at least in part, with their places in the list, from the first to the last.
fn seen(shown: &mut Shown) -> Vec<(usize, i64, u32)> {
    let scene = shown.rt.window_scene(0);
    let mut work = vec![scene.root()];
    let mut nodes: Vec<NodeId> = Vec::new();
    while let Some(node) = work.pop() {
        nodes.push(node);
        let from = work.len();
        work.extend(scene.children(node));
        work[from..].reverse();
    }
    let scroll = nodes
        .iter()
        .find(|node| scene.kind(**node) == Some(NodeKind::Scroll));
    let (offset, ..) = scene
        .scroll_state(*scroll.expect("there is one"))
        .expect("it scrolls");
    let texts = nodes.iter().filter_map(|node| {
        let Prop::Str(text) = scene.prop(*node, PropId::Text) else {
            return None;
        };
        let (key, clicks) = text.as_str().split_once(':')?;
        let (at, size) = scene.rect(*node)?;
        if at.y + size.height <= LIST.0 || at.y >= LIST.1 {
            return None;
        }
        let place = (at.y - LIST.0 + offset.y) / 20.0;
        assert_eq!(place.fract(), 0.0, "all are equally high");
        Some((place as usize, key.parse().ok()?, clicks.parse().ok()?))
    });
    texts.collect()
}

/// For each item the place that it goes to: the first of several with the same key goes to the first.
fn goes_to(old: &[i64], new: &[i64]) -> Vec<Option<usize>> {
    let mut taken = vec![false; new.len()];
    let place = |key: &i64| {
        let place = (0..new.len()).find(|at| !taken[*at] && new[*at] == *key)?;
        taken[place] = true;
        Some(place)
    };
    old.iter().map(place).collect()
}

#[test]
fn items_near_the_visible_part_are_there() {
    let mut state = 7u64;
    let mut below = move |n: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) % n
    };
    for round in 0..12 {
        let mut shown = Shown::new(APP);
        let mut keys: Vec<i64> = Vec::new();
        let mut before: Vec<(usize, i64, u32)> = Vec::new();
        for step in 0..60 {
            let name = format!("round {round}, step {step}");
            match below(14) {
                at @ 0..=8 => {
                    shown.click(0, 10.0 + 20.0 * at as f32, 10.0);
                    let new = shown.printed();
                    let new = new.split("; ").filter(|key| !key.is_empty());
                    let new: Vec<i64> = new.map(|key| key.parse().expect("a key")).collect();
                    let places = goes_to(&keys, &new);
                    before = before
                        .into_iter()
                        .filter_map(|(at, key, clicks)| Some((places[at]?, key, clicks)))
                        .collect();
                    keys = new;
                }
                9 | 10 if !before.is_empty() => {
                    let y = LIST.0 + 1.0 + below(88) as f32;
                    let scene_before = seen(&mut shown);
                    shown.click(0, 100.0, y);
                    let after = seen(&mut shown);
                    let changed = after.iter().zip(&scene_before).filter(|(a, b)| a != b);
                    assert!(changed.count() <= 1, "{name}: one item was clicked");
                    before.clear();
                }
                _ => {
                    let input = Input::Wheel {
                        time: shown.now,
                        precise: true,
                        position: Point::new(100.0, 60.0),
                        delta: Point::new(0.0, below(200) as f32 - 100.0),
                        modifiers: Modifiers::default(),
                    };
                    shown.rt.input(0, input);
                    shown.frame(0.0);
                }
            }
            shown.frame(1000.0);
            assert_eq!(shown.stopped(), None, "{name}");
            let now = seen(&mut shown);
            let wanted = (90.0f32 / 20.0) as usize;
            assert!(
                now.len() >= keys.len().min(wanted),
                "{name}: {now:?} of {}",
                keys.len()
            );
            for (first, second) in now.iter().zip(now.iter().skip(1)) {
                assert_eq!(first.0 + 1, second.0, "{name}: one after the other");
            }
            for (at, key, clicks) in &now {
                assert_eq!(keys.get(*at), Some(key), "{name}: item {at} of {keys:?}");
                if let Some((.., old)) = before.iter().find(|(place, ..)| place == at) {
                    assert_eq!(clicks, old, "{name}: item {at} was seen before");
                }
            }
            before = now;
            assert_eq!(shown.rt.remains(), [""; 0], "{name}");
        }
    }
}
