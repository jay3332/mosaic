//! How long pictures of a scene take on the processor and on a graphics card, with everything until the program has the pixels.
//!
//!     cargo run --release -p mosaic_space --features gpu --example speed

use std::time::{Duration, Instant};

use mosaic_abi::{NodeKind, PropId, Shot, Space as _};
use mosaic_space::Space;

fn main() {
    for [width, height] in [[960, 600], [1920, 1080]] {
        for (name, mut space) in [
            ("processor", Space::beside()),
            ("card", Space::beside_with_card()),
        ] {
            let scene = space.add(NodeKind::SceneView);
            space.describe(scene, &[(PropId::Distance, &[12.0])]);
            let things: Vec<u32> = (0..100)
                .map(|i| {
                    let thing = space.add(NodeKind::Mesh);
                    let at = [(i % 10) as f32 - 4.5, (i / 10) as f32 - 4.5, 0.0];
                    space.describe(thing, &[(PropId::Shape, &[1.0, 0.4]), (PropId::At, &at)]);
                    thing
                })
                .collect();
            space.arrange(scene, &things);
            let shot = Shot {
                width,
                height,
                room: [0, 0, width, height],
                scale: 1.0,
            };
            // Something moves for two seconds, as often as pictures come.
            let (begun, mut times, mut turn) = (Instant::now(), Vec::new(), 0.0);
            while begun.elapsed() < Duration::from_secs(2) {
                turn += 1.0;
                space.describe(things[0], &[(PropId::Turn, &[turn])]);
                let asked = Instant::now();
                space.ask(scene, &shot, false);
                let mut is_there = false;
                while !is_there {
                    space.finished(&mut |_, _, _| is_there = true);
                    std::thread::sleep(Duration::from_micros(200));
                }
                times.push(asked.elapsed());
            }
            // The last ones, when a card is open.
            let last = &mut times[..];
            let from = last.len() * 3 / 4;
            let last = &mut last[from..];
            last.sort();
            println!(
                "{width}x{height} {name}: {:.1} ms",
                last[last.len() / 2].as_secs_f64() * 1000.0
            );
        }
    }
}
