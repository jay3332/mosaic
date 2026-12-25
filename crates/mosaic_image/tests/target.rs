//! Decoding to a smaller size, and the limits.

use mosaic_image::{Animation, Error, Format, Options, Pixels, decode, probe, resample};

/// The test data that can be decoded, without drawings.
fn files() -> Vec<(String, Vec<u8>)> {
    let mut files = all_files();
    files.retain(|(name, _)| !name.ends_with(".svg"));
    files
}

fn all_files() -> Vec<(String, Vec<u8>)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    let cases = std::fs::read_to_string(format!("{dir}/cases.txt")).unwrap();
    let names = cases
        .lines()
        .filter_map(|line| line.split_whitespace().next());
    let mut files: Vec<_> = names
        .map(|n| (n.to_owned(), std::fs::read(format!("{dir}/{n}")).unwrap()))
        .collect();
    files.retain(|(_, bytes)| probe(bytes).is_some());
    files
}

fn options(target: (u32, u32)) -> Options {
    Options {
        target: Some(target),
        ..Options::default()
    }
}

fn difference(a: &Pixels, b: &Pixels) -> (u8, f64) {
    let differences = a.data.iter().zip(&b.data).map(|(a, b)| a.abs_diff(*b));
    let sum: u64 = differences.clone().map(u64::from).sum();
    (
        differences.max().unwrap_or(0),
        sum as f64 / a.data.len() as f64,
    )
}

#[test]
fn a_target_gives_the_same_as_resampling() {
    for (name, bytes) in files() {
        let full = decode(&bytes, Options::default()).unwrap();
        let (w, h) = (full.width, full.height);
        for (tw, th) in [
            (w / 2, h / 2),
            (w / 3, h / 2),
            (w - 1, h),
            (w, h / 5),
            (1, 1),
            (w * 2, h / 2),
            (w / 8, h / 8),
        ] {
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
            assert!(
                max <= allowed.0 && average <= allowed.1,
                "{name} at {tw}x{th}: {max} {average}"
            );
        }
    }
}

#[test]
fn drawings_get_any_size() {
    let mut files = all_files();
    files.retain(|(name, _)| name.ends_with(".svg"));
    for (name, bytes) in files {
        let info = probe(&bytes).unwrap();
        assert_eq!(info.format, Format::Svg);
        let own = decode(&bytes, Options::default()).unwrap();
        for scale in [1, 3, 8] {
            let (w, h) = (info.width * scale, info.height * scale);
            let large = decode(&bytes, options((w, h))).unwrap();
            assert_eq!((large.width, large.height), (w, h), "{name}");
            // The average of the large one has the same shapes in the same places.
            let (max, average) =
                difference(&resample(&large, info.width, info.height).unwrap(), &own);
            assert!(
                max <= 170 && average <= 3.0,
                "{name} times {scale}: {max} {average}"
            );
        }
        let limited = |max_pixels, w, h| {
            decode(
                &bytes,
                Options {
                    max_pixels,
                    target: Some((w, h)),
                    frame: 0,
                    ..Options::default()
                },
            )
            .map(|p| (p.width, p.height))
        };
        assert_eq!(limited(200, 20, 10), Ok((20, 10)), "{name}");
        assert_eq!(limited(200, 201, 1), Err(Error::TooLarge), "{name}");
    }
}

#[test]
fn a_target_of_zero_counts_as_one() {
    for (name, bytes) in all_files() {
        let small = decode(&bytes, options((0, 0))).unwrap();
        assert_eq!((small.width, small.height), (1, 1), "{name}");
    }
}

#[test]
fn animations_can_be_small() {
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        if info.frames < 2 {
            continue;
        }
        let full: Vec<_> = Animation::new(&bytes, Options::default())
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for by in [2, 3, 7] {
            let target = (info.width.div_ceil(by), info.height.div_ceil(by));
            let small: Vec<_> = Animation::new(&bytes, options(target))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert_eq!(full.len(), small.len(), "{name}");
            for (full, small) in full.iter().zip(&small) {
                assert_eq!(full.duration_ms, small.duration_ms, "{name}");
                let wanted = resample(&full.pixels, target.0, target.1).unwrap();
                assert_eq!(difference(&small.pixels, &wanted).0, 0, "{name}");
            }
        }
    }
}

#[test]
fn large_pictures_are_refused_before_decoding() {
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        let pixels = u64::from(info.width) * u64::from(info.height);
        let limited = |max_pixels| {
            decode(
                &bytes,
                Options {
                    max_pixels,
                    target: Some((1, 1)),
                    frame: 0,
                    ..Options::default()
                },
            )
        };
        assert!(limited(pixels).is_ok(), "{name}");
        assert_eq!(limited(pixels - 1), Err(Error::TooLarge), "{name}");
    }
}

#[test]
fn a_file_that_ends_early_is_an_error_or_decodes_partly() {
    for (name, bytes) in all_files() {
        let info = probe(&bytes).unwrap();
        for end in (0..bytes.len()).step_by(bytes.len() / 40 + 1) {
            // Nothing to check but that it comes back with something sensible.
            if let Ok(pixels) = decode(&bytes[..end], Options::default()) {
                // The orientation can be at the end of the file.
                let sizes = [(info.width, info.height), (info.height, info.width)];
                assert!(
                    sizes.contains(&(pixels.width, pixels.height)),
                    "{name} up to {end}"
                );
            }
        }
        assert!(decode(&bytes[..12], Options::default()).is_err(), "{name}");
    }
}

#[cfg(feature = "jpeg")]
#[test]
fn an_orientation_between_scans_does_not_count() {
    let read =
        |name| std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let turned = read("jpeg-turned-6.jpg");
    let start = turned.windows(6).position(|w| w == b"Exif\0\0").unwrap() - 4;
    let len = usize::from(u16::from_be_bytes([turned[start + 2], turned[start + 3]]));
    let segment = &turned[start..start + 2 + len];

    let progressive = read("jpeg-420p-43x37.jpg");
    let wanted = decode(&progressive, Options::default()).unwrap();
    let scans: Vec<_> = (0..progressive.len())
        .filter(|&i| progressive[i..].starts_with(b"\xff\xda"))
        .collect();
    for (at, size) in [(scans[0], (37, 43)), (scans[1], (43, 37))] {
        let mut bytes = progressive.clone();
        bytes.splice(at..at, segment.iter().copied());
        let info = probe(&bytes).unwrap();
        assert_eq!((info.width, info.height), size);
        let pixels = decode(&bytes, Options::default()).unwrap();
        assert_eq!((pixels.width, pixels.height), size);
        assert_eq!(pixels == wanted, size == (43, 37));
    }
}

#[test]
fn raw_numbers() {
    let raw = Options {
        raw: true,
        target: Some((1, 1)),
        ..Options::default()
    };
    let (mut same, mut turned, mut converted) = (0, 0, 0);
    for (name, bytes) in files() {
        let info = probe(&bytes).unwrap();
        if info.frames > 1 {
            continue;
        }
        let Ok(shown) = decode(&bytes, Options::default()) else {
            continue;
        };
        let raw = decode(&bytes, raw).unwrap();
        // Turned or not, it has as many pixels.
        assert_eq!(raw.data.len(), shown.data.len(), "{name}");
        if info.orientation != mosaic_image::Orientation::Normal {
            turned += 1;
            continue;
        }
        let pixels = raw.data.chunks(4).flat_map(|p| {
            let k = |v: u8| ((u32::from(v) * u32::from(p[3]) + 127) / 255) as u8;
            [k(p[0]), k(p[1]), k(p[2]), p[3]]
        });
        if ["p3", "adobe", "cicp"].iter().any(|n| name.contains(n)) {
            converted += 1;
            assert!(pixels.ne(shown.data), "{name}");
        } else {
            same += 1;
            assert!(pixels.eq(shown.data), "{name}");
        }
    }
    assert!(
        same > 40 && turned > 0 && converted > 3,
        "{same} {turned} {converted}"
    );
}
