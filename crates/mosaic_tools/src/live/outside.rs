//! What goes out of a program: requests, stored values, printed lines. For a program that is running it is noted, but only while a tool is
//! there.

use std::cell::RefCell;
use std::rc::Rc;

use mosaic_base::FileId;
use mosaic_interp::foreign::Name;
use mosaic_interp::platform::{
    Alteration, Answer, OperationId, PictureCall, Platform, Request, SocketCall, StorageProblem,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Str, Trap, Value};
use mosaic_live::Happened;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture};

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
        Request::ChooseFiles { .. } => (asked, "files to open".to_owned()),
        Request::ChooseFolder => (asked, "a folder to open".to_owned()),
        Request::ChoosePlace(name) => (asked, format!("a place for {name:?}")),
        Request::SaveAs(..) => (asked, "a place to save a file".to_owned()),
        Request::AskToNotify => (asked, "the permission to show messages".to_owned()),
        Request::KeepAwake { .. } => ("keeps", "the screen on".to_owned()),
        Request::FullScreen { on: true, .. } => (asked, "the full screen".to_owned()),
        Request::FullScreen { on: false, .. } => (asked, "the end of the full screen".to_owned()),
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
        Request::Picture(PictureCall::Decode { data, .. }) => {
            ("read", format!("a picture of {} bytes", data.len()))
        }
        Request::Picture(PictureCall::Encode { .. }) => ("made", "a PNG file".to_owned()),
        Request::ReadClipboard => ("read", "the clipboard".to_owned()),
        Request::ReadInput => ("read", "the input".to_owned()),
        Request::ShowAtPrompt => (asked, "an answer below the prompt".to_owned()),
        Request::Foreign { function, .. } => (
            "called",
            format!("`{}` of {}", function.name, function.source),
        ),
    }
}

/// Notes what a program does to the world outside, while somebody listens.
#[derive(Clone, Default)]
pub struct Trace(Rc<RefCell<Option<Noted>>>);

#[derive(Default)]
struct Noted {
    news: Vec<Happened>,
    /// Requests without an answer yet.
    waiting: Vec<(OperationId, String)>,
}

impl Trace {
    /// Begins to note, or ends that and forgets everything.
    pub fn listen(&self, on: bool) {
        let mut noted = self.0.borrow_mut();
        if noted.is_some() != on {
            *noted = on.then(Noted::default);
        }
    }

    /// What is new since the last time.
    pub fn take(&self) -> Vec<Happened> {
        let mut noted = self.0.borrow_mut();
        let noted = noted.as_mut();
        noted.map_or(Vec::new(), |noted| std::mem::take(&mut noted.news))
    }

    /// Requests that the program has made since somebody listens, and that have no answer yet: `GET https://example.com/people`.
    pub fn waiting(&self) -> Vec<String> {
        let noted = self.0.borrow();
        let waiting = noted.iter().flat_map(|noted| &noted.waiting);
        waiting.map(|(_, what)| what.clone()).collect()
    }

    /// The program has got the answer to a request in another way than through [`Platform::finished`].
    pub fn answered(&self, id: OperationId) {
        if let Some(noted) = &mut *self.0.borrow_mut() {
            noted.waiting.retain(|(other, _)| *other != id);
        }
    }

    fn note(&self, kind: &str, what: impl FnOnce() -> String) {
        if let Some(noted) = &mut *self.0.borrow_mut() {
            noted.news.push(Happened {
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

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if let Some(noted) = &mut *self.trace.0.borrow_mut() {
            let (kind, what) = request_of(&request);
            // Whoever waits for a change waits for ever, and nobody has to wait for that.
            if !matches!(
                request,
                Request::FileChanged(_) | Request::FileDiffers(..) | Request::StoredChanged(_)
            ) {
                noted.waiting.push((id, what.clone()));
            }
            noted.news.push(Happened {
                kind: kind.to_owned(),
                what,
            });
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

    fn close_socket(&mut self, line: i32) {
        self.inner.close_socket(line);
    }

    fn close_http(&mut self, line: i32) {
        self.inner.close_http(line);
    }

    fn close_window(&mut self, window: u32) {
        self.trace.note("closed", || "the window".to_owned());
        self.inner.close_window(window);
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
        self.inner.picture(image, source)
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
                "read the file \"a.txt\"",
                "waits for changes of the file \"a.txt\"",
            ]
        );
        assert_eq!(trace.take(), []);
        assert_eq!(trace.waiting(), ["the file \"a.txt\""]);
        // Listening twice loses nothing.
        trace.listen(true);
        assert_eq!(trace.waiting().len(), 1);
        platform.cancel(OperationId(7));
        assert_eq!(trace.waiting().len(), 0);
        trace.listen(false);
        platform.copy_text("after");
        trace.listen(true);
        assert_eq!(trace.take(), []);
    }
}
