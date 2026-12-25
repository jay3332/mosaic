//! Plays files one after the other: `cargo run --release -p mosaic_media --example play -- a.mp3 b.ogg`.
//!
//! Lines from the terminal say what to do: `pause`, `resume`, `next`, `seek 12.5`, `speed 1.5`, `volume 0.3`, `clip <file>`,
//! `cover <file>`, `quit`. Media keys do too.

use std::io::BufRead;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use mosaic_media::{Controls, How, Output, Program, Shown, Sound, Source, Track, Wish};

enum News {
    Line(String),
    Wish(Wish),
    /// Something about the player is new.
    State,
}

/// Waits for news, but not longer than a second.
#[cfg(not(target_os = "macos"))]
fn next(inbox: &Receiver<News>) -> Result<News, RecvTimeoutError> {
    inbox.recv_timeout(Duration::from_secs(1))
}

/// Waits for news, but not longer than a second. On a Mac, Control Center speaks only to a program whose first thread runs
/// this loop, as every program with a window does.
#[cfg(target_os = "macos")]
fn next(inbox: &Receiver<News>) -> Result<News, RecvTimeoutError> {
    use std::ffi::c_void;
    use std::sync::mpsc::TryRecvError;
    use std::time::Instant;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopDefaultMode: *const c_void;
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, is_one_enough: u8) -> i32;
    }
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until {
        match inbox.try_recv() {
            Ok(news) => return Ok(news),
            Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) => {}
        }
        // Without anything to wait for, the loop returns at once.
        let turn = Instant::now() + Duration::from_millis(20);
        // SAFETY: this is the documented type, and the mode lives as long as the program.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.02, 0) };
        std::thread::sleep(turn.saturating_duration_since(Instant::now()));
    }
    Err(RecvTimeoutError::Timeout)
}

fn main() {
    let sound = Sound::new("Mosaic", Output::System);
    let files: Vec<String> = std::env::args().skip(1).collect();
    let tracks: Vec<Track> = files
        .iter()
        .enumerate()
        .map(|(id, file)| Track {
            id: id as u64,
            source: Source::file(file),
        })
        .collect();
    let (sender, inbox) = channel();
    let news = sender.clone();
    let mut player = sound.player(move || {
        let _ = news.send(News::State);
    });
    let news = sender.clone();
    let program = Program {
        name: "Mosaic's player",
        id: "dev.mosaic.play",
        window: None,
    };
    let mut controls = Controls::new(program, move |wish| {
        let _ = news.send(News::Wish(wish));
    });
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = sender.send(News::Line(line));
        }
    });
    let mut speed = 1.0;
    let mut cover = None;
    let mut begin = Some(0);
    loop {
        if let Some(at) = begin.take()
            && let Some(track) = tracks.get(at)
        {
            player.play(track.clone(), Duration::ZERO);
            player.follow(tracks[at + 1..].to_vec());
        }
        let state = player.state();
        let at = state.track.unwrap_or(0) as usize;
        println!("{state:?}");
        if state.is_ended && files.len() > 1 {
            return;
        }
        if let Some(file) = files.get(at) {
            controls.show(Some(&Shown {
                title: file.clone(),
                by: "Somebody".to_owned(),
                cover: cover.clone(),
                length: state.length,
                position: state.position,
                speed,
                is_running: player.is_running() && !state.is_waiting,
                has_next: at + 1 < files.len(),
                has_previous: true,
                ..Shown::default()
            }));
        }
        let line = match next(&inbox) {
            Ok(News::Wish(wish)) => {
                println!("{wish:?}");
                let position = state.position.as_secs_f64();
                match wish {
                    Wish::Resume => player.resume(),
                    Wish::Toggle if !player.is_running() => player.resume(),
                    Wish::Toggle | Wish::Pause => player.pause(),
                    Wish::Stop => return,
                    Wish::Next => begin = Some(at + 1),
                    Wish::Previous => begin = Some(at.saturating_sub(1)),
                    Wish::Seek(to) => player.seek(to),
                    Wish::Skip(by) => {
                        player.seek(Duration::from_secs_f64((position + by).max(0.0)));
                    }
                    Wish::Raise => {}
                }
                continue;
            }
            Ok(News::Line(line)) => line,
            Ok(News::State) | Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
        match (word, rest.parse::<f64>()) {
            ("pause", _) => player.pause(),
            ("resume", _) => player.resume(),
            ("next", _) => begin = Some(at + 1),
            ("seek", Ok(to)) => player.seek(Duration::from_secs_f64(to)),
            ("speed", Ok(to)) => {
                speed = to;
                player.set_speed(to);
            }
            ("volume", Ok(volume)) => player.set_volume(volume as f32),
            ("clip", _) => {
                sound.play(&Source::file(rest), How::default());
            }
            ("cover", _) => cover = std::fs::read(rest).ok().map(Into::into),
            ("quit", _) => return,
            _ => {}
        }
    }
}
