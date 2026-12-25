//! How long it takes to make and update views: `cargo run --release -p mosaic_interp --example views`.
//!
//! With a number after it, only so many of the steps are done, for a profiler. `again 500` makes 1,000 rows and removes them so often, without
//! frames, and `frames 500` with them.

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Instant;

use common::shown::Shown;
use mosaic_interp::Options;
use mosaic_scene::PointerAction;

const SOURCE: &str = r#"
service rows {
  state chosen: int = -1
  func choose(row: int) { chosen = row }
}
component App {
  consume rows
  state all: List<int> = []
  state base = 0
  func fill(count: int, from: int) {
    var new: List<int> = []
    for i in 0..<count { new.push(from + i) }
    all = new
  }
  Column {
    Row {
      Box(width: 20px, height: 20px, on click => fill(1000, 0))
      Box(width: 20px, height: 20px, on click => all[500] = 5000)
      Box(width: 20px, height: 20px, on click => rows.choose(all[300]))
      Box(width: 20px, height: 20px, on click => base += 1)
      Box(width: 20px, height: 20px, on click { let a = all[1]; all[1] = all[998]; all[998] = a })
      Box(width: 20px, height: 20px, on click { let gone = all.remove(400) })
      Box(width: 20px, height: 20px, on click => fill(1000, 10000))
      Box(width: 20px, height: 20px, on click => fill(0, 0))
      Box(width: 20px, height: 20px, on click => fill(10000, 0))
    }
    Column { for row in all key row { Item(row: row, base: base) } }
  }
}
component Item {
  property row: int
  property base: int
  consume rows
  state clicks = 0
  computed is_chosen: bool = rows.chosen == row
  Row(height: 20px, on click => clicks += 1) {
    Text("row $row")
    Text("${row + base}")
    if is_chosen { Text("chosen") }
    Text("$clicks")
  }
}
"#;

/// What the boxes at the top do, and which row is clicked.
const STEPS: [(&str, usize); 14] = [
    ("make 1000", 0),
    ("change one item", 1),
    ("choose a row", 2),
    ("choose the same", 2),
    ("a property of all", 3),
    ("swap two", 4),
    ("remove one", 5),
    ("click in a row", 20),
    ("click in a row", 20),
    ("replace all", 6),
    ("remove all", 7),
    ("make 10000", 8),
    ("click in a row", 20),
    ("remove all", 7),
];

fn main() {
    let started = Instant::now();
    let mut shown = Shown::with(SOURCE, Options::default());
    let ms = |since: Instant| since.elapsed().as_secs_f64() * 1e3;
    println!("{:20} {:8.2} ms", "start", ms(started));
    println!("{:20} {:>8}    {:>8}    parts removed", "", "turn", "frame");
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if let Some(what @ ("again" | "frames")) = first.as_deref() {
        let rounds: usize = args.next().map_or(1, |arg| arg.parse().expect("a number"));
        let start = Instant::now();
        for _ in 0..rounds {
            for at in [0, 7] {
                let x = 10.0 + 20.0 * at as f32;
                shown.pointer(0, PointerAction::Down, 0, x, 10.0);
                shown.pointer(0, PointerAction::Up, 0, x, 10.0);
                if what == "frames" {
                    shown.frame(16.0);
                }
            }
        }
        println!("{:20} {:8.2} ms", what, ms(start) / rounds as f64);
        return;
    }
    let count = first.map_or(STEPS.len(), |arg| arg.parse().expect("a number"));
    for (name, at) in STEPS.into_iter().take(count) {
        let (x, y) = (10.0 + 20.0 * at as f32, 10.0);
        let (x, y) = if at < 20 { (x, y) } else { (10.0, 130.0) };
        shown.pointer(0, PointerAction::Down, 0, x, y);
        let start = Instant::now();
        shown.pointer(0, PointerAction::Up, 0, x, y);
        let turn = ms(start);
        let start = Instant::now();
        shown.frame(16.0);
        let frame = ms(start);
        println!(
            "{name:20} {turn:8.2} ms {frame:8.2} ms {}",
            shown.rt.removed()
        );
    }
}
