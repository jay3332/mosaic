//! How fast library functions are: `cargo test --release -p mosaic_interp --lib speed -- --ignored --nocapture`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use mosaic_ir::const_intrinsics::JsonNames;

use super::json::{Types, track};
use super::*;
use crate::json::{decode, encode};

/// The least time of a call among many, in ns.
fn time(mut f: impl FnMut()) -> f64 {
    let end = Instant::now() + Duration::from_millis(200);
    let mut best = f64::INFINITY;
    while Instant::now() < end {
        let start = Instant::now();
        f();
        best = best.min(start.elapsed().as_secs_f64() * 1e9);
    }
    best
}

#[test]
#[ignore = "measures"]
fn speed() {
    let mut types = Types::new();
    let titles = ["Nude", "Videotape", "Jigsaw \"Falling\"", "Übung 1"];
    let items =
        (0..10_000).map(|i| track(titles[i % 4], i as f64 / 10.0, Value::Int(i as i64 % 5)));
    let album = Value::structure(["In Rainbows".into(), Value::list(items.collect())]);
    let ty = types.ty("Album");
    let text = types.write("Album", &album, false);
    let size = text.len() as f64;
    let writing = time(|| {
        drop(black_box(
            types.cx(|cx| encode(cx, ty, &album, false, JsonNames::Same)),
        ))
    });
    let reading = time(|| {
        drop(black_box(
            types.cx(|cx| decode(cx, ty, &text, JsonNames::Same)),
        ))
    });
    println!(
        "json.encode {:.0} MB/s, json.decode {:.0} MB/s",
        size / writing * 1e3,
        size / reading * 1e3
    );

    let numbers = ints(&(0..100_000).collect::<Vec<_>>());
    let words = "The quick brown fox jumps over the lazy dog. ".repeat(1000);
    let accents = "Zwölf Boxkämpfer jagen Viktor quer über den Sylter Deich. ".repeat(1000);
    let (ascii, other) = (words.len() as f64, accents.len() as f64);
    let [words, accents] = [words, accents].map(Value::from);
    let cases: Vec<(&str, &str, Vec<Value>, f64)> = vec![
        ("set.from", "[i>{i", vec![numbers], 1e5),
        ("string.count", "s>i", vec![words.clone()], ascii),
        ("string.count", "s>i", vec![accents.clone()], other),
        ("string.upper", "s>s", vec![accents.clone()], other),
        ("string.graphemes", "s>[s", vec![accents], other),
        (
            "string.split",
            "s,s>[s",
            vec![words.clone(), " ".into()],
            ascii,
        ),
        (
            "string.index_of",
            "s,s,i>?i",
            vec![words, "cat".into(), Value::Int(0)],
            ascii,
        ),
    ];
    for (name, signature, args, count) in cases {
        let mut builder = Builder::new();
        let func = declare(&mut builder, name, signature);
        let mut library = Library::new(builder.finish());
        let best = time(|| drop(black_box(library.call(func, &mut args.clone()))));
        println!("{name} {:.2} ns for each item or byte", best / count);
    }
}
