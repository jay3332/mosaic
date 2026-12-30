//! Plays into memory, and looks at every sample.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mosaic_media::{Frame, How, Input, Memory, Output, Player, Problem, Sound, Source, Track};

const RATE: u32 = 48000;

/// A tone of 300 Hz: 160 frames with 48000 Hz.
///
/// The compiler mustn't know the place, or it works out some of the sines by itself, and those of the system can be rounded in another way.
fn tone(at: usize, rate: u32) -> f32 {
    let at = std::hint::black_box(at);
    (at as f32 * std::f32::consts::TAU * 300.0 / rate as f32).sin() * 0.5
}

/// A mono file with 32 bits for each sample.
fn file(rate: u32, samples: impl Iterator<Item = f32>) -> Arc<[u8]> {
    let data: Vec<u8> = samples.flat_map(f32::to_le_bytes).collect();
    let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x03\0\x01\0".to_vec();
    bytes.extend([rate, rate * 4].map(u32::to_le_bytes).concat());
    bytes.extend(b"\x04\0\x20\0data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    bytes.into()
}

/// A part of the tone.
fn part(name: &str, rate: u32, from: usize, to: usize) -> Source {
    Source::memory(name, file(rate, (from..to).map(|at| tone(at, rate))))
}

fn track(id: u64, source: Source) -> Track {
    Track { id, source }
}

/// A sound, the memory where it goes, and a player with a count of how often it had news.
fn desk() -> (Sound, Memory, Player, Arc<AtomicUsize>) {
    let memory = Memory::new(RATE);
    let sound = Sound::new("Test", Output::Memory(memory.clone()));
    let news = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&news);
    let player = sound.player(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    (sound, memory, player, news)
}

fn jump(frames: &[Frame]) -> f32 {
    let steps = frames
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs());
    steps.fold(0.0, f32::max)
}

/// The largest difference to the tone from this frame on.
fn error(frames: &[Frame], from: usize) -> f32 {
    let all = frames.iter().enumerate();
    all.map(|(at, frame)| (frame[0] - tone(from + at, RATE)).abs())
        .fold(0.0, f32::max)
}

fn seconds(duration: Duration) -> f64 {
    duration.as_secs_f64()
}

/// Waits for something that another thread does.
fn wait(until: impl Fn() -> bool) {
    let start = Instant::now();
    while !until() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "it doesn't happen"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn nothing_happens_before_something_plays() {
    let (_sound, memory, player, _) = desk();
    assert!(!memory.is_open());
    assert_eq!(memory.hear(1000), vec![[0.0; 2]; 1000]);
    assert_eq!(player.state().track, None);
}

#[test]
fn short_sounds() {
    let (sound, memory, ..) = desk();
    let click = part("click", RATE, 0, 2000);
    sound.play(&click, How::default());
    let heard = memory.hear(3000);
    assert!(error(&heard[..1900], 0) < 1e-4);
    assert_eq!(heard[2000..], [[0.0; 2]; 1000]);

    // Louder on one side, with another rate, and twice at once.
    let low = part("low", 24000, 0, 12000);
    let how = How {
        volume: 0.5,
        side: 0.5,
        ..How::default()
    };
    sound.play(&low, how);
    sound.play(&low, how);
    let heard = memory.hear(20_000);
    let expected = |at: usize| tone(at, RATE);
    assert!(
        (200..20_000).all(|at| (heard[at][1] - expected(at)).abs() < 1e-3
            && (heard[at][0] - expected(at) / 2.0).abs() < 1e-3)
    );

    // It closes the device after a while.
    memory.hear(RATE as usize * 6);
    wait(|| !memory.is_open());
}

#[test]
fn a_sound_that_comes_too_late_is_left_out() {
    let (sound, memory, ..) = desk();
    let bytes = file(RATE, (0..4000).map(|at| tone(at, RATE)));
    let slow = Source::new("slow", move || {
        std::thread::sleep(Duration::from_millis(300));
        Ok(Box::new(Arc::clone(&bytes)) as Box<dyn Input>)
    });
    sound.play(&slow, How::default());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(memory.hear(5000), vec![[0.0; 2]; 5000]);
    // But the next time it's there.
    sound.play(&slow, How::default());
    assert!(error(&memory.hear(3900), 0) < 1e-4);
}

#[test]
fn sounds_begin_at_their_moment() {
    let (sound, memory, ..) = desk();
    let click = part("click", RATE, 0, 2000);
    let start = memory.now();
    // The last one comes after the device was closed.
    let moments = [3037, 37, 537, 20_037];
    for moment in moments {
        let at = Some(start + Duration::from_millis(moment));
        sound.play(
            &click,
            How {
                at,
                ..How::default()
            },
        );
    }
    let mut heard = memory.hear(10 * RATE as usize);
    assert!(!memory.is_open());
    heard.extend(memory.hear(11 * RATE as usize));
    for moment in moments {
        let at = moment as usize * 48;
        assert_eq!(heard[at - 1000..at], [[0.0; 2]; 1000], "{moment}");
        assert!(error(&heard[at..at + 1900], 0) < 1e-4, "{moment}");
    }
    assert_eq!(memory.now(), start + Duration::from_secs(21));
}

#[test]
fn a_short_sound_can_be_ended() {
    let (sound, memory, ..) = desk();
    let long = part("long", RATE, 0, 48_000);
    // One that is heard.
    let playing = sound.play(&long, How::default());
    let mut heard = memory.hear(5000);
    sound.stop(playing, Duration::from_millis(20));
    heard.extend(memory.hear(2000));
    assert!(error(&heard[..5000], 0) < 1e-4 && jump(&heard) < 0.03);
    assert!(heard[5970..].iter().all(|frame| *frame == [0.0; 2]));
    memory.hear(6 * RATE as usize);
    wait(|| !memory.is_open());

    // One that waits, for which not even the device is opened.
    let at = Some(memory.now() + Duration::from_secs(3));
    let how = How {
        at,
        ..How::default()
    };
    let playing = sound.play(&long, how);
    assert!(!memory.is_open());
    sound.stop(playing, Duration::ZERO);
    assert_eq!(
        memory.hear(4 * RATE as usize),
        vec![[0.0; 2]; 4 * RATE as usize]
    );
    assert!(!memory.is_open());

    // One that is still being loaded.
    let bytes = file(RATE, (0..4000).map(|at| tone(at, RATE)));
    let slow = Source::new("slow", move || {
        std::thread::sleep(Duration::from_millis(50));
        Ok(Box::new(Arc::clone(&bytes)) as Box<dyn Input>)
    });
    let playing = sound.play(&slow, How::default());
    sound.stop(playing, Duration::ZERO);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(memory.hear(5000), vec![[0.0; 2]; 5000]);
}

#[test]
fn a_sound_that_comes_after_the_device_was_closed_is_left_out() {
    let (sound, memory, ..) = desk();
    let bytes = file(RATE, (0..4000).map(|at| tone(at, RATE)));
    let slow = Source::new("slow", move || {
        std::thread::sleep(Duration::from_millis(400));
        Ok(Box::new(Arc::clone(&bytes)) as Box<dyn Input>)
    });
    sound.play(&slow, How::default());
    memory.hear(6 * RATE as usize);
    wait(|| !memory.is_open());
    std::thread::sleep(Duration::from_millis(600));
    // It isn't heard together with the next one either.
    let click = part("click", RATE, 80, 2000);
    sound.play(&click, How::default());
    let heard = memory.hear(3000);
    assert!(error(&heard[..1800], 80) < 1e-4);
    assert_eq!(heard[2000..], [[0.0; 2]; 1000]);
}

/// A disk that takes its time, and longer now and then. The device waits for the player here, so every frame has to be there.
#[test]
fn a_slow_disk_leaves_nothing_out() {
    struct Slow(Arc<[u8]>, u64);
    impl Input for Slow {
        fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
            self.1 += 1;
            let ms = if self.1.is_multiple_of(7) { 20 } else { 1 };
            std::thread::sleep(Duration::from_millis(ms));
            self.0.read_at(at, into)
        }

        fn length(&mut self) -> Option<u64> {
            self.0.length()
        }
    }
    let (_sound, memory, mut player, _) = desk();
    let bytes = file(RATE, (0..200_000).map(|at| tone(at, RATE)));
    let slow = Source::new("slow", move || {
        Ok(Box::new(Slow(Arc::clone(&bytes), 0)) as Box<dyn Input>)
    });
    player.play(track(1, slow), Duration::ZERO);
    let heard = memory.hear(200_100);
    assert_eq!(error(&heard[..199_900], 0), 0.0);
    assert!(jump(&heard) < 0.03);
    assert!(player.state().is_ended);
}

#[test]
fn a_long_one_plays_to_its_end() {
    let (_sound, memory, mut player, news) = desk();
    player.play(track(5, part("long", RATE, 0, 200_000)), Duration::ZERO);
    let heard = memory.hear(150_000);
    assert_eq!(error(&heard, 0), 0.0);
    let state = player.state();
    assert_eq!(
        (state.track, state.is_ended, state.is_waiting),
        (Some(5), false, false)
    );
    assert!((seconds(state.position) - 3.125).abs() < 1e-3, "{state:?}");
    assert!((seconds(state.length.expect("is known")) - 200_000.0 / 48000.0).abs() < 1e-6);
    let told = news.load(Ordering::Relaxed);
    let heard = memory.hear(60_000);
    assert!(error(&heard[..49_900], 150_000) == 0.0 && jump(&heard) < 0.03);
    wait(|| news.load(Ordering::Relaxed) > told);
    let state = player.state();
    assert!(state.is_ended && !player.is_running());
    assert_eq!(Some(state.position), state.length);

    // Once more from the beginning.
    player.resume();
    assert_eq!(error(&memory.hear(10_000), 0), 0.0);

    // At the end nothing keeps the device open. A place that is chosen then is there, but silent.
    player.seek(Duration::from_secs(4));
    memory.hear(RATE as usize * 6);
    wait(|| !memory.is_open());
    assert!(player.state().is_ended);
    player.seek(Duration::from_secs(1));
    assert!(!player.is_running());
    assert_eq!(memory.hear(1000), vec![[0.0; 2]; 1000]);
    let state = player.state();
    assert_eq!(
        (state.position, state.is_ended),
        (Duration::from_secs(1), false)
    );
    player.resume();
    assert_eq!(error(&memory.hear(5000)[1000..], 49_000), 0.0);
}

#[test]
fn another_one_plays_after_the_device_was_closed() {
    let (_sound, memory, mut player, _) = desk();
    for id in 0..3 {
        player.play(track(id, part("tone", RATE, 0, 48_000)), Duration::ZERO);
        let heard = memory.hear(1000);
        assert!(error(&heard, 0) < 1e-4, "{id}");
        player.stop();
        // Nobody listens for that long.
        memory.hear(6 * RATE as usize);
        wait(|| !memory.is_open());
    }
}

#[test]
fn no_gap_between_two_tracks() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 70_001)), Duration::ZERO);
    player.follow(vec![
        track(2, part("b", RATE, 70_001, 90_000)),
        track(3, part("c", RATE, 90_000, 200_000)),
    ]);
    let mut heard = memory.hear(69_000);
    assert_eq!(player.state().track, Some(1));
    heard.extend(memory.hear(2000));
    let state = player.state();
    assert_eq!(state.track, Some(2));
    assert!(
        (seconds(state.position) - 999.0 / 48000.0).abs() < 1e-3,
        "{state:?}"
    );
    heard.extend(memory.hear(80_000));
    assert_eq!(error(&heard, 0), 0.0);
    assert_eq!(player.state().track, Some(3));
}

#[test]
fn no_gap_with_another_rate() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", 44100, 0, 80_000)), Duration::ZERO);
    player.follow(vec![
        track(2, part("b", 44100, 80_000, 160_000)),
        track(3, part("c", 22050, 80_000, 100_000)),
    ]);
    let heard = memory.hear(190_000);
    assert!(
        error(&heard[100..170_000], 100) < 1e-3,
        "{}",
        error(&heard[100..170_000], 100)
    );
    // Where the rate changes, the filter sees silence on both sides, but nothing is lost.
    assert!(
        error(&heard[176_000..], 176_000) < 0.05,
        "{}",
        error(&heard[176_000..], 176_000)
    );
    assert_eq!(player.state().track, Some(3));
}

#[test]
fn places_can_be_reached() {
    let (_sound, memory, mut player, _) = desk();
    player.play(
        track(1, part("a", RATE, 0, 1_000_000)),
        Duration::from_secs(2),
    );
    assert_eq!(error(&memory.hear(9600)[1000..], 97_000), 0.0);
    // Near, back and forth, and far away.
    for place in [2.5, 2.1, 15.0, 0.0, 20.0] {
        player.seek(Duration::from_secs_f64(place));
        assert_eq!(player.state().position, Duration::from_secs_f64(place));
        let heard = memory.hear(9600);
        let from = (place * 48000.0) as usize;
        assert_eq!(error(&heard[1000..], from + 1000), 0.0, "{place}");
        assert!(jump(&heard) < 0.1);
        let state = player.state();
        assert!(
            (seconds(state.position) - place - 0.2).abs() < 0.001,
            "{state:?}"
        );
    }
    // While it pauses.
    player.pause();
    memory.hear(1000);
    player.seek(Duration::from_secs(7));
    assert_eq!(memory.hear(1000), vec![[0.0; 2]; 1000]);
    assert_eq!(player.state().position, Duration::from_secs(7));
    player.resume();
    assert_eq!(error(&memory.hear(9600)[1000..], 7 * 48000 + 1000), 0.0);
    // Past the end.
    player.seek(Duration::from_secs(100));
    memory.hear(3000);
    assert!(player.state().is_ended);
}

#[test]
fn back_into_the_track_before() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 48_000)), Duration::ZERO);
    player.follow(vec![
        track(2, part("b", RATE, 48_000, 96_000)),
        track(3, part("c", RATE, 96_000, 144_000)),
    ]);
    // The second one is decoded already, but the first is still heard.
    memory.hear(47_000);
    assert_eq!(player.state().track, Some(1));
    player.seek(Duration::ZERO);
    let heard = memory.hear(144_000);
    assert_eq!(error(&heard[1000..143_900], 1000), 0.0);
    assert!(player.state().is_ended || player.state().track == Some(3));
}

#[test]
fn another_queue_at_the_last_moment() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 48_000)), Duration::ZERO);
    let wrong = || {
        track(
            2,
            Source::memory("wrong", file(RATE, (0..90_000).map(|_| 0.9))),
        )
    };
    player.follow(vec![wrong()]);
    let mut heard = memory.hear(46_000);
    player.follow(vec![track(3, part("b", RATE, 48_000, 96_000)), wrong()]);
    heard.extend(memory.hear(20_000));
    assert!(
        heard.iter().all(|frame| frame[0] <= 0.6),
        "the wrong one is heard"
    );
    assert!(jump(&heard) < 0.05, "{}", jump(&heard));
    assert_eq!(player.state().track, Some(3));
    // And the same again changes nothing.
    player.follow(vec![wrong()]);
    player.follow(vec![]);
    memory.hear(40_000);
    assert!(player.state().is_ended);
    assert_eq!(player.state().track, Some(3));
}

#[test]
fn another_speed() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 960_000)), Duration::ZERO);
    memory.hear(48_000);
    player.set_speed(2.0);
    let heard = memory.hear(96_000);
    let position = seconds(player.state().position);
    assert!((position - 5.0).abs() < 0.05, "{position}");
    let crossings = heard
        .windows(2)
        .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
        .count();
    assert!((590..=610).contains(&crossings), "{crossings} waves in 2 s");
    assert!(jump(&heard) < 0.05, "{}", jump(&heard));
    player.set_speed(0.5);
    memory.hear(96_000);
    let position = seconds(player.state().position);
    assert!((position - 6.0).abs() < 0.1, "{position}");
    player.set_speed(1.0);
    memory.hear(48_000);
    let position = seconds(player.state().position);
    assert!((position - 7.0).abs() < 0.1, "{position}");
}

#[test]
fn problems_are_told_when_they_are_reached() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, Source::file("/nothing/here.mp3")), Duration::ZERO);
    wait(|| player.state().problem == Some(Problem::NotFound));
    assert_eq!(player.state().track, Some(1));
    assert!(!player.is_running());

    let text = Source::bytes(
        "text",
        b"<!doctype html><p>This page is gone, and there is no sound at all in it.</p>",
    );
    player.play(track(2, part("a", RATE, 0, 30_000)), Duration::ZERO);
    player.follow(vec![track(3, text), track(4, part("b", RATE, 0, 30_000))]);
    memory.hear(25_000);
    assert_eq!(player.state().problem, None);
    memory.hear(10_000);
    let state = player.state();
    assert_eq!(
        (state.track, state.problem),
        (Some(3), Some(Problem::Unsupported))
    );
}

#[test]
fn what_follows_may_be_said_at_the_last_moment() {
    let (_sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 30_000)), Duration::ZERO);
    // Everything is decoded long before it is heard.
    assert_eq!(error(&memory.hear(25_000), 0), 0.0);
    player.follow(vec![track(2, part("b", RATE, 30_000, 60_000))]);
    let heard = memory.hear(20_000);
    assert_eq!(player.state().track, Some(2));
    let far = error(&heard, 25_000);
    assert!(far < 0.01, "{far}");
    // And again, with something else than what was said before.
    player.follow(vec![track(3, part("c", RATE, 60_000, 150_000))]);
    let far = error(&memory.hear(48_000), 45_000);
    assert!(far < 0.01, "{far}");
    assert_eq!(player.state().track, Some(3));
}

/// Bytes that arrive when a test says so.
struct Slow {
    bytes: Arc<[u8]>,
    until: Arc<Mutex<Receiver<usize>>>,
    there: usize,
}

impl Input for Slow {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        let wanted = (at as usize + into.len()).min(self.bytes.len());
        while self.there < wanted {
            match self.until.lock().expect("no panic").recv() {
                Ok(there) => self.there = there,
                Err(_) => return Err(io::ErrorKind::ConnectionReset.into()),
            }
        }
        self.bytes.read_at(at, into)
    }

    fn length(&mut self) -> Option<u64> {
        Some(self.bytes.len() as u64)
    }

    fn is_near(&self) -> bool {
        false
    }
}

#[test]
fn a_network_that_is_slow_and_then_gone() {
    let (_sound, memory, mut player, _) = desk();
    let bytes = file(RATE, (0..400_000).map(|at| tone(at, RATE)));
    let (arrive, until) = channel();
    let until = Arc::new(Mutex::new(until));
    let source = Source::new("far", move || {
        let slow = Slow {
            bytes: Arc::clone(&bytes),
            until: Arc::clone(&until),
            there: 0,
        };
        Ok(Box::new(slow) as Box<dyn Input>)
    });
    player.play(track(1, source), Duration::ZERO);
    let start = Instant::now();
    assert!(player.state().is_waiting);
    arrive.send(200_000).expect("somebody waits");
    let mut heard = memory.hear(80_000);
    // It waited for what never came, and then gave up.
    assert!(start.elapsed() > Duration::from_secs(1));
    assert!(player.state().is_waiting && player.is_running());
    assert_eq!(heard[79_999], [0.0; 2]);
    let position = player.state().position;
    arrive.send(1_000_000).expect("somebody waits");
    wait(|| !player.state().is_waiting);
    let more = memory.hear(48_000);
    assert!((seconds(player.state().position) - seconds(position) - 1.0).abs() < 0.01);
    heard.extend(more);
    assert!(jump(&heard) < 0.03);
    drop(arrive);
    memory.hear(170_000);
    let state = player.state();
    assert_eq!(state.problem, Some(Problem::Offline));
    assert!((seconds(state.position) - 5.2).abs() < 0.2, "{state:?}");
    // Something else can be played although the old one may still wait.
    player.play(track(2, part("a", RATE, 0, 30_000)), Duration::ZERO);
    assert_eq!(error(&memory.hear(20_000), 0), 0.0);
}

#[test]
fn a_jump_shows_where_it_goes_until_it_is_there() {
    let (_sound, memory, mut player, news) = desk();
    let bytes = file(RATE, (0..960_000).map(|at| tone(at, RATE)));
    let (arrive, until) = channel();
    let until = Arc::new(Mutex::new(until));
    let source = Source::new("far", move || {
        let slow = Slow {
            bytes: Arc::clone(&bytes),
            until: Arc::clone(&until),
            there: 0,
        };
        Ok(Box::new(slow) as Box<dyn Input>)
    });
    player.play(track(1, source), Duration::ZERO);
    arrive.send(500_000).expect("somebody waits");
    memory.hear(48_000);
    assert!(!player.state().is_waiting);
    let before = news.load(Ordering::Relaxed);
    let place = Duration::from_secs(15);
    player.seek(place);
    wait(|| player.state().is_waiting);
    assert!(news.load(Ordering::Relaxed) > before);
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(1));
        let state = player.state();
        assert_eq!((state.position, state.is_waiting), (place, true));
    }
    arrive.send(10_000_000).expect("somebody waits");
    wait(|| !player.state().is_waiting);
    let heard = memory.hear(9600);
    assert_eq!(error(&heard[1000..], 721_000), 0.0);
    assert!((seconds(player.state().position) - 15.2).abs() < 0.001);
}

/// Counts how often somebody reads.
struct Counted {
    bytes: Vec<u8>,
    count: Arc<AtomicUsize>,
}

impl Input for Counted {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        self.count.fetch_add(1, Ordering::Relaxed);
        let rest = self.bytes.get(at as usize..).unwrap_or_default();
        let count = rest.len().min(into.len());
        into[..count].copy_from_slice(&rest[..count]);
        Ok(count)
    }

    fn length(&mut self) -> Option<u64> {
        Some(self.bytes.len() as u64)
    }
}

#[test]
fn it_decodes_a_lot_at_once_and_then_sleeps() {
    let (_sound, memory, mut player, _) = desk();
    let count = Arc::new(AtomicUsize::new(0));
    let reads = Arc::clone(&count);
    // Eight channels, so that a second is many bytes and no buffer hides when it reads.
    let silence = file(RATE, std::iter::repeat_n(0.0, 8 * 10 * RATE as usize));
    let mut bytes = silence.to_vec();
    bytes[22] = 8;
    bytes[28..32].copy_from_slice(&(RATE * 32).to_le_bytes());
    bytes[32] = 32;
    let source = Source::new("counted", move || {
        Ok(Box::new(Counted {
            bytes: bytes.clone(),
            count: Arc::clone(&count),
        }) as Box<dyn Input>)
    });
    player.play(track(1, source), Duration::ZERO);
    memory.hear(RATE as usize);
    let mut wakes = 0;
    let mut before = reads.load(Ordering::Relaxed);
    // Eight seconds.
    for _ in 0..750 {
        memory.hear(512);
        let mut now = reads.load(Ordering::Relaxed);
        wakes += usize::from(now != before);
        // Until it sleeps again.
        while now != before {
            before = now;
            std::thread::sleep(Duration::from_millis(3));
            now = reads.load(Ordering::Relaxed);
        }
    }
    // Half of the ring is 32,768 frames.
    assert!((8..60).contains(&wakes), "{wakes}");
}

#[test]
fn threads_end_with_the_player() {
    let (sound, memory, mut player, _) = desk();
    player.play(track(1, part("a", RATE, 0, 960_000)), Duration::ZERO);
    memory.hear(10_000);
    drop(player);
    let heard = memory.hear(2000);
    assert!(jump(&heard) < 0.03 && heard[600..] == [[0.0; 2]; 1400]);
    drop(sound);
    // Without anybody left, the engine ends, and with it the device.
    wait(|| !memory.is_open());
}
