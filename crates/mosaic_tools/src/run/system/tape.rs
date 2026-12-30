//! Sound of a program that runs in the interpreter, over the same players as in native programs.

use std::collections::{HashMap, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use mosaic_interp::platform::{
    Cover, Heard, HttpFailure, OperationId, Seen, Sense, Shot, Shown, Sight, TapeCall, TapeNews,
    TapeWhat,
};
use mosaic_interp::value::Image;
use mosaic_media::{
    Blind, Camera, Captured, Controls, Deck, How, Lens, Microphone, News, Output, Problem, Program,
    Recordings, Refusal, Source, Told, Wish,
};
use mosaic_scene::Picture;

use super::http::{self, Call, UnderWay};
use super::{Arrival, Found, Wake};

/// The players, sounds and recordings of a program. They end when this is dropped.
pub(super) struct Tapes {
    name: String,
    deck: Deck,
    recordings: Recordings,
    camera: Camera,
    /// What the system shows of a player, with its number.
    controls: Option<(i32, Controls)>,
    assets: Arc<Mutex<HashMap<String, PathBuf>>>,
    /// The last two that each player and the camera have shown: the memory of the older one can be used again.
    pictures: HashMap<i32, VecDeque<Picture>>,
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
fn load(url: &str) -> io::Result<Arc<[u8]>> {
    let call = Call {
        method: "GET",
        url: url.to_owned(),
        headers: Vec::new(),
        body: Vec::new(),
        timeout: 600_000.0,
        redirects: true,
        most: 1_000_000_000,
        counts: false,
    };
    let bytes: Arc<[u8]> = match http::send(&call, &UnderWay::default()) {
        Ok(reply) => match reply.status {
            200..300 => reply.body.into(),
            404 | 410 => return Err(io::ErrorKind::NotFound.into()),
            status => {
                return Err(io::Error::other(format!(
                    "the server answered with {status}"
                )));
            }
        },
        Err(HttpFailure::Offline | HttpFailure::Timeout) => {
            return Err(io::ErrorKind::NotConnected.into());
        }
        Err(HttpFailure::Other(why)) => return Err(io::Error::other(why)),
    };
    Ok(bytes)
}

/// What painters call the pictures of a player. Other pictures have no such number.
fn live_number(line: i32) -> u64 {
    line.unsigned_abs().into()
}

impl Tapes {
    pub fn new(name: &str, output: Output, to_here: Sender<Arrival>, wake: Wake) -> Self {
        let to_here = Mutex::new(to_here);
        let see = Arc::new(move |id, found| {
            let to_here = to_here.lock().unwrap_or_else(PoisonError::into_inner);
            if to_here.send((id, found)).is_ok() {
                wake();
            }
        });
        let send = Arc::clone(&see);
        let arrive = Arc::new(move |ticket, found| send(Some(OperationId(ticket)), found));
        let heard = Arc::clone(&arrive);
        let (looked, sees) = (Arc::clone(&arrive), Arc::clone(&see));
        let tell = move |ticket, news| arrive(ticket, Found::Tape(news));
        let assets: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
        let known = Arc::clone(&assets);
        let open = move |address: &str| {
            let known = known.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(place) = known.get(address) {
                return Source::file(place);
            }
            let url = address.to_owned();
            Source::whole(address, move || load(&url))
        };
        Self {
            name: name.to_owned(),
            deck: Deck::new(name, output, open, Arc::new(tell))
                .with_pictures(move |line| see(None, Found::Frame(line))),
            pictures: HashMap::new(),
            recordings: Recordings::new(name, move |ticket, news| {
                heard(ticket, Found::Captured(news));
            }),
            camera: Camera::new(
                move |ticket, news| looked(ticket, seen(news)),
                move || sees(None, Found::Frame(Image::CAMERA)),
            ),
            controls: None,
            assets,
        }
    }

    /// Whether a view shows what a player or the camera has.
    pub fn see(&mut self, line: i32, is_seen: bool) {
        if line == Image::CAMERA {
            self.camera.show(is_seen);
        } else {
            self.deck.show(line, is_seen);
        }
        if !is_seen {
            self.pictures.remove(&line);
        }
    }

    /// The newest picture of a player or the camera. The memory of the one before goes back, if it isn't shown any more.
    pub fn frame(&mut self, line: i32) -> Option<Picture> {
        let kept = self.pictures.entry(line).or_default();
        let old = if kept.len() > 1 {
            kept.pop_front()
        } else {
            None
        };
        let spare = old.and_then(Picture::into_pixels);
        let next = if line == Image::CAMERA {
            self.camera.frame(spare)
        } else {
            self.deck.frame(line, spare)
        };
        let mosaic_media::Picture {
            width,
            height,
            pixels,
        } = next?;
        let picture = Picture::live(live_number(line), (width, height), pixels)?;
        kept.push_back(picture.clone());
        Some(picture)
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
            TapeCall::Close(line) => {
                deck.close(line);
                self.hide(line);
            }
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
            TapeCall::Hold(address, data) => deck.hold(&address, data.into()),
            TapeCall::Show(line, shown) => self.show(line, *shown),
            TapeCall::ShowNothing(line) => self.hide(line),
            TapeCall::Record(number, at_most) => {
                (self.recordings).open(number, Microphone::System, time(at_most));
            }
            TapeCall::EndRecording(number, keep) => self.recordings.close(number, keep),
            TapeCall::Watch(number, is_front) => {
                self.camera.start(number, Lens::System, is_front);
            }
            TapeCall::EndWatching(number) => self.camera.stop(number),
            // Whoever has this drops it.
            TapeCall::EndAll => {}
        }
    }

    fn show(&mut self, line: i32, shown: Shown) {
        let cover = shown.cover.and_then(|cover| match cover {
            Cover::Bytes(data) => Some(data),
            Cover::Asset(name) => {
                let assets = self.assets.lock().unwrap_or_else(PoisonError::into_inner);
                std::fs::read(assets.get(&*name)?).ok()
            }
        });
        let shown = mosaic_media::Shown {
            title: shown.title.to_string(),
            by: shown.by.to_string(),
            album: shown.album.to_string(),
            cover: cover.map(Arc::from),
            length: (shown.length > 0.0).then(|| time(shown.length)),
            position: time(shown.place),
            speed: shown.speed,
            is_running: shown.runs,
            has_next: shown.has_next,
            has_previous: true,
        };
        self.controls.take_if(|(own, _)| *own != line);
        let (_, controls) = self.controls.get_or_insert_with(|| {
            let program = Program {
                name: &self.name,
                id: "dev.mosaic.run",
                window: None,
            };
            (line, Controls::new(program, self.deck.asked(line)))
        });
        controls.show(Some(&shown));
    }

    fn hide(&mut self, line: i32) {
        self.controls.take_if(|(own, _)| *own == line);
    }

    pub fn news_of_microphone(&mut self, OperationId(ticket): OperationId, number: i32) {
        self.recordings.news(number, ticket);
    }

    pub fn news_of_camera(&self, OperationId(ticket): OperationId, number: i32) {
        self.camera.news(number, ticket);
    }

    pub fn shoot(&self, OperationId(ticket): OperationId, number: i32) {
        self.camera.shoot(number, ticket);
    }

    pub fn news(&mut self, OperationId(ticket): OperationId, line: i32) {
        self.deck.news(line, ticket);
    }

    pub fn place(&self, line: i32) -> f64 {
        ms(self.deck.place(line))
    }
}

/// What the camera says, as the program gets it.
fn seen(news: mosaic_media::Seen) -> Found {
    let sight = match news {
        mosaic_media::Seen::Shot(shot) => {
            return Found::Shot(shot.map_or_else(Shot::default, |shot| Shot {
                data: shot.data,
                width: shot.size.0.into(),
                height: shot.size.1.into(),
                text: String::new(),
            }));
        }
        mosaic_media::Seen::Sight(sight) => sight,
    };
    let what = match sight {
        mosaic_media::Sight::Opened(view) => {
            return Found::Seen(Sight {
                width: view.size.0.into(),
                height: view.size.1.into(),
                is_front: view.is_front,
                has: [view.has_back, view.has_front],
                ..Sight::new(Seen::Opened)
            });
        }
        mosaic_media::Sight::Failed(Blind::Failed(text)) => {
            return Found::Seen(Sight {
                text,
                ..Sight::new(Seen::Failed)
            });
        }
        mosaic_media::Sight::Failed(Blind::Refused) => Seen::Refused,
        mosaic_media::Sight::Failed(Blind::Unsupported) => Seen::Unsupported,
        mosaic_media::Sight::Failed(Blind::NotFound) => Seen::NotFound,
        mosaic_media::Sight::Failed(Blind::Busy) => Seen::Busy,
        mosaic_media::Sight::Closed => Seen::Closed,
    };
    Found::Seen(Sight::new(what))
}

/// Texts of the program stay on its thread, so this happens there.
pub(super) fn told(news: News) -> TapeNews {
    let News { number, what } = news;
    let size = match what {
        Told::Ready(_, Some((width, height))) => (width.into(), height.into()),
        _ => (0.0, 0.0),
    };
    let (what, place, text) = match what {
        Told::Ready(length, _) => (TapeWhat::Ready, length.map_or(0.0, ms), String::new()),
        Told::Waits => (TapeWhat::Waits, 0.0, String::new()),
        Told::Ended => (TapeWhat::Ended, 0.0, String::new()),
        Told::Followed => (TapeWhat::Followed, 0.0, String::new()),
        Told::Failed(Problem::Offline) => (TapeWhat::Offline, 0.0, String::new()),
        Told::Failed(Problem::NotFound) => (TapeWhat::NotFound, 0.0, String::new()),
        Told::Failed(Problem::Unsupported) => (TapeWhat::Unsupported, 0.0, String::new()),
        Told::Failed(Problem::Failed(why)) => (TapeWhat::Failed, 0.0, why),
        Told::Wished(wish) => {
            let (what, place) = match wish {
                Wish::Pause => (TapeWhat::Pause, 0.0),
                Wish::Resume => (TapeWhat::Resume, 0.0),
                Wish::Toggle => (TapeWhat::Toggle, 0.0),
                Wish::Next => (TapeWhat::Next, 0.0),
                Wish::Previous => (TapeWhat::Previous, 0.0),
                Wish::Seek(place) => (TapeWhat::Seek, ms(place)),
                Wish::Stop => (TapeWhat::Stop, 0.0),
                Wish::Skip(_) | Wish::Raise => unreachable!("the deck keeps these"),
            };
            (what, place, String::new())
        }
    };
    TapeNews {
        what,
        number,
        place,
        size,
        text,
    }
}

pub(super) fn captured(news: Captured) -> Heard {
    match news {
        Captured::Begun => Heard::new(Sense::Begun),
        Captured::Level(level, place) => Heard {
            level: level.into(),
            place: ms(place),
            ..Heard::new(Sense::Level)
        },
        Captured::Done(data, place) => Heard {
            place: ms(place),
            data,
            ..Heard::new(Sense::Done)
        },
        Captured::Failed(Refusal::Refused) => Heard::new(Sense::Refused),
        Captured::Failed(Refusal::Unsupported) => Heard::new(Sense::Unsupported),
        Captured::Failed(Refusal::NotFound) => Heard::new(Sense::NotFound),
        Captured::Failed(Refusal::Failed(text)) => Heard {
            text,
            ..Heard::new(Sense::Failed)
        },
        Captured::Cancelled => Heard::new(Sense::Cancelled),
    }
}
