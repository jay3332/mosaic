//! Damaged and hostile files: whatever is in them, decoding comes back soon, without panic, and without using much memory.
//!
//! Changes the files of the test data at random. `MOSAIC_IMAGE_CASES` sets how many variants are tried, and
//! `MOSAIC_IMAGE_SEED` which ones. `MOSAIC_IMAGE_FILES` selects files with a part of their name.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mosaic_image::{Animation, Format, Options, decode, probe};

const MAX_PIXELS: u64 = 1 << 18;
const FRAMES: usize = 12;

/// Counts what each thread has allocated.
struct Counting;

thread_local! {
    static CURRENT: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

fn count(added: usize, removed: usize) {
    let now = CURRENT.get().wrapping_add(added).wrapping_sub(removed);
    CURRENT.set(now);
    // Freeing what another thread has allocated makes the number negative.
    if now as isize > PEAK.get() as isize {
        PEAK.set(now);
    }
}

// SAFETY: Everything is passed on to the allocator of the system. Counting does not allocate, as the thread-local
// numbers are constants at the start and need no destructor.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size(), 0);
        // SAFETY: The caller promises what `System` needs.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(0, layout.size());
        // SAFETY: The caller promises what `System` needs, and `at` came from it.
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size, layout.size());
        // SAFETY: The caller promises what `System` needs, and `at` came from it.
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Runs `f` and returns the most memory it had at once.
fn peak(f: impl FnOnce()) -> usize {
    let before = CURRENT.get();
    PEAK.set(before);
    f();
    PEAK.get().wrapping_sub(before)
}

/// A lossless WebP of one pixel with 65,536 groups of codes, of which it uses the last.
#[cfg(feature = "webp")]
fn many_codes() -> Vec<u8> {
    let (mut data, mut buffer, mut count) = (vec![0x2f], 0u64, 0);
    let mut put = |value: u64, bits: u32| {
        buffer |= value << count;
        count += bits;
        while count >= 8 {
            data.push(buffer as u8);
            buffer >>= 8;
            count -= 8;
        }
    };
    // The size, transparency, the version, no transform and no color cache.
    put(1 << 28, 32);
    put(0, 2);
    // There are groups, for tiles of 4 pixels. Which one is used is in green and red.
    put(1, 4);
    put(0, 1);
    for _ in 0..2 {
        put(0b101 | 0xff << 3, 11);
    }
    // Codes with a single symbol, which is 0.
    (0..3 + 65_536 * 5).for_each(|_| put(1, 4));
    put(0, 7);
    let mut file = b"RIFF\0\0\0\0WEBPVP8L".to_vec();
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

#[cfg(feature = "webp")]
#[test]
fn codes_that_nothing_uses_take_no_memory() {
    let file = many_codes();
    let used = peak(|| assert_eq!(decode(&file, Options::default()).unwrap().data, [0; 4]));
    assert!(used < 1 << 20, "{used} bytes");
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        // SplitMix64, which also makes good numbers from neighboring seeds.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z >> 32) as u32
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n.max(1)
    }
}

type Files = Vec<(String, Vec<u8>)>;

fn files() -> Files {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    // Like `svg-` or `.jpg`, to try only those.
    let wanted = std::env::var("MOSAIC_IMAGE_FILES").unwrap_or_default();
    let mut files: Files = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| !path.to_string_lossy().contains("expected"))
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(path).unwrap(),
            )
        })
        .filter(|(name, bytes)| probe(bytes).is_some() && name.contains(&wanted))
        .collect();
    files.sort();
    files
}

/// Changes a file at a few places.
fn damage(bytes: &mut Vec<u8>, files: &Files, random: &mut Random) {
    for _ in 0..1 + random.below(4) {
        // Headers are small but matter most.
        let len = if random.below(3) == 0 {
            bytes.len().min(64)
        } else {
            bytes.len()
        };
        if len == 0 {
            return;
        }
        let at = random.below(len);
        let run = 1 + random.below(16);
        let end = (at + run).min(bytes.len());
        if bytes[0] == b'<' && random.below(2) == 0 {
            // Another number, or a name from elsewhere.
            const PARTS: [&[u8]; 12] = [
                b"0", b"-1", b"1e9", b"-3e38", b"1e-30", b"77777", b"50%", b"9", b"#a", b"use",
                b"mask", b"g",
            ];
            let is_part = |b: &u8| b.is_ascii_alphanumeric() || *b == b'.';
            let Some(start) = bytes[at..].iter().position(is_part).map(|i| at + i) else {
                continue;
            };
            let len = bytes[start..].iter().take_while(|b| is_part(b)).count();
            bytes.splice(
                start..start + len,
                PARTS[random.below(PARTS.len())].iter().copied(),
            );
            continue;
        }
        match random.below(10) {
            0..=2 => bytes[at] ^= 1 << random.below(8),
            3 => bytes[at] = random.next() as u8,
            4 => bytes[at] = [0, 1, 0x7f, 0x80, 0xff][random.below(5)],
            5 => bytes[at..end].fill([0, 0xff][random.below(2)]),
            6 => drop(bytes.drain(at..end)),
            7 => {
                let copy: Vec<u8> = bytes[at..end].to_vec();
                bytes.splice(
                    at..at,
                    copy.iter()
                        .cycle()
                        .take(copy.len() * (1 + random.below(8)))
                        .copied(),
                );
            }
            8 => {
                // A part of another file.
                let (_, other) = &files[random.below(files.len())];
                let from = random.below(other.len());
                let part = &other[from..(from + run * 8).min(other.len())];
                let end = (at + part.len()).min(bytes.len());
                bytes.splice(at..end, part.iter().copied());
            }
            _ => {
                if random.below(4) == 0 {
                    bytes.truncate(at);
                } else {
                    let v = random.next().to_be_bytes();
                    let n = end - at;
                    bytes[at..at + n.min(4)].copy_from_slice(&v[..n.min(4)]);
                }
            }
        }
    }
}

/// Tries everything there is with a file, and returns how much of it worked.
fn try_all(bytes: &[u8], random: &mut Random) -> usize {
    let info = probe(bytes);
    let mut options = Options {
        max_pixels: MAX_PIXELS,
        ..Options::default()
    };
    let full = decode(bytes, options);
    let mut worked = 0;
    if let Ok(pixels) = &full {
        let info = info.expect("a file that can be decoded has a header");
        assert_eq!((pixels.width, pixels.height), (info.width, info.height));
        assert!(u64::from(info.width) * u64::from(info.height) <= MAX_PIXELS);
        assert_eq!(
            pixels.data.len(),
            (pixels.width * pixels.height * 4) as usize
        );
        assert!(
            pixels
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .all(|[r, g, b, a]| r <= a && g <= a && b <= a)
        );
        // The others can be wrong about it.
        if !info.has_alpha && matches!(info.format, Format::Png | Format::Jpeg) {
            assert!(pixels.is_opaque());
        }
        worked += 1;
    }
    options.target = Some((1 + random.below(20) as u32, 1 + random.below(20) as u32));
    options.frame = random.below(3) as u32;
    if let Ok(pixels) = decode(bytes, options) {
        let (w, h) = options.target.unwrap();
        assert!((1..=w).contains(&pixels.width) && (1..=h).contains(&pixels.height));
        worked += 1;
    }
    options.target = None;
    if let Ok(mut animation) = Animation::new(bytes, options) {
        for _ in 0..2 {
            worked += animation
                .by_ref()
                .take(FRAMES)
                .filter(Result::is_ok)
                .count();
            animation.rewind();
        }
    }
    worked
}

fn number(name: &str, default: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn damaged_files_do_no_harm() {
    let files = files();
    if files.is_empty() {
        return; // Every format is turned off.
    }
    let cases = number("MOSAIC_IMAGE_CASES", 30_000);
    let first = number("MOSAIC_IMAGE_SEED", 0);
    let next = AtomicUsize::new(0);
    let worked = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut slowest = (Duration::ZERO, 0);
    let mut largest = (0, 0);
    std::thread::scope(|scope| {
        let run = || {
            let mut slowest = (Duration::ZERO, 0);
            let mut largest = (0, 0);
            loop {
                let case = next.fetch_add(1, Ordering::Relaxed);
                if case >= cases {
                    return (slowest, largest);
                }
                let seed = first + case;
                let mut random = Random(seed as u64);
                let (name, bytes) = &files[seed % files.len()];
                let mut bytes = bytes.clone();
                damage(&mut bytes, &files, &mut random);
                let start = Instant::now();
                let mut memory = 0;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    memory = peak(|| {
                        worked.fetch_add(try_all(&bytes, &mut random), Ordering::Relaxed);
                    });
                }));
                assert!(result.is_ok(), "{name} with seed {seed}");
                let limit = (64 * MAX_PIXELS as usize + 200 * bytes.len()).max(20 << 20);
                assert!(
                    memory < limit,
                    "{name} with seed {seed} takes {memory} bytes"
                );
                assert!(
                    start.elapsed().as_secs() < 20,
                    "{name} with seed {seed} takes {:?}",
                    start.elapsed()
                );
                slowest = slowest.max((start.elapsed(), seed));
                largest = largest.max((memory, seed));
            }
        };
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(run)).collect();
        for thread in threads {
            let (slow, large) = thread.join().unwrap();
            slowest = slowest.max(slow);
            largest = largest.max(large);
        }
    });
    let name = |seed: usize| &files[seed % files.len()].0;
    println!(
        "{cases} cases, {} pictures decoded",
        worked.load(Ordering::Relaxed)
    );
    println!(
        "slowest: {:?} for {} with seed {}",
        slowest.0,
        name(slowest.1),
        slowest.1
    );
    println!(
        "most memory: {} for {} with seed {}",
        largest.0,
        name(largest.1),
        largest.1
    );
    // Otherwise the changes are too rough to test anything behind the headers.
    assert!(worked.load(Ordering::Relaxed) > cases / 2);
}

/// A zlib stream of a megabyte that unpacks to 165 MB of zeros.
#[cfg(feature = "png")]
fn unpacks_to_much() -> Vec<u8> {
    let (mut data, mut buffer, mut count) = (vec![0x78, 0x01], 0u64, 0);
    let mut put = |value: u64, bits: u32| {
        buffer |= value << count;
        count += bits;
        while count >= 8 {
            data.push(buffer as u8);
            buffer >>= 8;
            count -= 8;
        }
    };
    // The last block, with fixed codes, and a zero.
    put(0b011, 3);
    put(0b0000_1100, 8);
    // "The last byte 258 times", and the end.
    (0..640_000).for_each(|_| put(0b1010_0011, 13));
    put(0, 14);
    data
}

#[cfg(feature = "png")]
#[test]
fn a_stream_with_more_than_the_picture_is_not_unpacked() {
    let stream = unpacks_to_much();
    let file = |profile: &[u8]| {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        // Two pixels of red, green and blue.
        let head = [0, 0, 0, 2, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        let chunks: [(&[u8; 4], &[u8]); 4] = [
            (b"IHDR", &head),
            (b"iCCP", profile),
            (b"IDAT", &stream),
            (b"IEND", &[]),
        ];
        for (name, data) in chunks {
            file.extend((data.len() as u32).to_be_bytes());
            file.extend(name);
            file.extend(data);
            file.extend([0; 4]);
        }
        file
    };
    // A color profile is unpacked as a whole, up to a megabyte. One with more isn't used.
    let profile = [b"a\0\0", stream.as_slice()].concat();
    for file in [file(&[]), file(&profile)] {
        let mut result = None;
        let memory = peak(|| result = Some(decode(&file, Options::default())));
        assert_eq!(result.unwrap().unwrap().data, [0, 0, 0, 255, 0, 0, 0, 255]);
        assert!(memory < 4 << 20, "{memory}");
    }
}

/// The same picture with another size in its header.
#[cfg(feature = "png")]
fn resized(interlaced: bool, width: u32, height: u32) -> Vec<u8> {
    let pixels = mosaic_image::Pixels {
        width: 4,
        height: 4,
        data: vec![255; 64],
    };
    let mut bytes = mosaic_image::encode_png(&pixels).unwrap();
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes[28] = u8::from(interlaced);
    bytes
}

#[cfg(feature = "png")]
#[test]
fn a_tiny_file_does_not_get_much_memory() {
    assert!(decode(&resized(false, 4, 4), Options::default()).is_ok());
    for interlaced in [false, true] {
        let huge = resized(interlaced, 8000, 8000);
        assert!(probe(&huge).is_some());
        let mut result = None;
        let memory = peak(|| result = Some(decode(&huge, Options::default())));
        assert_eq!(result, Some(Err(mosaic_image::Error::Truncated)));
        assert!(memory < 1 << 20, "{memory}");
    }
}
