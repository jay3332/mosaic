//! Sound of a program that runs in the interpreter, over the same players as in native programs.

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use mosaic_interp::platform::{HttpFailure, OperationId, TapeCall, TapeNews, TapeWhat};
use mosaic_media::{Deck, How, Input, News, Output, Problem, Source, Told};

use super::http::{self, Call};
use super::{Arrival, Found, Wake};

/// The players and sounds of a program. They end when this is dropped.
pub(super) struct Tapes {
    deck: Deck,
    assets: Arc<Mutex<HashMap<String, PathBuf>>>,
}

fn time(ms: f64) -> Duration {
    Duration::try_from_secs_f64(ms / 1000.0).unwrap_or(if ms > 0.0 {
        Duration::MAX
    } else {
        Duration::ZERO
    })
}

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// Loads something from the web. It runs on a thread that may wait.
fn load(url: &str) -> io::Result<Box<dyn Input>> {
    let call = Call {
        method: "GET",
        url: url.to_owned(),
        headers: Vec::new(),
        body: String::new(),
        timeout: 600_000.0,
        redirects: true,
    };
    let bytes: Arc<[u8]> = match http::fetch(&call) {
        Ok((200..300, bytes)) => bytes.into(),
        Ok((404 | 410, _)) => return Err(io::ErrorKind::NotFound.into()),
        Ok((status, _)) => {
            return Err(io::Error::other(format!(
                "the server answered with {status}"
            )));
        }
        Err(HttpFailure::Offline | HttpFailure::Timeout) => {
            return Err(io::ErrorKind::NotConnected.into());
        }
        Err(HttpFailure::Other(why)) => return Err(io::Error::other(why)),
    };
    Ok(Box::new(bytes))
}

impl Tapes {
    pub fn new(name: &str, output: Output, to_here: Sender<Arrival>, wake: Wake) -> Self {
        let to_here = Mutex::new(to_here);
        let tell = move |ticket, news| {
            let to_here = to_here.lock().unwrap_or_else(PoisonError::into_inner);
            let arrival = (Some(OperationId(ticket)), Found::Tape(news));
            if to_here.send(arrival).is_ok() {
                wake();
            }
        };
        let assets: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
        let known = Arc::clone(&assets);
        let open = move |address: &str| {
            let known = known.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(place) = known.get(address) {
                return Source::file(place);
            }
            let url = address.to_owned();
            Source::new(address, move || load(&url))
        };
        Self {
            deck: Deck::new(name, output, open, Arc::new(tell)),
            assets,
        }
    }

    /// Where the files of the program are now.
    pub fn know(&self, assets: &HashMap<String, PathBuf>) {
        let mut known = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
        if *known != *assets {
            known.clone_from(assets);
        }
    }

    pub fn call(&mut self, call: TapeCall) {
        let deck = &mut self.deck;
        match call {
            TapeCall::Load {
                line,
                number,
                address,
                place,
                runs,
            } => deck.load(line, number, &address, time(place), runs),
            TapeCall::Follow(line, number, address) => deck.follow(line, number, &address),
            TapeCall::Run(line, runs) => deck.run(line, runs),
            TapeCall::Move(line, place) => deck.move_to(line, time(place)),
            TapeCall::Adjust(line, volume, speed) => deck.adjust(line, volume as f32, speed),
            TapeCall::Close(line) => deck.close(line),
            TapeCall::Begin {
                sound,
                address,
                volume,
                speed,
                side,
                after,
            } => {
                // One that is too late is left out below.
                let at = (after != 0.0).then(|| {
                    let now = Instant::now();
                    let late = now.checked_sub(time(-after)).unwrap_or(now);
                    if after > 0.0 {
                        now + time(after.min(1e9))
                    } else {
                        late
                    }
                });
                let how = How {
                    volume: volume as f32,
                    speed: speed as f32,
                    side: side as f32,
                    at,
                };
                deck.begin(sound, &address, how);
            }
            TapeCall::End(sound, fade) => deck.end(sound, time(fade)),
            TapeCall::Loudness(volume) => deck.loudness(volume as f32),
        }
    }

    pub fn news(&mut self, OperationId(ticket): OperationId, line: i32) {
        self.deck.news(line, ticket);
    }

    pub fn place(&self, line: i32) -> f64 {
        ms(self.deck.place(line))
    }
}

/// Texts of the program stay on its thread, so this happens there.
pub(super) fn told(news: News) -> TapeNews {
    let News { number, what } = news;
    let (what, place, text) = match what {
        Told::Ready(length) => (TapeWhat::Ready, length.map_or(0.0, ms), String::new()),
        Told::Waits => (TapeWhat::Waits, 0.0, String::new()),
        Told::Ended => (TapeWhat::Ended, 0.0, String::new()),
        Told::Followed => (TapeWhat::Followed, 0.0, String::new()),
        Told::Failed(Problem::Offline) => (TapeWhat::Offline, 0.0, String::new()),
        Told::Failed(Problem::NotFound) => (TapeWhat::NotFound, 0.0, String::new()),
        Told::Failed(Problem::Unsupported) => (TapeWhat::Unsupported, 0.0, String::new()),
        Told::Failed(Problem::Failed(why)) => (TapeWhat::Failed, 0.0, why),
    };
    TapeNews {
        what,
        number,
        place,
        text,
    }
}
