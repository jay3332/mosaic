//! Somebody who does with a program in the interpreter what the script of a hidden window says, `crates/mosaic_rt/src/front/script.rs`. Time and
//! frames go by in the same way as there.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::UNIX_EPOCH;

use mosaic_interp::platform::{
    Answer, FileEntry, FileFailure, HttpFailure, Memory, OperationId, Platform, Request, Sharing,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Look, Options, Runtime, Str, Trap};
use mosaic_ir::Program;
use mosaic_paint::{Pixmap, Renderer};
use mosaic_scene::{
    Button, ImageRef, Input, Key, Modifiers, NamedKey, Picture, Point, PointerAction, PointerKind,
    Scene, Size,
};

/// Milliseconds from one frame to the next.
const FRAME: f64 = 16.0;

/// The world of a hidden window: the numbers are those of `Fake` in `mosaic_rt`, the files are those of this machine, and there is no network.
#[derive(Debug)]
struct World {
    memory: Memory,
    offline: Vec<OperationId>,
    files: VecDeque<(OperationId, Answer)>,
    random: u32,
}

impl World {
    fn new() -> Self {
        Self {
            memory: Memory::default(),
            offline: Vec::new(),
            files: VecDeque::new(),
            random: 1,
        }
    }

    /// What is on the disk. A path without a start is one in the folder of the program, which is empty at first: that is what `memory` has.
    fn on_disk(request: &Request) -> Option<Answer> {
        let failed = |error: std::io::Error| match error.kind() {
            ErrorKind::NotFound => FileFailure::NotFound,
            ErrorKind::PermissionDenied => FileFailure::Denied,
            _ => FileFailure::Other(error.to_string()),
        };
        match request {
            Request::ReadFile(path) if path.starts_with('/') => {
                Some(Answer::Bytes(std::fs::read(path.as_str()).map_err(failed)))
            }
            Request::Entries(path) if path.starts_with('/') => {
                let entries = std::fs::read_dir(path.as_str()).map(|all| {
                    let entry = |file: std::fs::DirEntry| {
                        // As in a program: a link that leads nowhere is there too.
                        let place = file.path();
                        let about = (std::fs::metadata(&place))
                            .or_else(|_| std::fs::symlink_metadata(&place))
                            .ok()?;
                        let name = file.file_name().to_string_lossy().into_owned();
                        let since = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                        let (is_folder, size) = (about.is_dir(), about.len());
                        // Folders have no time under a script.
                        let ms =
                            since.as_secs() as f64 * 1e3 + f64::from(since.subsec_nanos()) / 1e6;
                        Some(FileEntry {
                            path: Str::new(&format!("{}/{name}", path.trim_end_matches('/'))),
                            name: Str::new(&name),
                            size: if is_folder { 0 } else { size },
                            changed: (!is_folder).then_some(ms),
                            is_folder,
                        })
                    };
                    let mut all: Vec<_> = all.flatten().filter_map(entry).collect();
                    all.sort_by(|a, b| a.name.cmp(&b.name));
                    all
                });
                Some(Answer::Entries(entries.map_err(failed)))
            }
            _ => None,
        }
    }
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        self.random = (self.random.wrapping_mul(1_664_525)).wrapping_add(1_013_904_223);
        f64::from(self.random) / 4_294_967_296.0
    }
    fn epoch(&self) -> f64 {
        1_700_000_000_000.0
    }
    fn utc_offset(&self, _: f64) -> f64 {
        3_600_000.0
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if matches!(request, Request::Http { .. }) {
            self.offline.push(id);
            return Ok(());
        }
        let answer = match request {
            // Whoever is asked agrees.
            Request::SaveAs(..) | Request::Notify { .. } => Some(Answer::Agreed(true)),
            Request::Share { .. } => Some(Answer::Shared(Sharing::Shared)),
            _ => Self::on_disk(&request),
        };
        if let Some(answer) = answer {
            self.files.push_back((id, answer));
            return Ok(());
        }
        self.memory.start(id, request)
    }
    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        self.memory.picture(image, source)
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        if let Some(id) = self.offline.pop() {
            return Some((id, Answer::Http(Err(HttpFailure::Offline))));
        }
        self.files.pop_front().or_else(|| self.memory.finished())
    }
    fn cancel(&mut self, id: OperationId) {
        self.offline.retain(|other| *other != id);
        self.files.retain(|(other, _)| *other != id);
        self.memory.cancel(id);
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.memory.stored(key)
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.memory.store(key, value);
    }
    fn tape(&mut self, call: mosaic_interp::platform::TapeCall) {
        self.memory.tape(call);
    }
    fn copy_text(&mut self, text: &str) -> bool {
        self.memory.copy_text(text)
    }
    fn set_title(&mut self, window: u32, title: &str) {
        self.memory.set_title(window, title);
    }
    fn close_window(&mut self, window: u32) {
        self.memory.close_window(window);
    }
    fn open_url(&mut self, url: &str) {
        self.memory.open_url(url);
    }
    fn name(&self) -> &str {
        std::env::consts::OS
    }
    fn language(&self) -> &str {
        self.memory.language()
    }
    fn print(&mut self, line: &str) {
        self.memory.print(line);
    }
}

/// The program in its first window.
pub struct Person {
    pub rt: Runtime,
    pub now: f64,
    look: Look,
    next: Option<f64>,
}

impl Person {
    /// Opens the program, which has these files.
    pub fn new(program: &Rc<Program>, size: Size, assets: &[(&'static str, PathBuf)]) -> Self {
        let mut world = World::new();
        let assets = assets.iter();
        world.memory.assets = assets
            .map(|(name, file)| ((*name).to_owned(), file.clone()))
            .collect();
        let look = Look::default();
        let options = Options {
            look,
            step_limit: Some(100_000_000),
            ..Options::default()
        };
        let mut rt = Runtime::new(Rc::clone(program), Box::new(world), options);
        rt.start(None, 0.0);
        let mut this = Self {
            rt,
            now: 0.0,
            look,
            next: Some(0.0),
        };
        if this.window().is_some() {
            this.input(resized(size));
        }
        this
    }

    pub fn window(&self) -> Option<u32> {
        self.rt.windows().next()
    }

    pub fn scene(&mut self) -> Option<&mut Scene> {
        let window = self.window()?;
        Some(self.rt.window_scene(window))
    }

    fn world(&mut self) -> &mut World {
        let world: &mut dyn std::any::Any = self.rt.platform();
        world.downcast_mut().expect("it was given at the start")
    }

    /// The lines that the program has printed since the last time.
    pub fn printed(&mut self) -> Vec<String> {
        std::mem::take(&mut self.world().memory.printed)
    }

    /// The tree of views.
    pub fn dump(&mut self) -> String {
        self.scene()
            .map(|scene| scene.dump(scene.root()))
            .unwrap_or_default()
    }

    /// What the window shows.
    pub fn picture(&mut self) -> Pixmap {
        let Some(scene) = self.scene() else {
            return Pixmap::default();
        };
        let size = scene.window_size();
        let mut picture = Pixmap::new(size.width.round() as u32, size.height.round() as u32);
        let area = picture.bounds();
        scene.paint(&mut Renderer::new().paint(&mut picture, area), area);
        picture
    }

    fn input(&mut self, input: Input) -> bool {
        let Some(window) = self.window() else {
            return false;
        };
        let used = self.rt.input(window, input);
        self.settle();
        used
    }

    /// Makes frames until nothing happens without time.
    fn settle(&mut self) {
        let mut rounds = 0;
        let mut steps = self.rt.steps();
        while let Some(window) = self.window() {
            if self.rt.stopped().is_some() {
                return;
            }
            self.next = self.rt.frame(window, self.now).next;
            let mut has_answers = false;
            while let Some((id, answer)) = self.world().finished() {
                self.rt.finished(id, answer);
                has_answers = true;
            }
            let goes_on = self.next.is_some_and(|next| next <= self.now);
            let now = self.rt.steps();
            if std::mem::replace(&mut steps, now) == now && !has_answers && !goes_on {
                return;
            }
            rounds = if has_answers { 0 } else { rounds + 1 };
            if goes_on && rounds > 1 {
                return;
            }
        }
    }

    fn wait(&mut self, ms: f64) {
        let until = self.now + ms;
        while self.window().is_some() && self.rt.stopped().is_none() {
            let next = [self.next, self.rt.wake_at()].into_iter().flatten();
            let next = next.fold(f64::INFINITY, f64::min);
            let next = if next <= self.now {
                self.now + FRAME
            } else {
                next
            };
            if next > until {
                break;
            }
            self.now = next;
            self.settle();
        }
        self.now = until;
    }

    fn pointer(&mut self, place: &str, action: PointerAction) {
        let position = point(place);
        self.input(Input::Pointer {
            time: self.now,
            action,
            position,
            kind: PointerKind::Mouse,
            id: 0,
            button: Button::Primary,
            pressure: 1.0,
            modifiers: Modifiers::default(),
        });
    }

    /// Does what one line of a script says.
    pub fn step(&mut self, line: &str) {
        let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
        match what {
            "click" => {
                self.pointer(rest, PointerAction::Down);
                self.pointer(rest, PointerAction::Up);
            }
            "press" => self.pointer(rest, PointerAction::Down),
            "release" => self.pointer(rest, PointerAction::Up),
            "hover" => self.pointer(rest, PointerAction::Move),
            "scroll" => {
                let (place, down) = rest.rsplit_once(' ').expect("a place and px");
                self.input(Input::Wheel {
                    time: self.now,
                    position: point(place),
                    delta: Point::new(0.0, down.parse().expect("a number")),
                    precise: true,
                    modifiers: Modifiers::default(),
                });
            }
            "type" => _ = self.input(Input::Text(Str::new(rest))),
            "key" => self.key(rest),
            "wait" => self.wait(rest.parse().expect("a number")),
            "resize" => {
                let (width, height) = rest.split_once('x').expect("800x600");
                let side = |side: &str| side.parse().expect("a number");
                self.input(resized(Size::new(side(width), side(height))));
            }
            "dark" => {
                self.look.dark = rest != "off";
                self.rt.set_look(self.look);
                self.settle();
            }
            "contrast" => {
                self.look.high_contrast = rest != "off";
                self.rt.set_look(self.look);
                self.settle();
            }
            "text_size" => {
                self.look.text_size = mosaic_abi::text_step(rest.parse().expect("a number"));
                self.rt.set_look(self.look);
                self.settle();
            }
            "close" => {
                if let Some(window) = self.window()
                    && self.rt.may_close(window, false)
                {
                    self.rt.close(window);
                }
                self.settle();
            }
            "back" => {
                let key = Key {
                    named: NamedKey::Escape,
                    ..Key::default()
                };
                let time = self.now;
                if !self.input(Input::Key { time, key }) {
                    assert!(self.rt.step_back(), "there is a place before");
                    self.settle();
                }
            }
            "finish" => {}
            _ => panic!("{line}: nobody here can do that"),
        }
        // The program waits for its works after each step.
        while self.window().is_some() && self.rt.stopped().is_none() && self.rt.finish_work() {
            self.settle();
        }
    }

    fn key(&mut self, name: &str) {
        let mut modifiers = Modifiers::default();
        let mut rest = name;
        while let Some((modifier, after)) =
            rest.split_once('+').filter(|(_, after)| !after.is_empty())
        {
            match modifier {
                "shift" => modifiers.shift = true,
                "control" => modifiers.control = true,
                "alt" => modifiers.alt = true,
                _ => panic!("{modifier}"),
            }
            rest = after;
        }
        let named = match rest {
            "enter" => NamedKey::Enter,
            "tab" => NamedKey::Tab,
            "space" => NamedKey::Space,
            "escape" => NamedKey::Escape,
            "backspace" => NamedKey::Backspace,
            "delete" => NamedKey::Delete,
            "up" => NamedKey::Up,
            "down" => NamedKey::Down,
            "left" => NamedKey::Left,
            "right" => NamedKey::Right,
            "home" => NamedKey::Home,
            "end" => NamedKey::End,
            _ => NamedKey::Character,
        };
        let text = match named {
            NamedKey::Character => rest,
            NamedKey::Space => " ",
            _ => "",
        };
        let command = modifiers.control;
        let key = Key {
            named,
            text: Str::new(text),
            base: Str::new(&text.to_lowercase()),
            modifiers,
            repeated: false,
            command,
        };
        let used = self.input(Input::Key {
            time: self.now,
            key: key.clone(),
        });
        if !used && !text.is_empty() && !command && !modifiers.alt {
            self.input(Input::Text(Str::new(text)));
        }
        self.input(Input::KeyUp {
            time: self.now,
            key,
        });
    }
}

fn resized(size: Size) -> Input {
    Input::Resize {
        size,
        scale: 1.0,
        insets: [0.0; 4],
    }
}

fn point(place: &str) -> Point {
    let (x, y) = place.split_once(',').expect("40,260");
    let side = |side: &str| side.parse().expect("a number");
    Point::new(side(x), side(y))
}
