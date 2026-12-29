//! What programs need from the world around them.
//!
//! The functions of the services in the standard library end here, except for the clock, whose time comes with every call of the
//! [`Runtime`](crate::Runtime).

mod memory;
mod pictures;
mod socket;

use std::any::Any;
use std::fmt;

use mosaic_base::FileId;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture, Str};

pub use memory::{Files, Memory};
pub(crate) use pictures::enlarged;
pub use pictures::{
    compare_picture, decode_picture, has_same_picture, picture_from, picture_of_values,
};
pub use socket::{SocketCall, SocketNews};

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

    /// Changes the title of a window.
    fn set_title(&mut self, window: u32, title: &str) {
        let _ = (window, title);
    }

    /// Asks for a window to be closed.
    fn close_window(&mut self, window: u32) {
        let _ = window;
    }

    /// Opens an address in the browser.
    fn open_url(&mut self, url: &str) {
        let _ = url;
    }

    /// Takes back the message that was planned with this `id`: [`Request::Schedule`].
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
    /// `http.send`. The answer is [`Answer::Http`].
    Http {
        /// `GET`, `POST`, …
        method: &'static str,
        /// The address.
        url: Str,
        /// Names and values.
        headers: Vec<(Str, Str)>,
        /// What is sent.
        body: Str,
        /// How long to wait, in milliseconds.
        timeout: f64,
        /// Whether an answer that leads elsewhere is followed. If not, it is the answer.
        redirects: bool,
    },
    /// Reads a file. The answer is [`Answer::Bytes`].
    ReadFile(Str),
    /// Writes a file. The answer is [`Answer::Done`].
    WriteFile {
        /// Where.
        path: Str,
        /// All of its content.
        data: Vec<u8>,
        /// Without this, a file that is there stays, and the answer is [`FileFailure::AlreadyExists`].
        overwrite: bool,
    },
    /// Removes a file. The answer is [`Answer::Done`].
    RemoveFile(Str),
    /// Waits until somebody else has changed a file. The answer is [`Answer::Changed`]. What the program itself writes isn't a change, and
    /// one between two of these isn't lost: compare with how the file was when the program read or wrote it last.
    FileChanged(Str),
    /// The same for a text that is kept, with [`Platform::stored`] and [`Platform::store`].
    StoredChanged(Str),
    /// Names of what is in a folder. The answer is [`Answer::Names`].
    ListFolder(Str),
    /// Lets the person choose files. The answer is [`Answer::Files`].
    ChooseFiles {
        /// Endings, or none for all files.
        types: Vec<Str>,
        /// More than one can be chosen.
        many: bool,
    },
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
    /// Shows a message of the system. The answer is [`Answer::Agreed`].
    Notify {
        /// First line.
        title: Str,
        /// The rest.
        text: Str,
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
    /// Reads the clipboard. The answer is [`Answer::Text`].
    ReadClipboard,
    /// Reads from standard input what comes next, up to the end of a line. The answer is [`Answer::Text`], and nothing at the end.
    ReadInput,
    /// Shows the second window of the app below the prompt, until [`Platform::leave_prompt`]. The answer is [`Answer::Agreed`], and `false` where
    /// there is no prompt.
    ShowAtPrompt,
    /// Something with a connection of a socket. The answer is [`Answer::Socket`].
    Socket(SocketCall),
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
    /// The content of a file.
    Bytes(Result<Vec<u8>, FileFailure>),
    /// Nothing but whether it worked.
    Done(Result<(), FileFailure>),
    /// Somebody else has changed what was waited for.
    Changed,
    /// Names in a folder.
    Names(Result<Vec<Str>, FileFailure>),
    /// Files that were chosen: names, media types and contents.
    Files(Vec<(Str, Str, Vec<u8>)>),
    /// Whether it happened, and the person didn't change their mind.
    Agreed(bool),
    /// What became of something that was to be shared.
    Shared(Sharing),
    /// The screen doesn't stay on, or not any longer.
    NotAwake(NotAwake),
    /// Who will show a message at its time.
    Scheduled(Scheduled),
    /// Text, if there is some.
    Text(Option<Str>),
    /// What has happened to a connection.
    Socket(SocketNews),
    /// What a foreign function gave, as for [`Platform::foreign`].
    Foreign(Result<Value, Trap>),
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
    pub body: Str,
    /// The address that answered, which is another one after redirects.
    pub url: Str,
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
