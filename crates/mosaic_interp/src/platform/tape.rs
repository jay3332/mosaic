//! Sound, as `std/core/media.mos` asks for it: players and short sounds, each with a number that the program has chosen.

use std::collections::{HashMap, VecDeque};

use mosaic_scene::Str;

use super::OperationId;

/// Something to do at once, without an answer.
#[derive(Clone, PartialEq, Debug)]
pub enum TapeCall {
    /// Plays another recording in place of the one before, or nothing without an address.
    Load {
        /// The number of the player.
        line: i32,
        /// The number of the recording, for the news about it.
        number: i32,
        /// Where it is: the name of a file that comes with the program, or an address with `://`.
        address: Str,
        /// Where it begins, in milliseconds.
        place: f64,
        /// Whether it plays, or waits.
        runs: bool,
    },
    /// What comes after it without a gap: the numbers of the player and of the recording, and its address, which may be empty.
    Follow(i32, i32, Str),
    /// Goes on, or holds it.
    Run(i32, bool),
    /// Goes to a place, in milliseconds.
    Move(i32, f64),
    /// How loud a player is, from 0 to 1, and how fast.
    Adjust(i32, f64, f64),
    /// The player isn't needed any more.
    Close(i32),
    /// Begins a short sound.
    Begin {
        /// Its number.
        sound: i32,
        /// Where it is.
        address: Str,
        /// From 0 to 1.
        volume: f64,
        /// 1 as it is.
        speed: f64,
        /// From -1 for the left to 1 for the right.
        side: f64,
        /// How many milliseconds from now.
        after: f64,
    },
    /// Ends a short sound, or all for 0, and takes so many milliseconds for it.
    End(i32, f64),
    /// How loud all short sounds are, from 0 to 1.
    Loudness(f64),
    /// The next call that names this address means this data.
    Hold(Str, Vec<u8>),
    /// What lock screens show, and that the keys for media are for this player.
    Show(i32, Box<Shown>),
    /// They are for this player no more.
    ShowNothing(i32),
    /// Records with the microphone, for so many milliseconds at most. What becomes of it is asked for with
    /// [`Request::NewsOfMicrophone`](super::Request::NewsOfMicrophone).
    Record(i32, f64),
    /// Ends a recording. What there is becomes a file, or is thrown away.
    EndRecording(i32, bool),
    /// Opens the camera, the one that looks at the person or the other one. What becomes of it is asked for with
    /// [`Request::NewsOfCamera`](super::Request::NewsOfCamera).
    Watch(i32, bool),
    /// Closes the camera that was opened with this number.
    EndWatching(i32),
    /// Ends all of it, because the program has stopped.
    EndAll,
}

/// What lock screens show of a recording.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    /// What it is called.
    pub title: Str,
    /// Who made it.
    pub by: Str,
    /// What it is a part of.
    pub album: Str,
    /// Its picture.
    pub cover: Option<Cover>,
    /// How long it is in milliseconds, or 0.
    pub length: f64,
    /// Where it is, in milliseconds.
    pub place: f64,
    /// 1 as it is.
    pub speed: f64,
    /// Whether it plays.
    pub runs: bool,
    /// Whether something comes after it.
    pub has_next: bool,
}

/// The picture of a recording.
#[derive(Clone, PartialEq, Debug)]
pub enum Cover {
    /// A file that comes with the program.
    Asset(Str),
    /// The content of a file.
    Bytes(Vec<u8>),
}

/// What has happened to a recording with the microphone: the cases of the library's `Sense`, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum Sense {
    Begun,
    Level,
    Done,
    Refused,
    Unsupported,
    NotFound,
    Cancelled,
    Failed,
    Silent,
}

impl Sense {
    /// All of them, by their numbers.
    pub const ALL: [Self; 9] = [
        Self::Begun,
        Self::Level,
        Self::Done,
        Self::Refused,
        Self::Unsupported,
        Self::NotFound,
        Self::Cancelled,
        Self::Failed,
        Self::Silent,
    ];
}

/// The library's `Heard`.
#[derive(Clone, PartialEq, Debug)]
pub struct Heard {
    /// What.
    pub what: Sense,
    /// How loud it is, from 0 to 1.
    pub level: f64,
    /// How long it is, in milliseconds.
    pub place: f64,
    /// All of it, as a WAV file.
    pub data: Vec<u8>,
    /// In words of the system.
    pub text: String,
}

impl Heard {
    /// Nothing more than what has happened.
    pub fn new(what: Sense) -> Self {
        Self {
            what,
            level: 0.0,
            place: 0.0,
            data: Vec::new(),
            text: String::new(),
        }
    }
}

/// What has happened to the camera: the cases of the library's `Seen`, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum Seen {
    Opened,
    Refused,
    Unsupported,
    NotFound,
    Busy,
    Closed,
    Failed,
    Silent,
}

impl Seen {
    /// All of them, by their numbers.
    pub const ALL: [Self; 8] = [
        Self::Opened,
        Self::Refused,
        Self::Unsupported,
        Self::NotFound,
        Self::Busy,
        Self::Closed,
        Self::Failed,
        Self::Silent,
    ];
}

/// The library's `Sight`.
#[derive(Clone, PartialEq, Debug)]
pub struct Sight {
    /// What.
    pub what: Seen,
    /// Of its picture, in pixels.
    pub width: f64,
    /// Of its picture, in pixels.
    pub height: f64,
    /// Whether it looks at the person.
    pub is_front: bool,
    /// Whether there is one that looks away from the person, and one that looks at them.
    pub has: [bool; 2],
    /// In words of the system.
    pub text: String,
}

impl Sight {
    /// Nothing more than what has happened.
    pub fn new(what: Seen) -> Self {
        Self {
            what,
            width: 0.0,
            height: 0.0,
            is_front: false,
            has: [false; 2],
            text: String::new(),
        }
    }
}

/// The library's `Shot`: a photo, or why there is none.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Shot {
    /// A JPEG file, or nothing.
    pub data: Vec<u8>,
    /// In pixels.
    pub width: f64,
    /// In pixels.
    pub height: f64,
    /// In words of the system.
    pub text: String,
}

/// What has happened to a recording: the cases of the library's `What`, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum TapeWhat {
    Ready,
    Waits,
    Ended,
    Followed,
    Blocked,
    Offline,
    NotFound,
    Unsupported,
    Failed,
    Silent,
    Pause,
    Resume,
    Toggle,
    Next,
    Previous,
    Seek,
    Stop,
}

impl TapeWhat {
    /// All of them, by their numbers.
    pub const ALL: [Self; 17] = [
        Self::Ready,
        Self::Waits,
        Self::Ended,
        Self::Followed,
        Self::Blocked,
        Self::Offline,
        Self::NotFound,
        Self::Unsupported,
        Self::Failed,
        Self::Silent,
        Self::Pause,
        Self::Resume,
        Self::Toggle,
        Self::Next,
        Self::Previous,
        Self::Seek,
        Self::Stop,
    ];
}

/// The library's `News` of a player.
#[derive(Clone, PartialEq, Debug)]
pub struct TapeNews {
    /// What.
    pub what: TapeWhat,
    /// The number of the recording that it is about.
    pub number: i32,
    /// A length or a place, in milliseconds.
    pub place: f64,
    /// Of its picture, in pixels, or nothing.
    pub size: (f64, f64),
    /// In words of the system.
    pub text: String,
}

impl TapeNews {
    /// One without a place and without words.
    pub fn new(what: TapeWhat, number: i32) -> Self {
        Self {
            what,
            number,
            place: 0.0,
            size: (0.0, 0.0),
            text: String::new(),
        }
    }
}

/// A world in which nothing can be heard, such as that of tests. It says so for each recording, and then the library goes by the clock.
#[derive(Default, Debug)]
pub struct Silence {
    said: HashMap<i32, VecDeque<i32>>,
    waiting: HashMap<i32, OperationId>,
}

impl Silence {
    /// Does what is necessary, which is nothing.
    pub fn call(&mut self, call: &TapeCall) {
        match call {
            TapeCall::Load {
                line,
                number,
                address,
                ..
            } if !address.is_empty() => self.said.entry(*line).or_default().push_back(*number),
            TapeCall::Close(line) => {
                self.said.remove(line);
                self.waiting.remove(line);
            }
            _ => {}
        }
    }

    /// Something waits for news about a player.
    pub fn wait(&mut self, id: OperationId, line: i32) {
        self.waiting.insert(line, id);
    }

    /// Nobody waits for this any more.
    pub fn cancel(&mut self, id: OperationId) {
        self.waiting.retain(|_, other| *other != id);
    }

    /// The next answer to something that waits.
    pub fn next_news(&mut self) -> Option<(OperationId, TapeNews)> {
        let mut lines: Vec<i32> = self.waiting.keys().copied().collect();
        lines.sort_unstable();
        lines.into_iter().find_map(|line| {
            let number = self.said.get_mut(&line)?.pop_front()?;
            let id = self.waiting.remove(&line)?;
            Some((id, TapeNews::new(TapeWhat::Silent, number)))
        })
    }
}
