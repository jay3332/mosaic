//! Compares what comes out of files with what another decoder made of them, from every place on, and also if they are damaged.

use std::io;
use std::path::Path;
use std::sync::Arc;

use mosaic_media::{Decoder, Error, Format, Input};

/// The names of all files with a fingerprint.
fn names() -> Vec<String> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files");
    let entries = std::fs::read_dir(folder).expect("the files are there");
    let names = entries.map(|entry| entry.expect("can be read").file_name().into_string());
    let mut names: Vec<String> = names
        .filter_map(|name| Some(name.ok()?.strip_suffix(".txt")?.to_owned()))
        .collect();
    names.sort();
    assert!(names.len() >= 11);
    names
}

fn bytes(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/files");
    std::fs::read(folder.join(name)).expect("the file is there")
}

/// Bytes that come in small parts, as from a network.
struct Drops {
    bytes: Vec<u8>,
    is_near: bool,
}

impl Input for Drops {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        let rest = self.bytes.get(at as usize..).unwrap_or_default();
        let count = rest.len().min(into.len()).min(at as usize % 7 + 1);
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn length(&mut self) -> Option<u64> {
        self.is_near.then_some(self.bytes.len() as u64)
    }

    fn is_near(&self) -> bool {
        self.is_near
    }
}

fn open(bytes: Vec<u8>) -> Result<Decoder, Error> {
    Decoder::open(Arc::<[u8]>::from(bytes))
}

/// All samples from here on.
fn rest(decoder: &mut Decoder) -> Vec<f32> {
    let mut all = Vec::new();
    let mut part = [0.0; 1022];
    loop {
        let count = decoder.read(&mut part).expect("memory can be read");
        if count == 0 {
            return all;
        }
        all.extend_from_slice(&part[..count]);
    }
}

#[test]
fn samples_are_those_of_another_decoder() {
    for name in names() {
        let text = String::from_utf8(bytes(&format!("{name}.txt"))).expect("is text");
        let mut lines = text.lines();
        let mut head = lines
            .next()
            .expect("has a head")
            .split(' ')
            .map(|n| n.parse::<u64>().expect("a number"));
        let (channels, frames) = (head.next().expect("channels"), head.next().expect("frames"));

        let mut decoder = open(bytes(&name)).expect("is a sound");
        let samples = rest(&mut decoder);
        assert_eq!(u64::from(decoder.info().channels), channels, "{name}");
        assert_eq!(samples.len() as u64, frames * channels, "{name}");
        assert_eq!(decoder.info().frames, Some(frames), "{name}");
        assert_eq!(decoder.position(), frames, "{name}");
        let channels = channels as usize;
        for (index, (part, line)) in samples.chunks(256 * channels).zip(lines).enumerate() {
            for (channel, expected) in line.split(' ').enumerate() {
                let sum: f32 = part[channel..]
                    .iter()
                    .step_by(channels)
                    .enumerate()
                    .map(|(at, sample)| {
                        sample * ((at * at * 7 + at * 3) % 17) as f32 - sample * 8.0
                    })
                    .sum();
                let expected: f32 = expected.parse().expect("a number");
                assert!(
                    (sum - expected).abs() < 2e-3,
                    "{name}, part {index}, channel {channel}: {sum}, not {expected}"
                );
            }
        }
    }
}

#[test]
fn every_place_can_be_reached() {
    for name in names() {
        let mut decoder = open(bytes(&name)).expect("is a sound");
        let channels = usize::from(decoder.info().channels);
        let all = rest(&mut decoder);
        let frames = all.len() / channels;
        // Forwards, backwards, both ends and past the end.
        let places =
            (0..60)
                .map(|i| i * 7919 % frames)
                .chain([0, 1, frames - 1, frames, frames + 1000]);
        for place in places {
            decoder.seek(place as u64).expect("memory can be read");
            let place = place.min(frames);
            assert_eq!(decoder.position(), place as u64, "{name}");
            let mut part = vec![0.0; 700 * channels];
            let count = decoder.read(&mut part).expect("memory can be read");
            let expected = &all[place * channels..];
            assert_eq!(count, expected.len().min(part.len()), "{name} at {place}");
            assert!(part[..count] == expected[..count], "{name} at {place}");
        }
    }
}

#[test]
fn small_parts_make_no_difference() {
    for name in names() {
        let all = rest(&mut open(bytes(&name)).expect("is a sound"));
        for is_near in [true, false] {
            let drops = Drops {
                bytes: bytes(&name),
                is_near,
            };
            let mut decoder = Decoder::open(drops).expect("is a sound");
            let samples = rest(&mut decoder);
            // Without the length, nobody knows how much of the last block is to be heard.
            assert!(
                samples.len() >= all.len() && samples[..all.len()] == all,
                "{name}"
            );
            // Somewhere near is enough.
            decoder.seek(3000).expect("memory can be read");
            assert!(!rest(&mut decoder).is_empty(), "{name}");
        }
    }
}

/// Numbers that look random, and are the same every time.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

/// Changes some bytes, or takes some away.
fn damage(bytes: &mut Vec<u8>, random: &mut Random) {
    for _ in 0..1 << random.below(6) {
        let at = random.below(bytes.len());
        // Often at the beginning, where the most depends on it.
        let at = if random.below(3) == 0 { at % 200 } else { at };
        match random.below(8) {
            0 => bytes.truncate(at.max(1)),
            1 => drop(bytes.drain(at..(at + random.below(50)).min(bytes.len()))),
            2 => bytes[at] = 0xff,
            3 => bytes[at] ^= 1 << random.below(8),
            _ => bytes[at] = random.below(256) as u8,
        }
        if bytes.is_empty() {
            bytes.push(0);
        }
    }
}

/// Makes the checksums of Ogg pages right again, so that what is damaged in them isn't left out.
fn correct(bytes: &mut [u8]) {
    let starts: Vec<usize> = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, w)| w == b"OggS")
        .map(|(at, _)| at)
        .collect();
    for start in starts {
        let page = &mut bytes[start..];
        let Some(count) = page.get(26).map(|count| usize::from(*count)) else {
            return;
        };
        let Some(sizes) = page.get(27..27 + count) else {
            return;
        };
        let length = 27 + count + sizes.iter().map(|size| usize::from(*size)).sum::<usize>();
        let Some(page) = page.get_mut(..length) else {
            return;
        };
        page[22..26].fill(0);
        let mut check = 0u32;
        for byte in &*page {
            check ^= u32::from(*byte) << 24;
            for _ in 0..8 {
                check = check << 1 ^ if check >> 31 != 0 { 0x04c1_1db7 } else { 0 };
            }
        }
        page[22..26].copy_from_slice(&check.to_le_bytes());
    }
}

/// `ROUNDS=100000 cargo test --release -p mosaic_media --test decode damaged` tries more.
#[test]
fn damaged_files_do_no_harm() {
    let rounds = std::env::var("ROUNDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(40);
    let seed = std::env::var("SEED")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    for name in names() {
        let whole = bytes(&name);
        for round in seed..seed + rounds {
            let mut random = Random(round * 2 + 1);
            for _ in 0..4 {
                random.below(1);
            }
            let mut bytes = whole.clone();
            damage(&mut bytes, &mut random);
            if name.ends_with(".ogg") && round % 4 != 0 {
                correct(&mut bytes);
            }
            let decoded = std::panic::catch_unwind(move || {
                let Ok(mut decoder) = open(bytes) else {
                    return;
                };
                let mut samples = [0.0; 4096];
                let mut count = 0;
                while let Ok(read @ 1..) = decoder.read(&mut samples) {
                    count += read;
                    // A few seconds are the most that so few bytes can be.
                    assert!(count < 1 << 24, "it doesn't end");
                }
                for _ in 0..3 {
                    let _ = decoder.seek(random.below(20_000) as u64);
                    let _ = decoder.read(&mut samples);
                }
            });
            assert!(decoded.is_ok(), "{name}, round {round}");
        }
    }
}

/// A file with samples as they are.
fn wav(kind: u16, bits: u16, channels: u16, data: &[u8]) -> Vec<u8> {
    let frame = channels * bits.div_ceil(8);
    let mut bytes = b"RIFF\0\0\0\0WAVEodd \x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
    bytes.extend([kind, channels].map(u16::to_le_bytes).concat());
    bytes.extend(
        [8000, 8000 * u32::from(frame)]
            .map(u32::to_le_bytes)
            .concat(),
    );
    bytes.extend([frame, bits].map(u16::to_le_bytes).concat());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes
}

#[test]
fn samples_as_they_are() {
    let read =
        |kind, bits, data: &[u8]| rest(&mut open(wav(kind, bits, 1, data)).expect("is a sound"));
    assert_eq!(read(1, 8, &[0, 64, 128, 192]), [-1.0, -0.5, 0.0, 0.5]);
    assert_eq!(read(1, 16, &[0, 0x80, 0, 0x40]), [-1.0, 0.5]);
    assert_eq!(read(1, 24, &[0, 0, 0x80, 0, 0, 0x40]), [-1.0, 0.5]);
    assert_eq!(read(1, 32, &[0, 0, 0, 0x80, 0, 0, 0, 0x40]), [-1.0, 0.5]);
    assert_eq!(read(3, 32, &0.25f32.to_le_bytes()), [0.25]);
    assert_eq!(read(3, 32, &f32::NAN.to_le_bytes()), [0.0]);
    assert_eq!(read(3, 64, &(-0.25f64).to_le_bytes()), [-0.25]);
    // Silence and the loudest sound of telephones.
    assert_eq!(
        read(6, 8, &[0xd5, 0xaa]),
        [8.0 / 32768.0, 32256.0 / 32768.0]
    );
    assert_eq!(read(7, 8, &[0xff, 0x80]), [0.0, 32124.0 / 32768.0]);
    assert!(matches!(
        open(wav(2, 4, 1, &[0; 8])),
        Err(Error::Unsupported)
    ));
}

#[test]
fn many_channels_become_two() {
    let data: Vec<u8> = [0.5f32, 0.25, 0.125, 1.0, 0.0, 0.0]
        .iter()
        .flat_map(|s| s.to_le_bytes())
        .collect();
    let mut decoder = open(wav(3, 32, 6, &data)).expect("is a sound");
    assert_eq!(decoder.info().channels, 2);
    let center = 0.125 * std::f32::consts::FRAC_1_SQRT_2;
    assert_eq!(rest(&mut decoder), [0.5 + center, 0.25 + center]);
}

#[test]
fn other_files_are_no_sound() {
    for bytes in [
        Vec::new(),
        b"RIFF".to_vec(),
        b"<!doctype html><title>Not found</title>".repeat(50),
        (0..100_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect(),
        vec![0xff; 5000],
        vec![0; 5000],
    ] {
        assert!(matches!(open(bytes), Err(Error::Unknown)));
    }
}

#[test]
fn titles_before_the_sound_are_left_out() {
    let mut title = b"ID3\x04\0\0\0\0\x02\x00".to_vec();
    title.extend([0xff; 256]);
    title.extend(bytes("even.mp3"));
    let mut decoder = open(title).expect("is a sound");
    assert_eq!(decoder.info().format, Format::Mp3);
    assert!(rest(&mut decoder) == rest(&mut open(bytes("even.mp3")).expect("is a sound")));
}
