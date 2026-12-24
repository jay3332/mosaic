//! Decoding to a smaller size, and the limits.

use mosaic_image::{Animation, Error, Options, Pixels, decode, probe, resample};

/// The still pictures of the test data that can be decoded.
fn files() -> Vec<(String, Vec<u8>)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    let cases = std::fs::read_to_string(format!("{dir}/cases.txt")).unwrap();
    let names = cases.lines().filter_map(|line| line.split_whitespace().next());
    let mut files: Vec<_> = names.map(|n| (n.to_owned(), std::fs::read(format!("{dir}/{n}")).unwrap())).collect();
    files.retain(|(_, bytes)| probe(bytes).is_some());
    files
}

fn options(target: (u32, u32)) -> Options {
    Options { target: Some(target), ..Options::default() }
}

fn difference(a: &Pixels, b: &Pixels) -> (u8, f64) {
    let differences = a.data.iter().zip(&b.data).map(|(a, b)| a.abs_diff(*b));
    let sum: u64 = differences.clone().map(u64::from).sum();
    (differences.max().unwrap_or(0), sum as f64 / a.data.len() as f64)
}

#[test]
fn a_target_gives_the_same_as_resampling() {
    for (name, bytes) in files() {
        let full = decode(&bytes, Options::default()).unwrap();
        let (w, h) = (full.width, full.height);
        for (tw, th) in [(w / 2, h / 2), (w / 3, h / 2), (w - 1, h), (w, h / 5), (1, 1), (w * 2, h / 2), (w / 8, h / 8)] {
            let small = decode(&bytes, options((tw, th))).unwrap();
            let size = (tw.clamp(1, w), th.clamp(1, h));
            assert_eq!((small.width, small.height), size, "{name}");
            assert_eq!(small.data.len(), (size.0 * size.1 * 4) as usize, "{name}");
            let wanted = resample(&full, size.0, size.1).unwrap();
            let (max, average) = difference(&small, &wanted);
            // From a JPEG, only what matters at the smaller size is decoded, and that is not computed in linear light.
            // For the others, only the order of steps differs a little if the picture is turned.
            let allowed = match (name.ends_with(".jpg"), tw * 4 <= w || th * 4 <= h) {
                (true, true) => (48, 14.0),
                (true, false) => (32, 4.0),
                _ => (2, 0.5),
            };
            assert!(max <= allowed.0 && average <= allowed.1, "{name} at {tw}x{th}: {max} {average}");
        }
    }
}

#[test]
fn a_target_of_zero_counts_as_one() {
    let (_, bytes) = &files()[0];
    let small = decode(bytes, options((0, 0))).unwrap();
    assert_eq!((small.width, small.height), (1, 1));
}

#[test]
fn animations_can_be_small() {
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        if info.frames < 2 {
            continue;
        }
        let target = (info.width.div_ceil(2), info.height.div_ceil(2));
        let full: Vec<_> = Animation::new(&bytes, Options::default()).unwrap().map(Result::unwrap).collect();
        let small: Vec<_> = Animation::new(&bytes, options(target)).unwrap().map(Result::unwrap).collect();
        assert_eq!(full.len(), small.len(), "{name}");
        for (full, small) in full.iter().zip(&small) {
            assert_eq!(full.duration_ms, small.duration_ms, "{name}");
            let wanted = resample(&full.pixels, target.0, target.1).unwrap();
            assert!(difference(&small.pixels, &wanted).0 <= 2, "{name}");
        }
    }
}

#[test]
fn large_pictures_are_refused_before_decoding() {
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        let pixels = u64::from(info.width) * u64::from(info.height);
        let limited = |max_pixels| decode(&bytes, Options { max_pixels, target: Some((1, 1)), frame: 0 });
        assert!(limited(pixels).is_ok(), "{name}");
        assert_eq!(limited(pixels - 1), Err(Error::TooLarge), "{name}");
    }
}

#[test]
fn a_file_that_ends_early_is_an_error_or_decodes_partly() {
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        for end in (0..bytes.len()).step_by(bytes.len() / 40 + 1) {
            // Nothing to check but that it comes back with something sensible.
            if let Ok(pixels) = decode(&bytes[..end], Options::default()) {
                // The orientation can be at the end of the file.
                let sizes = [(info.width, info.height), (info.height, info.width)];
                assert!(sizes.contains(&(pixels.width, pixels.height)), "{name} up to {end}");
            }
        }
        assert!(decode(&bytes[..12], Options::default()).is_err(), "{name}");
    }
}
