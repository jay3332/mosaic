//! What programs need from the world around them.
//!
//! The functions of the services in the standard library end here, except for the clock, whose time comes with every call of the
//! [`Runtime`](crate::Runtime).

mod location;
mod memory;
mod pad;
mod pictures;
mod socket;
mod tape;

use std::any::Any;
use std::fmt;
use std::time::Duration;

use mosaic_abi::Tap;
use mosaic_base::FileId;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture, Str};

pub use mosaic_scene::FileEntry;

pub use location::{Located, LocationCall};
pub use memory::{Files, Memory};
pub use mosaic_abi::NoLocation;
pub use mosaic_abi::Spoken;
pub use mosaic_secrets::{Ask as SecretAsk, Told as SecretTold};
pub use pad::{PadAxes, PadNews};
pub(crate) use pictures::enlarged;
pub use pictures::{
    Converted, PictureCall, PictureFailure, compare_picture, decode_picture, has_same_picture,
    picture_from, picture_of_values,
};
pub use socket::{SocketCall, SocketNews};
pub use tape::{
    Cover, Heard, Seen, Sense, Shot, Shown, Sight, Silence, TapeCall, TapeNews, TapeWhat,
};

use crate::foreign::Name;
use crate::value::Image;
use crate::{Code, Trap, Value};

/// Names an operation that takes time.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct OperationId(pub u64);

/// The world around a program: a shell for programs that people use, or one that only exists in memory for tests.
///
/// None of these run code of the program. What a finished operation gives is reported with
/// [`Runtime::finished`](crate::Runtime::finished), never from inside of [`start`](Self::start).
pub trait Platform: Any {
    /// What the clocks on the wall show at the time 0 of the runtime, in milliseconds since 1970 in UTC.
    fn epoch(&self) -> f64 {
        0.0
    }

    /// How many milliseconds the clocks here are ahead of UTC at a moment.
    fn utc_offset(&self, at: f64) -> f64 {
        let _ = at;
        0.0
    }

    /// A random number from 0 up to but not including 1.
    fn random(&mut self) -> f64;

    /// A secret of so many random bytes, in the signs of an address. Nothing if this world has no good source, and then the program stops.
    fn secret(&mut self, bytes: usize) -> Option<String> {
        let _ = bytes;
        None
    }

    /// Starts something that takes time.
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap>;

    /// The next operation that has finished. For platforms that aren't told when the runtime has time, but asked, like that of tests.
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        None
    }

    /// Nobody waits for this operation any more. Its answer is ignored, if it still comes.
    fn cancel(&mut self, id: OperationId) {
        let _ = id;
    }

    /// A value that was stored under this key, maybe by an earlier run.
    fn stored(&mut self, key: &str) -> Option<Str>;

    /// Stores a value, or removes it.
    fn store(&mut self, key: &str, value: Option<&Str>);

    /// Why the last [`store`](Self::store) didn't work. The runtime asks after each one.
    fn storage_problem(&self) -> Option<StorageProblem> {
        None
    }

    /// Puts text on the clipboard. False if that isn't possible.
    fn copy_text(&mut self, text: &str) -> bool;

    /// Closes a connection of a socket with the code 1000, or gives up connecting. Its number means nothing any more.
    fn close_socket(&mut self, line: i32) {
        let _ = line;
    }

    /// Does something with a player, a short sound or the microphone. What becomes of it is asked for with [`Request::NewsOfTape`].
    fn tape(&mut self, call: TapeCall) {
        let _ = call;
    }

    /// How a gamepad is held now.
    fn pad_axes(&mut self, pad: i32) -> PadAxes {
        let _ = pad;
        PadAxes::default()
    }

    /// Shakes a gamepad for some time in ms, with its heavy and its light motor, each from 0 to 1.
    fn rumble(&mut self, pad: i32, strong: f64, weak: f64, time: f64) {
        let _ = (pad, strong, weak, time);
    }

    /// Opens a port of this computer for `path`, and gives its number. A browser that comes sees `text`. Nothing if that can't be.
    fn open_door(&mut self, path: &str, language: &str, text: &str) -> Option<u16> {
        let _ = (path, language, text);
        None
    }

    /// Closes the port of [`open_door`](Self::open_door).
    fn close_door(&mut self, port: i32) {
        let _ = port;
    }

    /// Closes the connection of a [`Request::Http`] with this number, which means nothing any more.
    fn close_http(&mut self, line: i32) {
        let _ = line;
    }

    /// How many bytes of the body of the [`Request::Http`] with this number have left.
    fn http_left(&mut self, line: i32) -> i32 {
        let _ = line;
        0
    }

    /// Changes the title of a window.
    fn set_title(&mut self, window: u32, title: &str) {
        let _ = (window, title);
    }

    /// Asks for a window of the app to be opened with [`Runtime::open_window`](crate::Runtime::open_window), or brought to the front if it is open.
    /// False where there is only one window. The first one then shows what is in the other.
    fn open_window(&mut self, window: u32) -> bool {
        let _ = window;
        false
    }

    /// Asks for a window to be closed.
    fn close_window(&mut self, window: u32) {
        let _ = window;
    }

    /// Opens an address in the browser.
    fn open_url(&mut self, url: &str) {
        let _ = url;
    }

    /// Gives a short tap that a finger feels, where there is something for it.
    fn tap(&mut self, tap: Tap) {
        let _ = tap;
    }

    /// Takes back the message that was planned with this `id`, or shown: [`Request::Schedule`], and [`Request::Question`], which is answered then.
    fn withdraw(&mut self, id: &str) {
        let _ = id;
    }

    /// `web`, `macos`, `windows`, `linux`, `ios`, `android` or `terminal`.
    fn name(&self) -> &str;

    /// The preferred language of the person, such as `en-US`.
    fn language(&self) -> &str;

    /// Shows a line from `print` to whoever develops the program.
    fn print(&mut self, line: &str);

    /// The name that the program was called by, and its arguments. There are none for a program that isn't for the command line.
    fn arguments(&self) -> Vec<Str> {
        Vec::new()
    }

    /// Whether something is so on the command line: the case of the library's `Fact` with this number.
    fn is_so(&self, fact: u32) -> bool {
        let _ = fact;
        false
    }

    /// Writes to standard output, or to standard error for a complaint. The text has its line breaks. Without a command line, whoever develops
    /// the program sees it.
    fn write(&mut self, text: &str, is_complaint: bool) {
        let _ = is_complaint;
        self.print(text.strip_suffix('\n').unwrap_or(text));
    }

    /// What [`Request::ShowAtPrompt`] shows has its answer, or nobody wants to give one. Its last picture stays.
    fn leave_prompt(&mut self) {}

    /// The program for the command line is done, and has given its code.
    fn finish(&mut self, code: u8) {
        let _ = code;
    }

    /// `matches_picture` in a test: compares what is on the screen with a picture that was approved. `file` has the call. See
    /// [`compare_picture`].
    fn matches_picture(
        &mut self,
        file: FileId,
        name: &str,
        picture: &Pixmap,
    ) -> Result<bool, Trap> {
        let _ = (file, name, picture);
        Err(Trap::new(
            Code::TestOutside,
            "there are no pictures to compare with here",
        ))
    }

    /// A picture that is on the screen, or close to it. Give it here if it is at hand, or later to
    /// [`Runtime::set_picture`](crate::Runtime::set_picture). This makes those that the
    /// program has in memory.
    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        let _ = image;
        made_picture(source)
    }

    /// Nobody shows a [live](Image::Live) picture any more that [`Self::picture`] was asked for. It is asked again before the next one is needed.
    fn unseen(&mut self, image: ImageRef, source: &Image) {
        let _ = (image, source);
    }

    /// Calls a foreign function that isn't `async`. [`crate::foreign`] says what it gets and gives, and has a table for this.
    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        let _ = arguments;
        Err(function.missing(Code::Unsupported))
    }
}

/// A picture that the program has in memory.
fn made_picture(source: &Image) -> Option<Picture> {
    match source {
        Image::Bytes(bytes) => decode_picture(&bytes.to_bytes()),
        Image::Pixels(width, colors) => picture_from(*width, &colors.to_bytes()),
        Image::Values(width, values) => picture_of_values(*width, values),
        Image::Url(_) | Image::Asset(_) => None,
        // Nothing moves here.
        Image::Live(_) => picture_from(16, &[128, 128, 128, 255].repeat(16 * 9)),
    }
}

/// Why a value can't be stored, in the order of the library's `StorageProblem`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StorageProblem {
    /// There is no room.
    Full,
    /// It isn't allowed.
    Refused,
}

impl StorageProblem {
    /// What it means that a file can't be written.
    pub fn of(error: &std::io::Error) -> Self {
        use std::io::ErrorKind::{FileTooLarge, QuotaExceeded, StorageFull};
        match error.kind() {
            StorageFull | QuotaExceeded | FileTooLarge => Self::Full,
            _ => Self::Refused,
        }
    }
}

/// Something that takes time.
#[derive(Clone, PartialEq, Debug)]
pub enum Request {
    /// `http.exchange`. The answer is [`Answer::Http`].
    Http {
        /// `GET`, `POST`, …
        method: &'static str,
        /// The address.
        url: Str,
        /// Names and values.
        headers: Vec<(Str, Str)>,
        /// What is sent. The headers say what it is.
        body: Vec<u8>,
        /// How long to wait, in milliseconds.
        timeout: f64,
        /// Whether an answer that leads elsewhere is followed. If not, it is the answer.
        redirects: bool,
        /// How many bytes of the answer are wanted. The rest can be left out.
        most: usize,
        /// With another number than 0, only what comes in front of the body is the answer, and [`Request::HttpPart`] asks for the rest. A
        /// connection that had this number is closed.
        line: i32,
    },
    /// Waits for the next bytes of the body of an answer. The answer is [`Answer::HttpPart`], and empty at the end.
    HttpPart {
        /// The number of its request.
        line: i32,
        /// The longest silence, in milliseconds.
        timeout: f64,
    },
    /// Reads a file. The answer is [`Answer::Bytes`].
    ReadFile(Str),
    /// Reads a part of a file. The answer is [`Answer::Bytes`], and empty behind the end.
    ReadPart {
        /// Where.
        path: Str,
        /// The first byte. Below 0 it is 0.
        from: i64,
        /// The one behind the last.
        to: i64,
        /// Up to the last line break in it, or up to the next one when there is none.
        whole_lines: bool,
    },
    /// Writes a file. The answer is [`Answer::Done`].
    WriteFile {
        /// Where.
        path: Str,
        /// All of its content.
        data: Vec<u8>,
        /// Without this, a file that is there stays, and the answer is [`FileFailure::AlreadyExists`].
        overwrite: bool,
        /// When this is, in ms since 1970, for files that aren't on a disk.
        time: f64,
    },
    /// Writes at the end of a file, or makes it. The answer is [`Answer::Done`].
    AppendFile {
        /// Where.
        path: Str,
        /// What is new.
        data: Vec<u8>,
        /// As for [`Request::WriteFile`].
        time: f64,
    },
    /// Makes a folder, moves or copies. The answer is [`Answer::Done`]. Nothing is overwritten, but with [`Alteration::Replace`].
    AlterFiles {
        /// Which of these.
        how: Alteration,
        /// The folder that is made, or what is moved or copied.
        from: Str,
        /// Its new place.
        to: Str,
        /// As for [`Request::WriteFile`].
        time: f64,
    },
    /// Removes a file. The answer is [`Answer::Done`].
    RemoveFile(Str),
    /// Waits until somebody else has changed a file. The answer is [`Answer::Changed`]. What the program itself writes isn't a change, and
    /// one between two of these isn't lost: compare with how the file was when the program read or wrote it last.
    FileChanged(Str),
    /// Waits until a file has another size, or was changed at another time. The answer is [`Answer::Changed`].
    FileDiffers(Str, u64, Option<f64>),
    /// The same for a text that is kept, with [`Platform::stored`] and [`Platform::store`].
    StoredChanged(Str),
    /// What is at a path. The answer is [`Answer::Entry`].
    Entry(Str),
    /// What is in a folder, by name. The answer is [`Answer::Entries`].
    Entries(Str),
    /// The path from the top of the disk, with the folders above it. The answer is [`Answer::Bytes`], the path in UTF-8.
    WholePath(Str),
    /// Lets the person choose files. The answer is [`Answer::Files`].
    ChooseFiles {
        /// Endings, or none for all files.
        types: Vec<Str>,
        /// More than one can be chosen.
        many: bool,
    },
    /// Lets the person choose a folder. The answer is [`Answer::Files`] with one or none.
    ChooseFolder,
    /// Lets the person choose where a file with this name is to be. The answer is [`Answer::Files`] with one or none.
    ChoosePlace(Str),
    /// Lets the person choose where to save. The answer is [`Answer::Agreed`].
    SaveAs(Str, Vec<u8>),
    /// Asks whether messages of the system may be shown. The answer is [`Answer::Agreed`].
    AskToNotify,
    /// Fills the screen with a window, or ends that. The answer is [`Answer::Agreed`]: whether it is so now. What the person does
    /// about it comes as [`Input::WindowFull`](mosaic_scene::Input::WindowFull).
    FullScreen {
        /// Which one.
        window: u32,
        /// Or not any more.
        on: bool,
    },
    /// Keeps the screen on until [`Platform::cancel`], while this window can be seen. The answer is [`Answer::NotAwake`], and there only is one if
    /// that isn't possible.
    KeepAwake {
        /// Which one.
        window: u32,
    },
    /// Reads a text aloud, until [`Platform::cancel`]. The answer is [`Answer::Spoken`]. There is one at a time.
    Speak {
        /// What is read.
        text: Str,
        /// The tag of its language: `de`, `en-GB`.
        language: Str,
    },
    /// Shows menus in the bar of the system until [`Platform::cancel`], while this window has the keyboard. The answer is [`Answer::Text`]: the
    /// number of what was chosen, or nothing where there is no such bar.
    MenuChoice {
        /// Which one.
        window: u32,
        /// The view that they belong to: while keys don't get to its commands, nothing can be chosen.
        view: Option<mosaic_scene::NodeId>,
        /// The menus, as `mosaic_shell` reads them.
        menus: Str,
    },
    /// Shows a message of the system. The answer is [`Answer::Agreed`].
    Notify {
        /// First line.
        title: Str,
        /// The rest.
        text: Str,
        /// The place in the program that a click opens, or empty. Whoever runs the program calls `Session::open_place` then.
        to: Str,
    },
    /// Shows a message of the system, in the place of the one with the same `id`, and waits for what somebody does with it. The answer is
    /// [`Answer::Chosen`]. When it is cancelled, the message goes away.
    Question {
        /// First line.
        title: Str,
        /// The rest.
        text: Str,
        /// What is on its buttons, at most three.
        buttons: Vec<Str>,
        /// The place in the program that a click opens before the answer comes, or empty.
        to: Str,
        /// What [`Platform::withdraw`] knows it by, or empty.
        id: Str,
    },
    /// Shows a message of the system at a time, in the place of the one with the same `id`. The answer is [`Answer::Scheduled`], and comes at once.
    Schedule {
        /// First line.
        title: Str,
        /// The rest.
        text: Str,
        /// When, in ms since 1970.
        at: f64,
        /// What [`Platform::withdraw`] knows it by.
        id: Str,
        /// The place in the program that a click opens, or empty.
        to: Str,
    },
    /// Hands something to another app. The answer is [`Answer::Shared`].
    Share {
        /// What.
        text: Str,
        /// Its title, or empty.
        title: Str,
        /// An address, or empty.
        url: Str,
    },
    /// Something about where the device is. The answer is [`Answer::Location`].
    Location(LocationCall),
    /// Reads the clipboard. The answer is [`Answer::Text`].
    ReadClipboard,
    /// Reads the picture on the clipboard as a PNG file. The answer is [`Answer::Bytes`], and any failure means that there is none.
    ReadPicture,
    /// Puts a PNG file on the clipboard. The answer is [`Answer::Agreed`].
    CopyPicture(Vec<u8>),
    /// Reads from standard input what comes next, up to the end of a line. The answer is [`Answer::Text`], and nothing at the end.
    ReadInput,
    /// Shows the second window of the app below the prompt, until [`Platform::leave_prompt`]. The answer is [`Answer::Agreed`], and `false` where
    /// there is no prompt.
    ShowAtPrompt,
    /// Something with a connection of a socket. The answer is [`Answer::Socket`].
    Socket(SocketCall),
    /// What happens next to the player with this number. The answer is [`Answer::Tape`].
    NewsOfTape(i32),
    /// Where this player is. The answer is [`Answer::Place`].
    PlaceOfTape(i32),
    /// What happens next to the recording with this number. The answer is [`Answer::Microphone`].
    NewsOfMicrophone(i32),
    /// What happens next to the camera that was opened with this number. The answer is [`Answer::Camera`].
    NewsOfCamera(i32),
    /// A photo of what that camera sees now. The answer is [`Answer::Photo`].
    Photo(i32),
    /// Waits for what happens next to a gamepad. The answer is [`Answer::Pad`].
    Pad,
    /// Waits for what a browser opens at the port of [`Platform::open_door`]. The answer is [`Answer::Text`], and nothing once it is closed.
    Hear(i32),
    /// Something with a text that the system keeps for the program, under this name. What is asked for is done in this order. The answer is
    /// [`Answer::Secret`].
    Secret(Str, SecretAsk),
    /// Reads the pixels of a picture, or makes a file of them. The answer is [`Answer::Converted`], which [`PictureCall::work`] makes.
    Picture(PictureCall),
    /// Calls an `async` function of a foreign library. The answer is [`Answer::Foreign`].
    Foreign {
        /// Which one.
        function: Name,
        /// What it gets.
        arguments: Vec<Value>,
    },
}

/// The result of a [`Request`].
#[derive(Clone, PartialEq, Debug)]
pub enum Answer {
    /// For [`Request::Http`], also for statuses that say that it failed.
    Http(Result<HttpResponse, HttpFailure>),
    /// For [`Request::HttpPart`].
    HttpPart(Result<Vec<u8>, HttpFailure>),
    /// The content of a file, or the picture on the clipboard.
    Bytes(Result<Vec<u8>, FileFailure>),
    /// Nothing but whether it worked.
    Done(Result<(), FileFailure>),
    /// Somebody else has changed what was waited for.
    Changed,
    /// What is at a path.
    Entry(Result<FileEntry, FileFailure>),
    /// What is in a folder.
    Entries(Result<Vec<FileEntry>, FileFailure>),
    /// Files, folders or places that were chosen.
    Files(Vec<FileEntry>),
    /// Whether it happened, and the person didn't change their mind.
    Agreed(bool),
    /// What became of something that was to be shared.
    Shared(Sharing),
    /// The screen doesn't stay on, or not any longer.
    NotAwake(NotAwake),
    /// What became of a text that was to be read aloud.
    Spoken(Spoken),
    /// Who will show a message at its time.
    Scheduled(Scheduled),
    /// What somebody did with a message.
    Chosen(Chosen),
    /// Text, if there is some.
    Text(Option<Str>),
    /// Where the device is.
    Location(Located),
    /// What has happened to a connection.
    Socket(SocketNews),
    /// What has happened to a player.
    Tape(TapeNews),
    /// A place in a recording, in milliseconds.
    Place(f64),
    /// What has happened to a recording with the microphone.
    Microphone(Heard),
    /// What has happened to the camera.
    Camera(Sight),
    /// A photo, or why there is none.
    Photo(Shot),
    /// What has happened to a gamepad.
    Pad(PadNews),
    /// A text that the system keeps, or what became of it.
    Secret(SecretTold),
    /// The pixels of a picture, or a file.
    Converted(Result<Converted, PictureFailure>),
    /// What a foreign function gave, as for [`Platform::foreign`].
    Foreign(Result<Value, Trap>),
}

/// What [`Request::AlterFiles`] does, in the order of the numbers that the library has for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alteration {
    /// Makes a folder, and those above it.
    MakeFolder,
    /// Gives something another path.
    Move,
    /// Gives it a second one, with everything that is in it.
    Copy,
    /// Gives a file another path in one step, also when another file has it.
    Replace,
}

/// Who shows a message at its time, in the order of the cases of the library's `Scheduled`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scheduled {
    /// The system, also when the program has ended.
    BySystem,
    /// The program, if it still runs.
    WhileRunning,
    /// Nobody.
    Refused,
}

/// What somebody did with a message that asks something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen {
    /// A press on the button at this place.
    Button(u8),
    /// A click on the message itself.
    Opened,
    /// It is gone.
    Closed,
    /// Nobody has seen it.
    Refused,
}

impl Chosen {
    /// The number that the library has for it.
    pub const fn number(self) -> i32 {
        match self {
            Self::Button(place) => place as i32,
            Self::Opened => -1,
            Self::Closed => -2,
            Self::Refused => -3,
        }
    }

    /// The other way round.
    pub fn from_number(number: i32) -> Option<Self> {
        Some(match number {
            -1 => Self::Opened,
            -2 => Self::Closed,
            -3 => Self::Refused,
            place => Self::Button(place.try_into().ok()?),
        })
    }
}

/// Why the screen can't be kept on, in the order of the cases of the library's `NotAwake`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotAwake {
    /// There is nothing here that does it.
    Unsupported,
    /// The system has said no.
    Refused,
}

/// How sharing ended, in the order of the cases of the library's `ShareResult`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sharing {
    /// Another app has it.
    Shared,
    /// It is on the clipboard, because the system has nothing for sharing.
    Copied,
    /// The person changed their mind.
    Cancelled,
}

/// An answer to an HTTP request.
#[derive(Clone, PartialEq, Debug)]
pub struct HttpResponse {
    /// Such as 200.
    pub status: u16,
    /// Names and values.
    pub headers: Vec<(Str, Str)>,
    /// The content.
    pub body: Vec<u8>,
    /// The address that answered, which is another one after redirects.
    pub url: Str,
    /// How long it was under way. Where the time stands still, it is nothing.
    pub took: Duration,
}

/// Why there is no answer to an HTTP request.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HttpFailure {
    /// No connection.
    Offline,
    /// It took too long.
    Timeout,
    /// Anything else, for people.
    Other(String),
}

/// Why something with a file didn't work.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FileFailure {
    /// There is none.
    NotFound,
    /// It isn't allowed.
    Denied,
    /// Something is there, and may not be overwritten.
    AlreadyExists,
    /// Anything else, for people.
    Other(String),
}

/// What only looks like a secret, for places where nobody has one: it is made of ordinary random numbers.
pub fn made_up_secret(bytes: usize, mut random: impl FnMut() -> f64) -> String {
    let data: Vec<u8> = (0..bytes).map(|_| (random() * 256.0) as u8).collect();
    mosaic_secrets::in_address(&data)
}

/// Where a program runs that nobody sees. It has nothing outside: requests that need something stop the program.
#[derive(Default)]
pub struct Nowhere {
    /// What was printed.
    pub printed: Vec<String>,
}

impl fmt::Debug for Nowhere {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Nowhere")
    }
}

impl Platform for Nowhere {
    fn random(&mut self) -> f64 {
        0.5
    }
    fn start(&mut self, _: OperationId, request: Request) -> Result<(), Trap> {
        Err(Trap::new(
            Code::TestOutside,
            format!("{request:?} can't be done here"),
        ))
    }
    fn stored(&mut self, _: &str) -> Option<Str> {
        None
    }
    fn store(&mut self, _: &str, _: Option<&Str>) {}
    fn copy_text(&mut self, _: &str) -> bool {
        false
    }
    fn name(&self) -> &str {
        "web"
    }
    fn language(&self) -> &str {
        "en-US"
    }
    fn print(&mut self, line: &str) {
        self.printed.push(line.to_owned());
    }
}
