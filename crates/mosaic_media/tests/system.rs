//! AAC, which only the system decodes. Where a part of the system is missing for it, there is nothing to test.

#![cfg(feature = "system")]

#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::io;
use std::sync::Arc;

use mosaic_media::{Decoder, Error, Format, Input};

/// Half a second of 500 Hz in MP4.
const TONE: &[u8] = include_bytes!("files/tone.m4a");

fn all(decoder: &mut Decoder) -> Vec<f32> {
    let mut all = Vec::new();
    let mut part = [0.0; 1000];
    loop {
        let count = decoder.read(&mut part).expect("memory can be read");
        if count == 0 {
            return all;
        }
        all.extend_from_slice(&part[..count]);
    }
}

/// Nothing if this system has no decoder for it.
fn open(input: impl Input + 'static) -> Option<Decoder> {
    match Decoder::open(input) {
        Ok(decoder) => Some(decoder),
        Err(Error::Unsupported) => {
            left_out("this system can't decode AAC");
            None
        }
        Err(error) => panic!("{error}"),
    }
}

/// How much of the power is a tone of 500 Hz, from 0 to 1.
fn purity(samples: &[f32]) -> f64 {
    let (mut sin, mut cos, mut power) = (0.0, 0.0, 0.0);
    for (i, sample) in samples.iter().enumerate() {
        let turn = i as f64 * 500.0 / 32000.0 * std::f64::consts::TAU;
        let sample = f64::from(*sample);
        sin += sample * turn.sin();
        cos += sample * turn.cos();
        power += sample * sample;
    }
    (sin * sin + cos * cos) * 2.0 / (samples.len() as f64 * power)
}

#[test]
fn a_tone_is_decoded() {
    let Some(mut decoder) = open(TONE) else {
        return;
    };
    let info = decoder.info();
    assert_eq!(
        (info.format, info.rate, info.channels),
        (Format::Other, 32000, 1)
    );
    let samples = all(&mut decoder);
    // Not every system leaves out what the encoder added.
    assert!(
        (16000..=16000 + 3 * 1024).contains(&samples.len()),
        "{}",
        samples.len()
    );
    let purity = purity(&samples[4096..12288]);
    assert!(purity > 0.99, "{purity}");
}

/// The same tone without a file around it: each packet with a header of its own.
fn bare() -> Vec<u8> {
    let number = |at: usize| u32::from_be_bytes(TONE[at..at + 4].try_into().expect("4 bytes"));
    let table = |name: &[u8]| {
        let found = TONE.windows(4).position(|part| part == name);
        found.expect("it is in the file") + 4
    };
    let (sizes, mut at) = (table(b"stsz"), number(table(b"stco") + 8) as usize);
    let mut bare = Vec::new();
    for packet in 0..number(sizes + 8) as usize {
        let size = number(sizes + 12 + packet * 4) as usize;
        let all = size + 7;
        // AAC-LC with 32000 Hz and one channel.
        bare.extend([0xff, 0xf1, 0x54, 0x40 | (all >> 11) as u8]);
        bare.extend([(all >> 3) as u8, (all << 5) as u8 | 0x1f, 0xfc]);
        bare.extend(&TONE[at..at + size]);
        at += size;
    }
    bare
}

#[test]
fn every_place_can_be_reached() {
    reach_places(open(TONE));
}

#[test]
fn every_place_without_a_table_of_them_can_be_reached() {
    reach_places(open(Arc::<[u8]>::from(bare())));
}

fn reach_places(decoder: Option<Decoder>) {
    let Some(mut decoder) = decoder else {
        return;
    };
    let samples = all(&mut decoder);
    assert!(samples.len() >= 16000, "{}", samples.len());
    for at in [0, 1, 5000, 9999, 15999, 0, 12000] {
        decoder.seek(at).expect("memory can be read");
        assert_eq!(decoder.position(), at);
        let rest = all(&mut decoder);
        let expected = &samples[at as usize..];
        assert_eq!(rest.len(), expected.len(), "from {at}");
        let far = rest.iter().zip(expected).map(|(a, b)| (a - b).abs());
        let far = far.fold(0.0, f32::max);
        assert!(far < 0.01, "{far} from {at}");
    }
}

/// Bytes that come in small parts, as from a network that doesn't say how many there are.
struct Drops;

impl Input for Drops {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        let rest = TONE.get(at as usize..).unwrap_or_default();
        let count = rest.len().min(into.len()).min(at as usize % 70 + 1);
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn length(&mut self) -> Option<u64> {
        None
    }

    fn is_near(&self) -> bool {
        false
    }
}

#[test]
fn it_may_arrive_slowly() {
    let (Some(mut near), Some(mut far)) = (open(TONE), open(Drops)) else {
        return;
    };
    assert_eq!(all(&mut near).len(), all(&mut far).len());
}

/// Fails after a part of the file.
struct Broken;

impl Input for Broken {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        if at >= 40 {
            return Err(io::Error::new(io::ErrorKind::ConnectionReset, "cut"));
        }
        let count = into.len().min(40 - at as usize);
        into[..count].copy_from_slice(&TONE[at as usize..][..count]);
        Ok(count)
    }

    fn length(&mut self) -> Option<u64> {
        Some(TONE.len() as u64)
    }
}

#[test]
fn errors_of_the_network_arrive() {
    if open(TONE).is_some() {
        let error = Decoder::open(Broken).expect_err("it is broken");
        assert!(matches!(error, Error::Input(_)), "{error}");
    }
}

/// Other systems may end there.
#[cfg(target_vendor = "apple")]
#[test]
fn what_comes_after_a_damaged_part_is_heard() {
    /// Six seconds of 500 Hz with a rate of 12000, made with `afconvert -f m4af -d aac -b 16000 -s 0`.
    const LONG: &[u8] = include_bytes!("files/tone-6s.m4a");
    const SECOND: usize = 12000;
    let read =
        |bytes: Vec<u8>| all(&mut open(Arc::<[u8]>::from(bytes)).expect("its head is whole"));
    let clean = read(LONG.to_vec());
    assert_eq!(clean.len(), 6 * SECOND);
    let start = LONG.windows(4).position(|part| part == b"mdat");
    let start = start.expect("it is in the file") + 4;
    let middle = start + (LONG.len() - start) * 2 / 5;
    for byte in [0, 0xff] {
        let mut bytes = LONG.to_vec();
        bytes[middle..middle + 1500].fill(byte);
        let heard = read(bytes);
        assert_eq!(heard.len(), clean.len(), "{byte}");
        for part in [SECOND..2 * SECOND, 4 * SECOND..6 * SECOND - 1000] {
            let far = heard[part.clone()].iter().zip(&clean[part]);
            let far = far.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(far < 0.01, "{far} with {byte}");
        }
        // Without its rest, it ends where it is cut.
        let mut bytes = LONG.to_vec();
        bytes[middle..].fill(byte);
        assert!(read(bytes).len() < 3 * SECOND, "{byte}");
    }
}

#[test]
fn damage_ends_soon() {
    if open(TONE).is_none() {
        return;
    }
    let mut state = 1_u64;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..60 {
        let mut bytes = TONE.to_vec();
        for _ in 0..[1, 5, 50][random(3)] {
            let at = random(bytes.len());
            bytes[at] = random(256) as u8;
        }
        if random(4) == 0 {
            bytes.truncate(random(bytes.len()));
        }
        if let Ok(mut decoder) = Decoder::open(Arc::<[u8]>::from(bytes)) {
            // Whatever it is, it isn't longer than what a few bytes can be.
            let mut part = [0.0; 4096];
            let mut count = 0;
            while let Ok(read @ 1..) = decoder.read(&mut part) {
                count += read;
                assert!(count < 100_000_000);
            }
            let _ = decoder.seek(3000);
            let _ = decoder.read(&mut part);
        }
    }
}
