//! Decodes files made by other programs and compares with what those programs decode.
//!
//! `tests/data/generate.py` makes the files. Set `MOSAIC_IMAGE_CORPUS` to the folder of a larger set to test that too.

use std::path::{Path, PathBuf};

use mosaic_image::{Animation, Format, Options, Pixels, decode, probe};

struct Case {
    name: String,
    file: Vec<u8>,
    /// Premultiplied, with the frames of an animation below each other.
    expected: Pixels,
    largest: u8,
    average: f64,
    durations: Vec<u32>,
}

fn enabled(format: Format) -> bool {
    match format {
        Format::Png => cfg!(feature = "png"),
        Format::Jpeg => cfg!(feature = "jpeg"),
        Format::WebP => cfg!(feature = "webp"),
        Format::Gif => cfg!(feature = "gif"),
        Format::Svg => cfg!(feature = "svg"),
    }
}

fn folders() -> Vec<PathBuf> {
    let mut folders = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")];
    folders.extend(std::env::var_os("MOSAIC_IMAGE_CORPUS").map(PathBuf::from));
    folders
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    // The expected pictures are PNG files.
    if !cfg!(feature = "png") {
        return cases;
    }
    for folder in folders() {
        let list = std::fs::read_to_string(folder.join("cases.txt")).expect("cases.txt");
        for line in list.lines() {
            let mut fields = line.split(' ');
            let name = fields.next().expect("a name").to_owned();
            let expected = std::fs::read(folder.join(fields.next().expect("a picture")))
                .expect("expected picture");
            let file = std::fs::read(folder.join(&name)).expect("file");
            if !enabled(Format::detect(&file).expect("a known format")) {
                continue;
            }
            cases.push(Case {
                name,
                file,
                expected: decode(&expected, Options::default()).expect("expected picture"),
                largest: fields
                    .next()
                    .and_then(|v| v.parse().ok())
                    .expect("largest difference"),
                average: fields
                    .next()
                    .and_then(|v| v.parse().ok())
                    .expect("average difference"),
                durations: fields
                    .next()
                    .map(|list| {
                        list.split(',')
                            .map(|v| v.parse().expect("a duration"))
                            .collect()
                    })
                    .unwrap_or_default(),
            });
        }
    }
    assert!(!cases.is_empty());
    cases
}

/// Largest and average difference per channel.
fn difference(a: &[u8], b: &[u8]) -> (u8, f64) {
    assert_eq!(a.len(), b.len());
    let each = || a.iter().zip(b).map(|(a, b)| a.abs_diff(*b));
    (
        each().max().unwrap_or(0),
        each().map(f64::from).sum::<f64>() / a.len() as f64,
    )
}

#[test]
fn files_decode_like_elsewhere() {
    let mut failures = Vec::new();
    for case in cases() {
        let info = probe(&case.file).unwrap_or_else(|| panic!("{}: no header", case.name));
        assert_eq!(Some(info.format), Format::detect(&case.file));
        assert_eq!(
            info.frames as usize,
            case.durations.len().max(1),
            "{}: number of frames",
            case.name
        );
        assert_eq!(
            (info.width, info.height * info.frames),
            (case.expected.width, case.expected.height),
            "{}",
            case.name
        );
        let has_alpha = !case.expected.is_opaque();
        assert!(
            info.has_alpha || !has_alpha,
            "{}: transparency not announced",
            case.name
        );

        let frames: Vec<_> = match Animation::new(&case.file, Options::default()) {
            Ok(animation) => animation.collect(),
            Err(e) => {
                failures.push(format!("{}: {e}", case.name));
                continue;
            }
        };
        let mut all = Vec::new();
        for (i, frame) in frames.iter().enumerate() {
            match frame {
                Ok(frame) => {
                    assert_eq!(
                        (frame.pixels.width, frame.pixels.height),
                        (info.width, info.height),
                        "{}",
                        case.name
                    );
                    if let Some(duration) = case.durations.get(i) {
                        assert_eq!(
                            frame.duration_ms, *duration,
                            "{}: duration of frame {i}",
                            case.name
                        );
                    }
                    all.extend_from_slice(&frame.pixels.data);
                }
                Err(e) => failures.push(format!("{}: {e}", case.name)),
            }
        }
        if all.len() != case.expected.data.len() {
            failures.push(format!("{}: {} frames", case.name, frames.len()));
            continue;
        }
        let (largest, average) = difference(&all, &case.expected.data);
        if std::env::var_os("MOSAIC_IMAGE_VERBOSE").is_some() {
            println!("{}: {largest} {average:.4}", case.name);
        }
        if largest > case.largest || average > case.average {
            failures.push(format!(
                "{}: differs by up to {largest}, {average:.3} on average",
                case.name
            ));
        }
        // A frame alone is the same as in a row.
        for (i, frame) in frames.iter().enumerate() {
            let alone = decode(
                &case.file,
                Options {
                    frame: i as u32,
                    ..Options::default()
                },
            );
            assert!(
                alone.as_ref() == frame.as_ref().map(|f| &f.pixels),
                "{}: frame {i}",
                case.name
            );
        }
        let too_far = Options {
            frame: info.frames,
            ..Options::default()
        };
        assert!(decode(&case.file, too_far).is_err(), "{}", case.name);
    }
    assert!(
        failures.is_empty(),
        "{} files:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
