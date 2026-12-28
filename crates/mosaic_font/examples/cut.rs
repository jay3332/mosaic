//! Makes a font smaller, and says how small it is and how long that took.
//!
//! ```sh
//! cargo run --release -p mosaic_font --example cut -- Inter.ttf "All these letters" small.ttf small.woff2
//! ```
//!
//! With `-` for the letters, all of them stay.

use std::path::Path;
use std::time::Instant;

use mosaic_font::{Keep, Letters, read_data, smaller, to_woff2};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, letters, to @ ..] = &args[..] else {
        eprintln!("cut <font> <letters> [<file>.ttf] [<file>.woff2]");
        std::process::exit(2);
    };
    let place = Path::new(from);
    let data = std::fs::read(place).expect("a file");
    let start = Instant::now();
    let (data, faces) = read_data(place, data).unwrap_or_else(|problem| panic!("{problem}"));
    let face = &faces[0];
    println!(
        "{}, weights {:?}, {} bytes, read in {:?}",
        face.families[0],
        face.weight,
        data.len(),
        start.elapsed()
    );
    let start = Instant::now();
    let letters: Option<Letters> = (letters != "-").then(|| letters.chars().collect());
    let keep = Keep {
        letters: letters.as_ref(),
        hints: false,
    };
    let small = smaller(&data, keep).unwrap_or_else(|| data.to_vec());
    println!("{} bytes in {:?}", small.len(), start.elapsed());
    let start = Instant::now();
    let packed = to_woff2(&small).expect("it was just made");
    println!("{} bytes as WOFF2 in {:?}", packed.len(), start.elapsed());
    for to in to {
        let data = if to.ends_with(".woff2") {
            &packed
        } else {
            &small
        };
        std::fs::write(to, data).expect("a place to write");
    }
}
