//! Files that nothing damaged, but that somebody made with care: small ones that ask for much, and unusual ones that browsers show.

#![cfg(all(feature = "png", feature = "jpeg", feature = "gif", feature = "webp"))]

use std::time::{Duration, Instant};

use mosaic_image::{
    Animation, Error, Options, Orientation, Pixels, decode, decode_straight, encode_png, probe,
    resample,
};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn shown(bytes: &[u8]) -> Pixels {
    decode(bytes, Options::default()).unwrap()
}

fn small(bytes: &[u8], width: u32, height: u32) -> Pixels {
    let target = Some((width, height));
    decode(
        bytes,
        Options {
            target,
            ..Options::default()
        },
    )
    .unwrap()
}

fn pixel(pixels: &Pixels, x: u32, y: u32) -> [u8; 4] {
    pixels.data.as_chunks().0[(y * pixels.width + x) as usize]
}

/// Something that could take very long is done in a moment. The limit is for busy computers, and builds without optimization.
fn soon<T>(f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let result = f();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    result
}

// PNG ---------------------------------------------------------------------------------------------------------------------

type Chunk<'a> = (&'a [u8; 4], &'a [u8]);

fn png(chunks: &[Chunk<'_>]) -> Vec<u8> {
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in chunks {
        file.extend((data.len() as u32).to_be_bytes());
        file.extend(*name);
        file.extend(*data);
        file.extend([0; 4]);
    }
    file
}

fn ihdr(width: u32, height: u32, depth: u8, color: u8) -> Vec<u8> {
    let mut data = width.to_be_bytes().to_vec();
    data.extend(height.to_be_bytes());
    data.extend([depth, color, 0, 0, 0]);
    data
}

fn fctl(number: u8, [x, y, width, height]: [u8; 4]) -> Vec<u8> {
    let mut data = vec![0, 0, 0, number];
    data.extend([0, 0, 0, width, 0, 0, 0, height, 0, 0, 0, x, 0, 0, 0, y]);
    data.extend([0, 10, 0, 100, 0, 0]);
    data
}

/// A block without compression, for less than 64 kB.
fn block(data: &[u8], is_last: bool) -> Vec<u8> {
    let len = data.len() as u16;
    let mut block = vec![u8::from(is_last)];
    block.extend(len.to_le_bytes());
    block.extend((!len).to_le_bytes());
    block.extend(data);
    block
}

fn zlib(data: &[u8]) -> Vec<u8> {
    [vec![0x78, 0x01], block(data, true)].concat()
}

const ANIMATED: Chunk<'_> = (b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]);

#[test]
fn empty_blocks_cost_nothing() {
    // "Not the last, fixed codes, the end" are 10 bits. Four of them are five bytes.
    let mut data = vec![0x78, 0x01];
    let four = (0..4).fold(0u64, |bits, i| bits | 2 << (10 * i));
    for _ in 0..800_000 {
        data.extend(&four.to_le_bytes()[..5]);
    }
    data.extend(block(&[0, 80], true));
    let file = png(&[
        (b"IHDR", &ihdr(1, 1, 8, 0)),
        (b"IDAT", &data),
        (b"IEND", &[]),
    ]);
    assert_eq!(soon(|| shown(&file)).data, [80, 80, 80, 255]);
}

#[test]
fn a_stream_without_an_end_is_enough() {
    let data = [vec![0x78, 0x01], block(&[0, 10, 20, 0, 30, 40], false)].concat();
    let parts = |height| {
        let header = ihdr(2, height, 8, 0);
        png(&[(b"IHDR", &header), (b"IDAT", &data), (b"IEND", &[])])
    };
    assert_eq!(pixel(&shown(&parts(2)), 1, 1), [40, 40, 40, 255]);
    assert!(decode(&parts(3), Options::default()).is_err());
}

#[test]
fn a_frame_is_not_larger_than_the_picture() {
    let header = ihdr(1, 1, 8, 0);
    let frame = |size| {
        let control = fctl(0, [0, 0, size, size]);
        let data = zlib(&[0; 20]);
        let file = png(&[
            (b"IHDR", &header),
            ANIMATED,
            (b"fcTL", &control),
            (b"IDAT", &data),
            (b"IEND", &[]),
        ]);
        decode(&file, Options::default())
    };
    assert!(frame(1).is_ok());
    assert_eq!(frame(4), Err(OUTSIDE));

    // WebP, where the frame says its size, and the picture in it, too.
    let still = file("webp-lossless-0-39x34.webp");
    let frame = |[width, height]: [u8; 2], [w, h]: [u8; 2]| {
        let head = [2, 0, 0, 0, width - 1, 0, 0, height - 1, 0, 0];
        let mut data = [0; 16];
        (data[6], data[9]) = (w - 1, h - 1);
        let data = [data.as_slice(), &chunks(&still).concat()].concat();
        let chunk = |name: &[u8; 4], data: &[u8]| {
            let len = (data.len() as u32).to_le_bytes();
            [name.as_slice(), &len, data].concat()
        };
        let file = webp(&[chunk(b"VP8X", &head), chunk(b"ANMF", &data)]);
        assert_eq!(probe(&file).unwrap().width, u32::from(width));
        decode(&file, Options::default())
    };
    assert_eq!(frame([39, 34], [39, 34]).unwrap(), shown(&still));
    for (canvas, part) in [([38, 34], [39, 34]), ([9, 9], [9, 9])] {
        assert_eq!(frame(canvas, part), Err(OUTSIDE));
    }

    // The canvas of a GIF grows with its first picture, and the limit is for that size.
    let data = codes(&[0]);
    let file = gif((1, 1), &[part(0, [0, 0, 60_000, 60_000], &data)]);
    assert_eq!(probe(&file).unwrap().width, 60_000);
    assert_eq!(decode(&file, Options::default()), Err(Error::TooLarge));
    assert_eq!(
        decode_straight(&file, Some(9), 1 << 26),
        Err(Error::TooLarge)
    );
}

const OUTSIDE: Error = Error::Corrupt("a frame lies outside the picture");

#[test]
fn a_palette_may_follow_the_first_frame_header() {
    let header = ihdr(1, 1, 8, 3);
    let control = fctl(0, [0, 0, 1, 1]);
    let pixels = zlib(&[0, 1]);
    let file = png(&[
        (b"IHDR", &header),
        ANIMATED,
        (b"fcTL", &control),
        (b"PLTE", &[255, 0, 0, 0, 200, 0]),
        (b"IDAT", &pixels),
        (b"IEND", &[]),
    ]);
    assert_eq!(probe(&file).unwrap().frames, 1);
    assert_eq!(shown(&file).data, [0, 200, 0, 255]);
}

#[test]
fn a_frame_can_leave_a_part_empty() {
    let header = ihdr(3, 1, 8, 0);
    let (first, second) = (zlib(&[0, 1, 2, 3]), [vec![0; 4], zlib(&[0, 9])].concat());
    let control = fctl(0, [1, 0, 1, 1]);
    // The first picture isn't a frame.
    let file = png(&[
        (b"IHDR", &header),
        ANIMATED,
        (b"IDAT", &first),
        (b"fcTL", &control),
        (b"fdAT", &second),
        (b"IEND", &[]),
    ]);
    let info = probe(&file).unwrap();
    assert!(info.has_alpha && info.frames == 1);
    assert_eq!(shown(&file).data, [0, 0, 0, 0, 9, 9, 9, 255, 0, 0, 0, 0]);
}

#[test]
fn an_orientation_behind_the_pixels_does_not_count() {
    let header = ihdr(2, 1, 8, 0);
    let pixels = zlib(&[0, 1, 2]);
    let turned = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let size = |chunks: &[Chunk<'_>]| {
        let (file, info) = (png(chunks), probe(&png(chunks)).unwrap());
        let pixels = shown(&file);
        assert_eq!((pixels.width, pixels.height), (info.width, info.height));
        (info.width, info.height)
    };
    let (ihdr, idat, exif): (Chunk<'_>, Chunk<'_>, Chunk<'_>) =
        ((b"IHDR", &header), (b"IDAT", &pixels), (b"eXIf", turned));
    assert_eq!(size(&[ihdr, exif, idat, (b"IEND", &[])]), (1, 2));
    assert_eq!(size(&[ihdr, idat, exif, (b"IEND", &[])]), (2, 1));
}

#[test]
fn pictures_that_are_all_width_are_too_large() {
    let rows = |width| {
        let data = vec![0; 200_000];
        png(&[
            (b"IHDR", &ihdr(width, 1, 1, 0)),
            (b"IDAT", &data),
            (b"IEND", &[]),
        ])
    };
    assert_eq!(
        decode(&rows(1 << 26), Options::default()),
        Err(Error::TooLarge)
    );
    // Not because of the size.
    assert_ne!(
        decode(&rows(1 << 23), Options::default()),
        Err(Error::TooLarge)
    );
}

// GIF ---------------------------------------------------------------------------------------------------------------------

/// Red, green, blue and white.
const COLORS: [u8; 12] = [255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];

struct Part<'a> {
    dispose: u8,
    place: [u16; 4],
    code_size: u8,
    data: &'a [u8],
}

fn gif((width, height): (u16, u16), parts: &[Part<'_>]) -> Vec<u8> {
    let mut file = b"GIF89a".to_vec();
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    file.extend([0x81, 0, 0]);
    file.extend(COLORS);
    for part in parts {
        file.extend([0x21, 0xf9, 4, part.dispose << 2, 10, 0, 0, 0, 0x2c]);
        part.place.iter().for_each(|v| file.extend(v.to_le_bytes()));
        file.extend([0, part.code_size, part.data.len() as u8]);
        file.extend(part.data);
        file.push(0);
    }
    file.push(0x3b);
    file
}

/// Pixels of a few colors as codes of 3 bits, with "start again" before every pair, so that they stay that long.
fn codes(colors: &[u8]) -> Vec<u8> {
    let codes = colors.chunks(2).flat_map(|two| [&[4], two].concat());
    let bits = codes
        .chain([5])
        .enumerate()
        .fold(0u128, |bits, (i, code)| bits | u128::from(code) << (3 * i));
    bits.to_le_bytes()[..(colors.len().div_ceil(2) * 9 + 3).div_ceil(8)].to_vec()
}

fn part(dispose: u8, place: [u16; 4], data: &[u8]) -> Part<'_> {
    Part {
        dispose,
        place,
        code_size: 2,
        data,
    }
}

#[test]
fn the_fourth_way_to_remove_a_frame_brings_back_what_was_there() {
    let (red, green, blue) = (codes(&[0; 4]), codes(&[1]), codes(&[2]));
    for (dispose, left) in [
        (1, [0, 255, 0, 255]),
        (3, [255, 0, 0, 255]),
        (4, [255, 0, 0, 255]),
        (5, [0, 255, 0, 255]),
    ] {
        let file = gif(
            (2, 2),
            &[
                part(0, [0, 0, 2, 2], &red),
                part(dispose, [0, 0, 1, 1], &green),
                part(0, [1, 1, 1, 1], &blue),
            ],
        );
        let last = Animation::new(&file, Options::default()).unwrap().last();
        let pixels = last.unwrap().unwrap().pixels;
        assert_eq!(pixel(&pixels, 0, 0), left, "{dispose}");
        assert_eq!(pixel(&pixels, 1, 1), [0, 0, 255, 255]);
        // What comes back may be nothing.
        assert_eq!(probe(&file).unwrap().has_alpha, dispose >= 2);
    }
}

#[test]
fn the_smallest_code_size_works() {
    // Stripes of the colors 0 and 1.
    let data = [0x12, 0xba, 0x78, 0x9a, 0xbc, 0x03];
    let file = gif(
        (6, 6),
        &[Part {
            dispose: 0,
            place: [0, 0, 6, 6],
            code_size: 1,
            data: &data,
        }],
    );
    let pixels = shown(&file);
    for (x, y) in (0..36).map(|i| (i % 6, i / 6)) {
        let wanted = if x % 2 == 0 {
            [255, 0, 0, 255]
        } else {
            [0, 255, 0, 255]
        };
        assert_eq!(pixel(&pixels, x, y), wanted, "{x} {y}");
    }
}

#[test]
fn only_what_is_inside_the_canvas_counts() {
    let (first, data) = (codes(&[0]), codes(&[1, 2, 3, 1]));
    let file = gif(
        (2, 1),
        &[
            part(0, [0, 0, 1, 1], &first),
            part(0, [1, 0, 65535, 65535], &data),
            part(0, [7, 7, 65535, 65535], &data),
        ],
    );
    let frames: Vec<_> = Animation::new(&file, Options::default())
        .unwrap()
        .map(|f| f.unwrap().pixels)
        .collect();
    assert_eq!(frames.len(), 3);
    assert_eq!(frames[2].data, [255, 0, 0, 255, 0, 255, 0, 255]);
}

#[test]
fn small_changes_on_a_large_canvas_are_quick() {
    let data = codes(&[1]);
    let frames: Vec<_> = (0..200)
        .map(|i| part(0, [i * 7, i * 5, 1, 1], &data))
        .collect();
    let file = gif((8192, 2048), &frames);
    let options = Options {
        target: Some((100, 75)),
        ..Options::default()
    };
    let last = soon(|| {
        Animation::new(&file, options)
            .unwrap()
            .map(Result::unwrap)
            .last()
    });
    let all = Animation::new(&file, Options::default()).unwrap();
    // The canvas after all frames, without playing them at full size.
    drop(all);
    let whole = decode(
        &file,
        Options {
            frame: 199,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(last.unwrap().pixels == resample(&whole, 100, 75).unwrap());
}

// JPEG --------------------------------------------------------------------------------------------------------------------

/// The segments before the pixels, each with its marker, and the rest from the first scan on.
fn segments(file: &[u8]) -> (Vec<Vec<u8>>, Vec<u8>) {
    let (mut at, mut all) = (2, Vec::new());
    while file[at + 1] != 0xda {
        let len = 2 + usize::from(u16::from_be_bytes([file[at + 2], file[at + 3]]));
        all.push(file[at..at + len].to_vec());
        at += len;
    }
    (all, file[at..].to_vec())
}

fn joined(segments: &[Vec<u8>], rest: &[u8]) -> Vec<u8> {
    [&[0xff, 0xd8], segments.concat().as_slice(), rest].concat()
}

#[test]
fn many_scans_that_say_nothing_are_refused() {
    let decode = |scans| soon(|| decode(&with_scans(scans), Options::default()));
    // Programs refine a picture once or twice. Each time takes as long as reading the picture, but only 28 bytes of the file.
    assert!(decode(3).is_ok());
    assert_eq!(decode(10), Err(Error::Corrupt("there are too many scans")));
}

/// A gray JPEG of 4 million pixels that are refined many times, always by nothing.
fn with_scans(count: usize) -> Vec<u8> {
    let (width, height) = (2048u16, 2048u16);
    let mut file = vec![0xff, 0xd8, 0xff, 0xdb, 0, 67, 0];
    file.extend([1; 64]);
    file.extend([0xff, 0xc2, 0, 11, 8]);
    file.extend(height.to_be_bytes());
    file.extend(width.to_be_bytes());
    file.extend([1, 1, 0x11, 0]);
    // One code for "nothing in the next 16,384 blocks and more".
    for class in [0x00, 0x10] {
        file.extend([
            0xff, 0xc4, 0, 20, class, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ]);
        file.push(if class == 0 { 0 } else { 0xe0 });
    }
    let blocks = usize::from(width) / 8 * usize::from(height) / 8;
    file.extend([0xff, 0xda, 0, 8, 1, 1, 0, 0, 0, 0x01]);
    file.extend(vec![0; blocks / 8 + 1]);
    for _ in 0..count {
        file.extend([0xff, 0xda, 0, 8, 1, 1, 0, 1, 63, 0x10]);
        file.extend([0; 16]);
    }
    file.extend([0xff, 0xd9]);
    file
}

#[test]
fn a_picture_of_a_video_has_no_tables() {
    let file = file("jpeg-420-43x37.jpg");
    let (mut parts, rest) = segments(&file);
    let count = parts.len();
    // This one has the standard tables, so nothing is lost without them.
    parts.retain(|part| part[1] != 0xc4);
    assert!(parts.len() < count);
    let without = joined(&parts, &rest);
    assert!(shown(&without) == shown(&file));
}

#[test]
fn components_can_have_the_same_name() {
    let file = file("jpeg-444-43x37.jpg");
    let (mut parts, mut rest) = segments(&file);
    let frame = parts.iter_mut().find(|part| part[1] == 0xc0).unwrap();
    for i in 0..3 {
        frame[10 + i * 3] = 0;
        rest[5 + i * 2] = 0;
    }
    assert!(shown(&joined(&parts, &rest)) == shown(&file));
}

#[test]
fn the_first_orientation_counts() {
    let exif = |name: &str| {
        let (parts, _) = segments(&file(name));
        parts
            .into_iter()
            .find(|part| part[4..].starts_with(b"Exif"))
            .unwrap()
    };
    let file = file("jpeg-turned-1.jpg");
    let (mut parts, rest) = segments(&file);
    parts.push(exif("jpeg-turned-6.jpg"));
    let both = joined(&parts, &rest);
    assert_eq!(probe(&both).unwrap().orientation, Orientation::Normal);
    assert!(shown(&both) == shown(&file));
}

#[test]
fn profiles() {
    let is_profile = |part: &Vec<u8>| part[4..].starts_with(b"ICC_PROFILE");
    let file_with = file("jpeg-adobe.jpg");
    let (parts, rest) = segments(&file_with);
    let profile = parts.iter().find(|part| is_profile(part)).unwrap().clone();
    let plain: Vec<_> = parts
        .iter()
        .filter(|part| !is_profile(part))
        .cloned()
        .collect();
    let plain_file = joined(&plain, &rest);
    assert!(shown(&plain_file) != shown(&file_with));
    // Parts are counted from 1.
    let mut wrong = parts.clone();
    wrong.iter_mut().find(|part| is_profile(part)).unwrap()[16] = 0;
    assert!(shown(&joined(&wrong, &rest)) == shown(&plain_file));
    // Gray pictures use the curves. Those of Adobe RGB make the middle darker than those of sRGB, and stay gray.
    let gray = file("jpeg-gray-43x37.jpg");
    let (mut parts, rest) = segments(&gray);
    parts.push(profile);
    let (before, after) = (shown(&gray), shown(&joined(&parts, &rest)));
    assert!(before != after);
    assert!(
        after
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[0].abs_diff(p[1]) <= 1 && p[1].abs_diff(p[2]) <= 1)
    );
}

#[test]
fn what_is_outside_of_a_jpeg_hardly_counts() {
    // Its size in the header is smaller than what is stored, as after cutting without decoding.
    let file = file("jpeg-444-43x37.jpg");
    let (mut parts, rest) = segments(&file);
    let frame = parts.iter_mut().find(|part| part[1] == 0xc0).unwrap();
    frame[5..9].copy_from_slice(&[0, 33, 0, 41]);
    let cut = joined(&parts, &rest);
    let wanted = resample(&shown(&cut), 2, 2).unwrap();
    let small = small(&cut, 2, 2);
    let difference = wanted
        .data
        .iter()
        .zip(&small.data)
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    // The same as without a cut edge, where only the way of making it smaller differs. If all of the last block counted, it
    // would be 40.
    assert!(difference.unwrap() <= 16, "{difference:?}");
}

// WebP --------------------------------------------------------------------------------------------------------------------

/// The chunks of a file, whole.
fn chunks(file: &[u8]) -> Vec<Vec<u8>> {
    let (mut at, mut all) = (12, Vec::new());
    while at < file.len() {
        let len = u32::from_le_bytes(*file[at + 4..].first_chunk().unwrap()) as usize;
        let end = (at + 8 + len.next_multiple_of(2)).min(file.len());
        all.push(file[at..end].to_vec());
        at = end;
    }
    all
}

fn webp(chunks: &[Vec<u8>]) -> Vec<u8> {
    let body = chunks.concat();
    let len = (body.len() as u32 + 4).to_le_bytes();
    [b"RIFF", len.as_slice(), b"WEBP", &body].concat()
}

fn without_flag(chunks: &[Vec<u8>], flag: u8) -> Vec<Vec<u8>> {
    let mut chunks = chunks.to_vec();
    assert!(chunks[0].starts_with(b"VP8X") && chunks[0][8] & flag != 0);
    chunks[0][8] &= !flag;
    chunks
}

#[test]
fn only_what_the_header_announces_counts() {
    let raw = |file: &[u8]| {
        let raw = true;
        decode(
            file,
            Options {
                raw,
                ..Options::default()
            },
        )
        .unwrap()
    };
    let with_profile = file("webp-p3.webp");
    let parts = chunks(&with_profile);
    assert!(webp(&parts) == with_profile);
    assert!(shown(&with_profile) != raw(&with_profile));
    assert!(shown(&webp(&without_flag(&parts, 0x20))) == raw(&with_profile));

    let with_alpha = file("webp-alpha-0-39x34.webp");
    let parts = chunks(&with_alpha);
    assert!(!shown(&with_alpha).is_opaque());
    let without = webp(&without_flag(&parts, 0x10));
    assert!(shown(&without).is_opaque() && !probe(&without).unwrap().has_alpha);
}

#[test]
fn segments_can_come_without_data() {
    // Made at random. The numbers are what libwebp gives.
    let pixels = shown(&file("segments-without-data.webp"));
    let [first, middle, last] = [(0, 0), (3, 2), (5, 4)].map(|(x, y)| pixel(&pixels, x, y));
    assert_eq!(
        (first, middle, last),
        (
            [153, 153, 153, 255],
            [150, 150, 150, 255],
            [142, 142, 142, 255]
        )
    );
}

#[test]
fn what_is_behind_the_end_does_not_count() {
    let with_profile = file("webp-p3.webp");
    let (profile, rest): (Vec<_>, Vec<_>) = chunks(&with_profile)
        .into_iter()
        .partition(|chunk| chunk.starts_with(b"ICCP"));
    let file = [webp(&rest), profile.concat()].concat();
    let raw = Options {
        raw: true,
        ..Options::default()
    };
    assert!(shown(&file) == decode(&with_profile, raw).unwrap());
}

#[test]
fn a_lossless_picture_can_say_that_it_has_no_transparency() {
    let mut file = file("webp-turned.webp");
    let before = shown(&file);
    assert!(!before.is_opaque());
    let raw = Options {
        raw: true,
        ..Options::default()
    };
    let stored = decode(&file, raw).unwrap();
    // The bit behind the size.
    let at = file.windows(4).position(|name| name == b"VP8L").unwrap();
    assert!(file[at + 12] & 0x10 != 0);
    file[at + 12] &= !0x10;
    let after = shown(&file);
    assert!(after.is_opaque());
    for (after, stored) in after
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .zip(stored.data.as_chunks::<4>().0)
    {
        assert_eq!(after[..3], stored[..3]);
    }
    assert!(decode(&file, raw).unwrap() == stored);
    // The header of the file can say it, too.
    file[at + 12] |= 0x10;
    assert!(shown(&file) == before);
    let file = webp(&without_flag(&chunks(&file), 0x10));
    assert!(shown(&file) == after && !probe(&file).unwrap().has_alpha);
}

// Pixels ------------------------------------------------------------------------------------------------------------------

#[test]
fn sizes_that_do_not_fit_the_data_are_refused() {
    // In 64 bits, four times the number of pixels is 0 and 4.
    for (width, height, len) in [
        (1 << 31, 1 << 31, 0),
        (2147418113, 2147549185, 4),
        (1, 1, 5),
        (0, 0, 0),
        (0, 9, 0),
    ] {
        let pixels = Pixels {
            width,
            height,
            data: vec![0; len],
        };
        assert!(encode_png(&pixels).is_err());
        assert!(resample(&pixels, 3, 3).is_err());
        assert!(mosaic_image::mipmaps(&pixels).is_err());
    }
}

#[test]
fn averages_of_very_many_pixels_are_exact() {
    for (width, height) in [(1, 6_000_000), (6_000_000, 1)] {
        for color in [[128, 128, 128, 255], [64, 64, 64, 128]] {
            let data = color.repeat(6_000_000);
            let one = resample(
                &Pixels {
                    width,
                    height,
                    data,
                },
                1,
                1,
            )
            .unwrap();
            let is_near = one.data.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 1);
            assert!(
                is_near && one.data[3] == color[3],
                "{width}: {:?}",
                one.data
            );
        }
    }
}
