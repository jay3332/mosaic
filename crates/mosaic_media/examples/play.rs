//! Plays files one after the other: `cargo run --release -p mosaic_media --example play -- a.mp3 b.ogg`.
//!
//! Lines from the terminal say what to do: `pause`, `resume`, `seek 12.5`, `speed 1.5`, `volume 0.3`, `clip <file>`, `quit`.

use std::io::BufRead;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use mosaic_media::{How, Output, Sound, Source, Track};

fn main() {
    let sound = Sound::new("Mosaic", Output::System);
    let files: Vec<String> = std::env::args().skip(1).collect();
    let mut tracks = files.iter().enumerate().map(|(id, file)| Track {
        id: id as u64,
        source: Source::file(file),
    });
    let (sender, lines) = channel();
    let news = sender.clone();
    let mut player = sound.player(move || {
        let _ = news.send(String::new());
    });
    if let Some(first) = tracks.next() {
        player.play(first, Duration::ZERO);
        player.follow(tracks.collect());
    }
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = sender.send(line);
        }
    });
    loop {
        let line = lines.recv_timeout(Duration::from_secs(1));
        if line == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        let line = line.unwrap_or_default();
        let (word, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let number = rest.parse::<f64>();
        match (word, number) {
            ("pause", _) => player.pause(),
            ("resume", _) => player.resume(),
            ("seek", Ok(to)) => player.seek(Duration::from_secs_f64(to)),
            ("speed", Ok(speed)) => player.set_speed(speed),
            ("volume", Ok(volume)) => player.set_volume(volume as f32),
            ("clip", _) => sound.play(&Source::file(rest), How::default()),
            ("quit", _) => return,
            _ => {}
        }
        let state = player.state();
        println!("{state:?}");
        if state.is_ended && files.len() > 1 {
            return;
        }
    }
}
