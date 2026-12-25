//! Files that are damaged, or that somebody has made to do harm. `FILES=1000000 SEED=5` tries more and others.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{Random, fonts, only, seen};
use mosaic_font::{FontFile, Keep, Letters, read_data, smaller, to_woff2};
use mosaic_text::TextStyle;

/// Where something has panicked, and how often. A tool that people install ends then, and nobody can catch it.
static PANICS: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());

fn damage(data: &[u8], random: &mut Random) -> Vec<u8> {
    let mut data = data.to_vec();
    for _ in 0..=random.below(12) {
        // The list of the tables and the start of each matter most.
        let tables = usize::from(data[5]) + usize::from(data[13]);
        let at = match random.below(4) {
            0 => random.below(12 + 16 * tables),
            1 | 2 => {
                let record = 12 + 16 * random.below(tables.max(1));
                let start = data.get(record + 8..record + 12);
                let start = start.map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()));
                start as usize + random.below(64)
            }
            _ => random.below(data.len()),
        };
        let at = at % data.len();
        data[at] = match random.below(4) {
            0 => 0,
            1 => 0xFF,
            2 => data[at].wrapping_add(1),
            _ => random.below(256) as u8,
        };
    }
    if random.below(8) == 0 {
        data.truncate(random.below(data.len()));
    }
    data
}

/// Everything that tools do with a font. Gives whether it can be used.
fn use_it(data: Vec<u8>, letters: &Letters, packs: bool) -> bool {
    let Ok((data, faces)) = read_data(Path::new("fonts/strange.ttf"), data) else {
        return false;
    };
    let file = FontFile::of_data("strange.ttf", data, faces);
    for face in &file.faces {
        let Ok(plain) = file.plain(face) else {
            continue;
        };
        _ = Letters::of_font(&plain);
        let keep = Keep {
            letters: Some(letters),
            hints: packs,
        };
        let small = smaller(&plain, keep);
        if let Some(small) = &small {
            // The program reads it later.
            let text: String = letters.iter().step_by(7).collect();
            seen(&mut only(small), &text, TextStyle::default());
        }
        if packs && let Some(packed) = to_woff2(small.as_ref().unwrap_or(&plain)) {
            read_data(Path::new("again.woff2"), packed).expect("what was packed is right");
        }
    }
    true
}

#[test]
fn nothing_breaks() {
    let files = std::env::var("FILES").ok();
    let files = files.map_or(10_000, |n| n.parse().unwrap());
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(ToString::to_string);
        let place = place.unwrap_or_default();
        // Numbers that run over only stop programs that look for it, and no finished one does. Ours never do.
        let text = info.payload_as_str().unwrap_or_default();
        if !text.contains("with overflow") || !place.contains("registry") {
            let place = format!("{place} {text}");
            *PANICS.lock().unwrap().entry(place).or_default() += 1;
        }
        if std::env::var("RUST_BACKTRACE").is_ok() {
            before(info);
        }
    }));
    let small = fonts();
    let small: Vec<_> = small
        .iter()
        .filter(|(_, data)| data.len() < 100_000)
        .collect();
    let mut random = Random(std::env::var("SEED").map_or(77, |seed| seed.parse().unwrap()));
    let (mut used, mut slowest) = (0, (Duration::ZERO, 0));
    for n in 0..files {
        // Most of what can go wrong is in small ones too, and faster.
        let data = loop {
            let (_, data) = small[random.below(small.len())];
            if data.len() < 25_000 || random.below(16) == 0 {
                break data;
            }
        };
        // Letters of every script that is there.
        let mut letters: Letters = (' '..='~').collect();
        letters.add_all('\u{5D0}'..='\u{650}');
        letters.add_all('\u{905}'..='\u{94D}');
        letters.extend(['\u{FB01}', '「', '。', '😀', '\u{1F1E9}']);
        let start = Instant::now();
        used += usize::from(use_it(damage(data, &mut random), &letters, n % 32 == 0));
        slowest = slowest.max((start.elapsed(), n));
    }
    println!("{used} of {files} can be used, the slowest took {slowest:?}");
    // From here on, the usual hook says what is wrong.
    drop(std::panic::take_hook());
    let panics = PANICS.lock().unwrap().clone();
    assert!(panics.is_empty(), "{panics:#?}");
    assert!(used > files / 8);
    // Nobody waits for minutes, also not on a slow computer.
    assert!(slowest.0 < Duration::from_secs(20), "{slowest:?}");
}
