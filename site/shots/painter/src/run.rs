//! A program that runs in a window that nobody sees.

use std::any::Any;
use std::collections::VecDeque;
use std::path::Path;
use std::rc::Rc;

use mosaic_abi::Role;
use mosaic_base::json::Json;
use mosaic_interp::foreign::Name;
use mosaic_interp::platform::{Answer, Memory, OperationId, Platform, Request};
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::{Look, Options, Trap, Value};
use mosaic_ir::Program;
use mosaic_paint::Pixmap;
use mosaic_scene::{Ask, Input, Point, Scene, Size, Str};
use mosaic_text::FontDb;

use crate::load::LINK;
use crate::{Result, terminal, wrong};

/// The moment at which programs start, unless `--now` says another one: `2026-12-24T09:30:00Z`, a Thursday.
pub const USUAL_NOW: f64 = 1_798_104_600_000.0;

/// What surrounds a program: files, storage and a clipboard in memory, no network, and a clock that starts at a given moment.
struct World {
    memory: Memory,
    /// Milliseconds since 1970.
    now: f64,
    /// The router waits here for links to follow, see [`crate::load::LINK`].
    waiting: Option<OperationId>,
    /// Links that were clicked.
    links: VecDeque<Str>,
}

impl Platform for World {
    fn epoch(&self) -> f64 {
        self.now
    }
    fn random(&mut self) -> f64 {
        self.memory.random()
    }
    fn start(&mut self, id: OperationId, request: Request) -> std::result::Result<(), Trap> {
        if matches!(&request, Request::ReadFile(path) if path.as_str() == LINK) {
            self.waiting = Some(id);
            return Ok(());
        }
        self.memory.start(id, request)
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        if self.waiting.is_some()
            && let Some(link) = self.links.pop_front()
        {
            return Some((
                self.waiting.take()?,
                Answer::Bytes(Ok(link.as_str().as_bytes().to_vec())),
            ));
        }
        self.memory.finished()
    }
    fn cancel(&mut self, id: OperationId) {
        self.waiting.take_if(|waiting| *waiting == id);
        self.memory.cancel(id);
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.memory.stored(key)
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.memory.store(key, value);
    }
    fn copy_text(&mut self, text: &str) -> bool {
        self.memory.copy_text(text)
    }
    fn name(&self) -> &str {
        self.memory.name()
    }
    fn language(&self) -> &str {
        self.memory.language()
    }
    fn print(&mut self, line: &str) {
        println!("the program says: {line}");
    }
    fn foreign(
        &mut self,
        function: &Name,
        arguments: &[Value],
    ) -> std::result::Result<Value, Trap> {
        self.memory.foreign(function, arguments)
    }
}

/// How a window looks from outside.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    /// Device pixels for each px.
    pub scale: f32,
    pub look: Look,
    /// Nothing behind the views.
    pub is_transparent: bool,
    /// As a terminal shows it.
    pub is_terminal: bool,
}

/// What a program finds when it starts.
#[derive(Clone, Debug)]
pub struct Around {
    /// Milliseconds since 1970.
    pub now: f64,
    /// `web`, `terminal`, `macos` and so on.
    pub platform: String,
    /// Paths and contents.
    pub files: Vec<(String, Vec<u8>)>,
}

/// A program in its window.
pub struct Window {
    pub session: Session,
    frame: Frame,
    /// The files that are there, for steps that choose some.
    files: Vec<(String, Vec<u8>)>,
    /// Where text goes, if a field has the focus.
    caret: Option<Point>,
}

impl Frame {
    /// A terminal has only whole cells.
    fn fit(&mut self) {
        if self.is_terminal {
            (self.width, self.height) = terminal::whole_cells(self.width, self.height);
        }
    }
}

/// Inter and JetBrains Mono as always, and the fonts of this computer for characters that they lack, such as Chinese ones.
fn fonts() -> FontDb {
    let mut fonts = FontDb::system();
    fonts.add_bundled();
    fonts
}

impl Window {
    pub fn open(program: &Rc<Program>, mut frame: Frame, around: &Around) -> Result<Self> {
        frame.fit();
        let mut memory = Memory::default();
        memory.name = around.platform.clone();
        for (path, content) in &around.files {
            memory
                .files
                .write(path, content.clone())
                .map_err(|e| format!("{path}: {e:?}"))?;
        }
        let setup = Setup {
            size: Size::new(frame.width, frame.height),
            // A cell is never a part of one, however large the picture is.
            scale: if frame.is_terminal { 1.0 } else { frame.scale },
            look: frame.look,
            // What moves is where it goes to, so that pictures don't depend on when they are taken.
            still: true,
            ..Setup::default()
        };
        let fonts = if frame.is_terminal {
            terminal::fonts
        } else {
            fonts
        };
        let options = Options {
            fonts: Rc::new(fonts),
            ..Options::default()
        };
        let world = World {
            memory,
            now: around.now,
            waiting: None,
            links: VecDeque::new(),
        };
        let session =
            Session::start(program.clone(), Box::new(world), setup, options).map_err(|e| e.0)?;
        let mut window = Self {
            session,
            frame,
            files: around.files.clone(),
            caret: None,
        };
        window.is_running()?;
        window.answer()?;
        Ok(window)
    }

    /// The reason if the program has stopped.
    pub fn is_running(&self) -> Result<()> {
        match self.session.stopped() {
            Some(trap) => wrong(format!("the program has stopped: {trap}")),
            None => Ok(()),
        }
    }

    /// Whether something that is written goes into a field.
    pub fn takes_text(&self) -> bool {
        self.caret.is_some()
    }

    pub fn scene(&mut self) -> &mut Scene {
        self.session.scene()
    }

    pub fn size(&self) -> Size {
        Size::new(self.frame.width, self.frame.height)
    }

    pub fn resize(&mut self, width: f32, height: f32) {
        (self.frame.width, self.frame.height) = (width, height);
        self.frame.fit();
        self.session.resize(self.size());
    }

    /// Lets time pass, in ms.
    pub fn wait(&mut self, ms: f64) -> Result<()> {
        self.session
            .advance(ms)
            .map_err(|trap| format!("the program has stopped: {trap}"))
    }

    /// Prepares which files somebody chooses the next time that the program asks.
    pub fn choose(&mut self, path: &str) -> Result<()> {
        let Some((_, content)) = self.files.iter().find(|(known, _)| known == path) else {
            return wrong(format!(
                "there is no file {path:?} in the folder given with --files"
            ));
        };
        let name = Path::new(path)
            .file_name()
            .map_or(path.into(), |name| name.to_string_lossy());
        let chosen = (Str::new(&name), Str::new(kind_of(path)), content.clone());
        self.world().memory.choose_files(vec![chosen]);
        Ok(())
    }

    fn world(&mut self) -> &mut World {
        let platform: &mut dyn Any = self.session.runtime().platform();
        platform
            .downcast_mut::<World>()
            .expect("it was given at the start")
    }

    /// Does what the views ask of a window: links lead to other places in the app, and the clipboard works.
    pub fn answer(&mut self) -> Result<()> {
        // An answer can lead to the next question.
        for _ in 0..10 {
            let asks = self.scene().take_asks();
            if asks.is_empty() {
                break;
            }
            for ask in asks {
                match ask {
                    Ask::TextInput(field) => self.caret = field.map(|field| field.caret.0),
                    Ask::Copy(text) => self.world().memory.clipboard = Some(text),
                    Ask::Paste => {
                        if let Some(text) = self.world().memory.clipboard.clone() {
                            self.session.input(Input::Paste(text));
                        }
                    }
                    Ask::Open(to) if to.as_str().starts_with('/') => {
                        self.world().links.push_back(to)
                    }
                    Ask::Open(to) => eprintln!("note: this would open {to} in the browser"),
                    Ask::Cursor(_) => {}
                }
            }
            self.wait(0.0)?;
        }
        self.is_running()
    }

    /// How far down the views reach.
    pub fn bottom(&mut self) -> f32 {
        let scene = self.scene();
        let boxes = scene
            .children(scene.root())
            .filter_map(|node| scene.rect(node));
        boxes
            .map(|(at, size)| at.y + size.height)
            .fold(0.0, f32::max)
    }

    pub fn picture(&mut self) -> Pixmap {
        if self.frame.is_terminal {
            let (scale, look) = (self.frame.scale, self.frame.look);
            return terminal::picture(self.session.scene(), scale, look.dark, self.caret);
        }
        if self.frame.is_transparent {
            self.scene().remove_backdrop();
        }
        self.session.picture()
    }

    /// Writes the picture as a PNG file.
    pub fn save(&mut self, path: &Path) -> Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        let png = mosaic_paint::png::encode(&self.picture());
        std::fs::write(path, png).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// What is on the screen, by role and label.
    pub fn list(&mut self) -> String {
        let mut text = String::new();
        let focused = self.scene().focused();
        for item in self.session.items() {
            let role = item.role.name();
            text.push_str(&"  ".repeat(item.depth as usize + 1));
            text.push_str(role);
            if !item.label.is_empty() {
                text.push(':');
                // Long texts are found by how they start, too.
                text.push_str(&item.label.replace('\n', " "));
            }
            if !item.value.is_empty() && item.role != Role::Text {
                text.push_str(&format!(" = {:?}", item.value));
            }
            if item.disabled {
                text.push_str(" (disabled)");
            }
            if focused == Some(item.node) {
                text.push_str(" (focused)");
            }
            text.push('\n');
        }
        text
    }
}

/// The media type of a file, as far as it matters.
fn kind_of(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("json") => "application/json",
        Some("csv") => "text/csv",
        Some("html") => "text/html",
        _ => "text/plain",
    }
}

/// `2026-12-24T09:30:00Z`, or without the time or the seconds, as milliseconds since 1970.
pub fn moment(text: &str) -> Result<f64> {
    let read = || {
        let (date, time) = text.split_once('T').unwrap_or((text, "00:00"));
        let mut parts = date.split('-').map(|part| part.parse::<i64>().ok());
        let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
        let mut parts = time
            .trim_end_matches('Z')
            .split(':')
            .map(|part| part.parse::<f64>().ok());
        let (hour, minute, second) = (
            parts.next()??,
            parts.next()??,
            parts.next().unwrap_or(Some(0.0))?,
        );
        if !(1..=12).contains(&month)
            || !(1..=31).contains(&day)
            || hour >= 24.0
            || minute >= 60.0
            || second >= 60.0
        {
            return None;
        }
        // Days since 1970, counting years from March so that the odd day of leap years is the last one.
        let (years, months) = if month > 2 {
            (year, month - 3)
        } else {
            (year - 1, month + 9)
        };
        let leaps = years.div_euclid(4) - years.div_euclid(100) + years.div_euclid(400);
        let days = years * 365 + leaps + (months * 153 + 2) / 5 + day - 1 - 719_468;
        Some((((days as f64 * 24.0 + hour) * 60.0 + minute) * 60.0 + second) * 1000.0)
    };
    read().ok_or_else(|| format!("{text:?} isn't a moment like 2026-12-24T09:30:00Z"))
}

/// Every file below a folder, with its path from there.
pub fn files_in(folder: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    fn walk(folder: &Path, before: &str, out: &mut Vec<(String, Vec<u8>)>) -> std::io::Result<()> {
        let mut entries = std::fs::read_dir(folder)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = format!("{before}{}", entry.file_name().to_string_lossy());
            if entry.path().is_dir() {
                walk(&entry.path(), &format!("{name}/"), out)?;
            } else {
                out.push((name, std::fs::read(entry.path())?));
            }
        }
        Ok(())
    }
    let mut all = Vec::new();
    walk(folder, "", &mut all).map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(all)
}

/// Every view that has a box, in the order of the tree. `parent` is the number of the one around it.
pub fn boxes(scene: &Scene) -> Vec<Json> {
    use mosaic_abi::{NodeKind, PropId};
    let tree = scene.access_tree();
    let mut out: Vec<Json> = Vec::new();
    let mut work: Vec<_> = scene
        .children(scene.root())
        .map(|node| (node, None))
        .collect();
    work.reverse();
    while let Some((node, parent)) = work.pop() {
        let (Some(kind), Some((at, size))) = (scene.kind(node), scene.rect(node)) else {
            continue;
        };
        let short = |v: f32| Json::from((f64::from(v) * 1000.0).round() / 1000.0);
        let mut line: Vec<(String, Json)> =
            vec![("kind".into(), kind.name().to_lowercase().as_str().into())];
        if let Some(item) = tree.get(node).filter(|item| item.role != Role::None) {
            line.push(("role".into(), item.role.name().into()));
            if !item.label.is_empty() {
                line.push(("label".into(), item.label.as_str().into()));
            }
        }
        if let mosaic_scene::Value::Str(text) = scene.prop(node, PropId::Text)
            && kind == NodeKind::Text
        {
            line.push(("text".into(), text.as_str().into()));
        }
        let number = |prop| match scene.prop(node, prop) {
            mosaic_scene::Value::F32(v) => v,
            _ => 0.0,
        };
        for (name, value) in [
            ("x", at.x),
            ("y", at.y),
            ("width", size.width),
            ("height", size.height),
        ] {
            line.push((name.into(), short(value)));
        }
        let pad = [
            PropId::PadTop,
            PropId::PadEnd,
            PropId::PadBottom,
            PropId::PadStart,
        ]
        .map(number);
        if pad != [0.0; 4] {
            line.push(("pad".into(), Json::Arr(pad.map(short).to_vec())));
        }
        if number(PropId::Gap) != 0.0 {
            line.push(("gap".into(), short(number(PropId::Gap))));
        }
        if let Some(parent) = parent {
            line.push(("parent".into(), Json::from(parent as f64)));
        }
        let own = out.len();
        out.push(Json::Obj(line));
        let children: Vec<_> = scene.children(node).collect();
        work.extend(children.into_iter().rev().map(|child| (child, Some(own))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::moment;

    #[test]
    fn moments() {
        assert_eq!(moment("1970-01-01"), Ok(0.0));
        assert_eq!(moment("2000-03-01T00:00:00Z"), Ok(951_868_800_000.0));
        assert_eq!(moment("2026-12-24T09:30:00Z"), Ok(super::USUAL_NOW));
        assert_eq!(moment("2026-12-24T09:30"), Ok(super::USUAL_NOW));
        assert!(moment("tomorrow").is_err());
        assert!(moment("2026-13-24").is_err());
    }
}
