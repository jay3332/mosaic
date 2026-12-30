//! What goes out of a program: requests, stored values, printed lines. For a program that is running it is noted, but only while a tool is
//! there.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_abi::Tap;
use mosaic_base::FileId;
use mosaic_interp::foreign::Name;
use mosaic_interp::platform::{
    Alteration, Answer, LocationCall, OperationId, PadAxes, PictureCall, Platform, Request,
    SecretAsk, SocketCall, StorageProblem, TapeCall,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Str, Trap, Value};
use mosaic_live::Happened;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture};

/// What a component alone asks for with `window.open`.
pub(crate) const OTHER_WINDOW: &str =
    "another window, which only the whole `app` has: name its file instead of a component";

/// What a request is for people.
pub(crate) fn request_of(request: &Request) -> (&'static str, String) {
    let asked = "asked for";
    match request {
        Request::Http { method, url, .. } => (asked, format!("{method} {url}")),
        Request::HttpPart { .. } => ("waits for", "a part of an answer".to_owned()),
        Request::ReadFile(path) => ("read", format!("the file {path:?}")),
        Request::ReadPart { path, from, to, .. } => {
            ("read", format!("the file {path:?} from {from} to {to}"))
        }
        Request::WriteFile { path, data, .. } => {
            ("wrote", format!("the file {path:?}, {} bytes", data.len()))
        }
        Request::AppendFile { path, data, .. } => (
            "wrote",
            format!("{} bytes at the end of the file {path:?}", data.len()),
        ),
        Request::AlterFiles { how, from, to, .. } => match how {
            Alteration::MakeFolder => ("made", format!("the folder {from:?}")),
            Alteration::Move | Alteration::Replace => ("moved", format!("{from:?} to {to:?}")),
            Alteration::Copy => ("copied", format!("{from:?} to {to:?}")),
        },
        Request::FileChanged(path) | Request::FileDiffers(path, ..) => {
            ("waits for", format!("changes of the file {path:?}"))
        }
        Request::StoredChanged(key) => ("waits for", format!("changes of {key:?}")),
        Request::RemoveFile(path) => ("removed", format!("the file {path:?}")),
        Request::Entry(path) => (asked, format!("what is at {path:?}")),
        Request::Entries(path) => (asked, format!("the files in {path:?}")),
        Request::WholePath(path) => (asked, format!("the whole path of {path:?}")),
        Request::ChooseFiles { .. } => (asked, "files to open".to_owned()),
        Request::ChooseFolder => (asked, "a folder to open".to_owned()),
        Request::ChoosePlace(name) => (asked, format!("a place for {name:?}")),
        Request::SaveAs(..) => (asked, "a place to save a file".to_owned()),
        Request::AskToNotify => (asked, "the permission to show messages".to_owned()),
        Request::Location(LocationCall::Allowed { .. }) => (
            asked,
            "the permission to know where the device is".to_owned(),
        ),
        Request::Location(LocationCall::Measured { .. }) => {
            ("waits for", "the place of the device".to_owned())
        }
        Request::MenuChoice { .. } => ("shows", "menus in the bar of the system".to_owned()),
        Request::KeepAwake { .. } => ("keeps", "the screen on".to_owned()),
        Request::Speak { text, language } => ("reads", format!("{text:?} aloud, in {language}")),
        Request::FullScreen { on: true, .. } => (asked, "the full screen".to_owned()),
        Request::FullScreen { on: false, .. } => (asked, "the end of the full screen".to_owned()),
        Request::Question { title, .. } => (asked, format!("with the message {title:?}")),
        Request::Schedule { title, .. } => ("planned", format!("the message {title:?}")),
        Request::Notify { title, .. } => ("showed", format!("the message {title:?} of the system")),
        Request::Share { text, .. } => ("shared", format!("{text:?}")),
        Request::Socket(call) => match call {
            SocketCall::Open { url, .. } => (asked, format!("a connection to {url}")),
            SocketCall::Receive(_) => ("waits for", "a message of a socket".to_owned()),
            SocketCall::Send(_, text) => ("sent", format!("{text:?} to a socket")),
            SocketCall::SendBytes(_, data) => ("sent", format!("{} bytes to a socket", data.len())),
            SocketCall::Online => ("waits for", "the network".to_owned()),
        },
        Request::NewsOfTape(_) => ("waits for", "news of a player".to_owned()),
        Request::PlaceOfTape(_) => (asked, "where a player is".to_owned()),
        Request::NewsOfCamera(_) => ("waits for", "news of the camera".to_owned()),
        Request::Photo(_) => (asked, "a photo".to_owned()),
        Request::NewsOfMicrophone(_) => ("waits for", "news of the microphone".to_owned()),
        Request::Pad => ("waits for", "a gamepad".to_owned()),
        Request::Hear(port) => (
            "waits for",
            format!("a browser at port {port} of this computer"),
        ),
        // Never the text itself.
        Request::Secret(name, ask) => match ask {
            SecretAsk::Get => (asked, format!("the secret {name:?}")),
            SecretAsk::Set(_) => ("kept", format!("the secret {name:?}")),
            SecretAsk::Remove => ("removed", format!("the secret {name:?}")),
        },
        Request::Picture(PictureCall::Decode { data, .. }) => {
            ("read", format!("a picture of {} bytes", data.len()))
        }
        Request::Picture(PictureCall::Encode { .. }) => ("made", "a PNG file".to_owned()),
        Request::ReadClipboard => ("read", "the clipboard".to_owned()),
        Request::ReadPicture => ("read", "the picture on the clipboard".to_owned()),
        Request::CopyPicture(data) => ("copied", format!("a picture of {} bytes", data.len())),
        Request::ReadInput => ("read", "the input".to_owned()),
        Request::ShowAtPrompt => (asked, "an answer below the prompt".to_owned()),
        Request::Foreign { function, .. } => (
            "called",
            format!("`{}` of {}", function.name, function.source),
        ),
    }
}

/// Notes what a program does to the world outside, while somebody listens. What it waits for is known also from before that, because
/// somebody who comes later waits for it too.
#[derive(Clone, Default)]
pub struct Trace(Rc<RefCell<Noted>>);

#[derive(Default)]
struct Noted {
    /// What went out, if somebody listens.
    news: Option<Vec<Happened>>,
    /// Requests without an answer yet.
    waiting: Vec<(OperationId, String)>,
    /// Pictures that are on their way.
    pictures: Vec<(ImageRef, String)>,
}

impl Trace {
    /// Begins to note, or ends that and forgets everything.
    pub fn listen(&self, on: bool) {
        let news = &mut self.0.borrow_mut().news;
        if news.is_some() != on {
            *news = on.then(Vec::new);
        }
    }

    /// What is new since the last time.
    pub fn take(&self) -> Vec<Happened> {
        let news = &mut self.0.borrow_mut().news;
        news.as_mut().map_or(Vec::new(), std::mem::take)
    }

    /// Requests that have no answer yet: `GET https://example.com/people`.
    pub fn waiting(&self) -> Vec<String> {
        let noted = self.0.borrow();
        noted.waiting.iter().map(|(_, what)| what.clone()).collect()
    }

    /// What a request without an answer is for.
    pub fn request(&self, id: OperationId) -> Option<String> {
        let noted = self.0.borrow();
        let request = noted.waiting.iter().find(|(other, _)| *other == id);
        request.map(|(_, what)| what.clone())
    }

    /// Pictures from the network that aren't there yet, by their addresses.
    pub fn pictures(&self) -> Vec<String> {
        let noted = self.0.borrow();
        let pictures = noted.pictures.iter();
        pictures.map(|(_, address)| address.clone()).collect()
    }

    /// The program has got the answer to a request in another way than through [`Platform::finished`].
    pub fn answered(&self, id: OperationId) {
        let waiting = &mut self.0.borrow_mut().waiting;
        waiting.retain(|(other, _)| *other != id);
    }

    /// A component alone wanted another window.
    pub fn lacks_window(&self) {
        self.note("asked for", || OTHER_WINDOW.to_owned());
    }

    /// A picture is there, or can't be had.
    pub fn arrived(&self, image: ImageRef) {
        let pictures = &mut self.0.borrow_mut().pictures;
        pictures.retain(|(other, _)| *other != image);
    }

    /// Another program begins. It waits for nothing yet.
    pub fn anew(&self) {
        self.0.borrow_mut().waiting.clear();
        self.forget_pictures();
    }

    /// Pictures that are on their way won't come any more. The program asks for them again.
    pub fn forget_pictures(&self) {
        self.0.borrow_mut().pictures.clear();
    }

    fn note(&self, kind: &str, what: impl FnOnce() -> String) {
        if let Some(news) = &mut self.0.borrow_mut().news {
            news.push(Happened {
                kind: kind.to_owned(),
                what: what(),
            });
        }
    }
}

/// Passes everything on to another platform, and notes what goes out.
pub struct Watched<P> {
    inner: P,
    trace: Trace,
}

impl<P> Watched<P> {
    /// What goes out to `inner` is in `trace`.
    pub fn new(inner: P, trace: Trace) -> Self {
        Self { inner, trace }
    }
}

impl<P: Platform> Platform for Watched<P> {
    fn epoch(&self) -> f64 {
        self.inner.epoch()
    }

    fn utc_offset(&self, at: f64) -> f64 {
        self.inner.utc_offset(at)
    }

    fn random(&mut self) -> f64 {
        self.inner.random()
    }

    fn secret(&mut self, bytes: usize) -> Option<String> {
        self.inner.secret(bytes)
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let (kind, what) = request_of(&request);
        self.trace.note(kind, || what.clone());
        // Whoever waits for a change waits for ever, and nobody has to wait for that.
        if !matches!(
            request,
            Request::FileChanged(_)
                | Request::FileDiffers(..)
                | Request::StoredChanged(_)
                | Request::Pad
                | Request::Hear(_)
        ) {
            self.trace.0.borrow_mut().waiting.push((id, what));
        }
        self.inner.start(id, request)
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        let (id, answer) = self.inner.finished()?;
        self.trace.answered(id);
        Some((id, answer))
    }

    fn cancel(&mut self, id: OperationId) {
        self.trace.answered(id);
        self.inner.cancel(id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.inner.stored(key)
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        match value {
            Some(value) => self.trace.note("stored", || format!("{key:?} = {value}")),
            None => self
                .trace
                .note("removed from storage", || format!("{key:?}")),
        }
        self.inner.store(key, value);
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.inner.storage_problem()
    }

    fn copy_text(&mut self, text: &str) -> bool {
        self.trace.note("copied", || format!("{text:?}"));
        self.inner.copy_text(text)
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.trace.note("title", || format!("{title:?}"));
        self.inner.set_title(window, title);
    }

    fn open_door(&mut self, path: &str, language: &str, text: &str) -> Option<u16> {
        let port = self.inner.open_door(path, language, text);
        if let Some(port) = port {
            let what = || format!("at port {port} of this computer for {path}");
            self.trace.note("listens", what);
        }
        port
    }

    fn close_door(&mut self, port: i32) {
        self.inner.close_door(port);
    }

    fn tape(&mut self, call: TapeCall) {
        match &call {
            TapeCall::Load { address, .. } if !address.is_empty() => {
                self.trace.note("plays", || format!("{address:?}"));
            }
            TapeCall::Begin { address, .. } => {
                self.trace.note("sounded", || format!("{address:?}"));
            }
            TapeCall::Record(..) => self
                .trace
                .note("records", || "with the microphone".to_owned()),
            _ => {}
        }
        self.inner.tape(call);
    }

    fn close_socket(&mut self, line: i32) {
        self.inner.close_socket(line);
    }

    fn close_http(&mut self, line: i32) {
        self.inner.close_http(line);
    }

    fn pad_axes(&mut self, pad: i32) -> PadAxes {
        self.inner.pad_axes(pad)
    }

    fn rumble(&mut self, pad: i32, strong: f64, weak: f64, time: f64) {
        self.inner.rumble(pad, strong, weak, time);
    }

    fn http_left(&mut self, line: i32) -> i32 {
        self.inner.http_left(line)
    }

    fn open_window(&mut self, window: u32) -> bool {
        self.inner.open_window(window)
    }

    fn close_window(&mut self, window: u32) {
        self.trace.note("closed", || "the window".to_owned());
        self.inner.close_window(window);
    }

    fn tap(&mut self, tap: Tap) {
        self.trace.note("tapped", || tap.name().to_owned());
        self.inner.tap(tap);
    }

    fn open_url(&mut self, url: &str) {
        self.trace.note("opened", || url.to_owned());
        self.inner.open_url(url);
    }

    fn withdraw(&mut self, id: &str) {
        self.trace
            .note("took back", || format!("the message {id:?}"));
        self.inner.withdraw(id);
    }

    fn name(&self) -> &str {
        self.inner.name()
    }

    fn language(&self) -> &str {
        self.inner.language()
    }

    fn print(&mut self, line: &str) {
        for line in line.split('\n') {
            self.trace.note("printed", || line.to_owned());
        }
        self.inner.print(line);
    }

    fn arguments(&self) -> Vec<Str> {
        self.inner.arguments()
    }

    fn is_so(&self, fact: u32) -> bool {
        self.inner.is_so(fact)
    }

    fn write(&mut self, text: &str, is_complaint: bool) {
        for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
            self.trace.note("wrote", || line.to_owned());
        }
        self.inner.write(text, is_complaint);
    }

    fn finish(&mut self, code: u8) {
        self.trace.note("ended", || format!("with the code {code}"));
        self.inner.finish(code);
    }

    fn matches_picture(
        &mut self,
        file: FileId,
        name: &str,
        picture: &Pixmap,
    ) -> Result<bool, Trap> {
        self.inner.matches_picture(file, name, picture)
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        let picture = self.inner.picture(image, source);
        if let (None, Image::Url(address)) = (&picture, source) {
            let address = address.to_string();
            self.trace.0.borrow_mut().pictures.push((image, address));
        }
        picture
    }

    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        self.inner.foreign(function, arguments)
    }
}

#[cfg(test)]
mod tests {
    use mosaic_interp::platform::Memory;

    use super::*;

    #[test]
    fn what_goes_out_is_noted_while_somebody_listens() {
        let trace = Trace::default();
        let mut platform = Watched::new(Memory::default(), trace.clone());
        platform.copy_text("before");
        assert_eq!(trace.take(), []);
        trace.listen(true);
        platform.copy_text("a");
        platform.store("name", Some(&Str::new("\"Ana\"")));
        platform.store("name", None);
        platform.print("one\ntwo");
        platform.tap(Tap::Success);
        assert_eq!(platform.inner.tapped, [Tap::Success]);
        let request = Request::ReadFile(Str::new("a.txt"));
        platform.start(OperationId(7), request).expect("it starts");
        let request = Request::FileChanged(Str::new("a.txt"));
        platform.start(OperationId(8), request).expect("it starts");
        let news = trace.take().into_iter();
        let news: Vec<_> = news
            .map(|one| format!("{} {}", one.kind, one.what))
            .collect();
        assert_eq!(
            news,
            [
                "copied \"a\"",
                "stored \"name\" = \"Ana\"",
                "removed from storage \"name\"",
                "printed one",
                "printed two",
                "tapped success",
                "read the file \"a.txt\"",
                "waits for changes of the file \"a.txt\"",
            ]
        );
        assert_eq!(trace.take(), []);
        assert_eq!(trace.waiting(), ["the file \"a.txt\""]);
        assert_eq!(trace.request(OperationId(7)), trace.waiting().pop());
        assert_eq!(trace.request(OperationId(8)), None);
        // Listening twice loses nothing.
        platform.copy_text("a");
        trace.listen(true);
        assert_eq!(trace.take().len(), 1);
        platform.cancel(OperationId(7));
        assert_eq!(trace.waiting().len(), 0);
        trace.listen(false);
        platform.copy_text("after");
        trace.listen(true);
        assert_eq!(trace.take(), []);
    }

    /// Whoever comes later has to know what the program waits for.
    #[test]
    fn what_a_program_waits_for_is_always_known() {
        let trace = Trace::default();
        let mut platform = Watched::new(Memory::default(), trace.clone());
        let request = Request::ReadFile(Str::new("a.txt"));
        platform.start(OperationId(7), request).expect("it starts");
        let image = ImageRef(3);
        let address = Image::Url(Str::new("https://example.com/a.png"));
        assert!(platform.picture(image, &address).is_none());
        trace.listen(true);
        assert_eq!(trace.waiting(), ["the file \"a.txt\""]);
        assert_eq!(trace.pictures(), ["https://example.com/a.png"]);
        trace.arrived(image);
        assert!(trace.pictures().is_empty());
        platform.picture(image, &address);
        trace.anew();
        assert!(trace.waiting().is_empty() && trace.pictures().is_empty());
    }
}
