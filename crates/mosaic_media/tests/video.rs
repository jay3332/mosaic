//! Videos in a player that nobody hears: which picture is there at which time. The pictures of the files are gray, each brighter than the one before, and
//! last 100 ms. How they were made stands in `files/README.md`.

#![cfg(all(feature = "picture", target_os = "linux"))]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use mosaic_media::{Deck, Memory, News, Output, Picture, Source, Ticket, Told};

struct Show {
    deck: Deck,
    memory: Memory,
    told: Receiver<(Ticket, News)>,
    seen: Receiver<i32>,
}

const STEPS: &[u8] = include_bytes!("files/steps.webm");
const SILENT: &[u8] = include_bytes!("files/silent.webm");

/// Nothing if this computer has no GStreamer, or none that knows these files.
fn show() -> Option<Show> {
    if !knows_vp8() {
        eprintln!("skipped: there is no GStreamer for VP8 here");
        return None;
    }
    let memory = Memory::new(48_000);
    let (tell, told) = channel();
    let (see, seen) = channel();
    let (tell, see) = (Mutex::new(tell), Mutex::new(see));
    let open = |address: &str| match address {
        "silent.webm" => Source::bytes("silent.webm", SILENT),
        _ => Source::bytes("steps.webm", STEPS),
    };
    let tell = move |ticket, news| {
        let _ = (tell.lock().unwrap_or_else(PoisonError::into_inner)).send((ticket, news));
    };
    let deck = Deck::new("Test", Output::Memory(memory.clone()), open, Arc::new(tell))
        .with_pictures(move |line| {
            let _ = (see.lock().unwrap_or_else(PoisonError::into_inner)).send(line);
        });
    Some(Show {
        deck,
        memory,
        told,
        seen,
    })
}

fn knows_vp8() -> bool {
    let run = std::process::Command::new("gst-inspect-1.0")
        .arg("vp8dec")
        .output();
    run.is_ok_and(|run| run.status.success())
}

/// Which picture it is, from 0, by how bright its middle is.
fn number(frame: &Picture) -> i32 {
    assert_eq!((frame.width, frame.height), (160, 90));
    let middle = frame.pixels[45 * 160 + 80] & 255;
    // The brightness is 20 for the first one, and 10 more for each after it.
    ((f64::from(middle) * 219.0 / 255.0 + 16.0 - 20.0) / 10.0).round() as i32
}

impl Show {
    fn load(&mut self, number: i32, address: &str, place: u64, runs: bool) {
        self.deck
            .load(1, number, address, Duration::from_millis(place), runs);
    }

    /// Waits until the video has said how large it is.
    fn ready(&mut self) {
        static TICKET: AtomicU32 = AtomicU32::new(0);
        for _ in 0..50 {
            self.deck
                .news(1, TICKET.fetch_add(1, Ordering::Relaxed).into());
            self.memory.hear(0);
            let (_, news) = (self.told.recv_timeout(Duration::from_secs(10))).expect("news");
            match news.what {
                Told::Ready(length, Some(size)) => {
                    assert_eq!(size, (160, 90));
                    assert_eq!(
                        length.map(|length| length.as_millis().div_ceil(100)),
                        Some(20)
                    );
                    return;
                }
                Told::Failed(why) => panic!("{why:?}"),
                _ => {}
            }
        }
        panic!("it never knows its size");
    }

    fn picture(&mut self) -> i32 {
        let line = self.seen.recv_timeout(Duration::from_secs(10));
        assert_eq!(line, Ok(1), "no picture");
        number(&self.deck.frame(1, None).expect("a picture"))
    }

    /// The last picture that comes within some time.
    fn last(&mut self) -> Option<i32> {
        let mut last = None;
        while self.seen.recv_timeout(Duration::from_millis(400)).is_ok() {
            last = self.deck.frame(1, None).as_ref().map(number).or(last);
        }
        last
    }
}

#[test]
fn pictures_follow_the_sound() {
    for address in ["steps.webm", "silent.webm"] {
        let Some(mut show) = show() else { return };
        show.deck.show(1, true);
        show.load(1, address, 0, true);
        show.ready();
        // The first one is there before any sound.
        assert_eq!(show.picture(), 0, "{address}");
        assert_eq!(show.last(), None);
        let mut heard = 0;
        for ms in [150, 550, 1250] {
            // As a device does it, piece by piece.
            while heard < ms {
                show.memory.hear(480);
                heard += 10;
                std::thread::sleep(Duration::from_millis(3));
            }
            let last = show.last().expect("a picture");
            assert!(
                (ms / 100 - 1..=ms / 100).contains(&last),
                "{address}: {last} at {ms}"
            );
        }
    }
}

#[test]
fn jumps_and_pauses() {
    let Some(mut show) = show() else { return };
    show.deck.show(1, true);
    show.load(1, "steps.webm", 0, false);
    show.ready();
    assert_eq!(show.picture(), 0);
    // Also while it stands still, forward and back.
    for (ms, wanted) in [(1_550, 15), (330, 3), (1_020, 10), (0, 0)] {
        show.deck.move_to(1, Duration::from_millis(ms));
        let last = show.last().expect("a picture");
        assert!((wanted..=wanted + 1).contains(&last), "{last} at {ms}");
    }
}

#[test]
fn nobody_sees_it() {
    let Some(mut show) = show() else { return };
    show.load(1, "steps.webm", 0, true);
    show.ready();
    assert_eq!(show.last(), None);
    for _ in 0..120 {
        show.memory.hear(480);
        std::thread::sleep(Duration::from_millis(1));
    }
    // It begins where the sound is.
    show.deck.show(1, true);
    let last = show.last().expect("a picture");
    assert!((10..=12).contains(&last), "{last}");
    show.deck.show(1, false);
    // Another recording in the same player.
    show.load(2, "silent.webm", 700, false);
    show.ready();
    show.deck.show(1, true);
    let last = show.last().expect("a picture");
    assert!((7..=8).contains(&last), "{last}");
    // Whoever hides a video that stands still and shows it again sees it again.
    show.deck.show(1, false);
    assert_eq!(show.last(), None);
    show.deck.show(1, true);
    assert_eq!(show.last(), Some(last));
    show.deck.close(1);
    assert_eq!(show.deck.frame(1, None), None);
}
