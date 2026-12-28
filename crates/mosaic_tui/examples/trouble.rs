//! Gets into every kind of trouble that a program can have in a terminal, for the tests, and shows which keys arrive.
//!
//! ```sh
//! cargo run -p mosaic_tui --example trouble [-- --lines]
//! ```
//!
//! `t` panics in another thread, `c` in this one and goes on, `w` lets two threads wake it many times, `a` changes every
//! letter in every frame, `e` begins a frame that only ends with Ctrl+C, and `q` ends it. Then it tells what is left.

mod kit;

use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use kit::{DARK, column, string, text};
use mosaic_abi::{EventId, PropId};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Host, ImageRef, Input, NamedKey, NodeId, Scene, Size,
};
use mosaic_tui::{App, Event, Notice, Options, Shell, Target};

/// Lines that change when it is busy.
const LINES: usize = 60;
/// How often each of the two threads wakes it.
const WAKES: u32 = 20_000;
/// When a frame that should have no end gives up.
const LONG: Duration = Duration::from_secs(20);

struct Nobody;

impl Host for Nobody {
    fn event(&mut self, _: &mut Scene, _: NodeId, _: EventId, _: &EventData) -> bool {
        false
    }
    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: usize, _: Size) {}
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
    fn image_wanted(&mut self, _: &mut Scene, _: ImageRef) {}
}

struct Trouble {
    scene: Option<Scene>,
    /// What it says, and the lines that are only there when it is busy.
    says: Vec<NodeId>,
    keys: Vec<String>,
    count: u32,
    frames: u32,
    is_busy: bool,
    /// How the frame without an end has ended.
    endless: Option<&'static str>,
    is_small: bool,
    messages: (Sender<u32>, Receiver<u32>),
}

impl Trouble {
    fn say(&mut self, line: usize, what: &str) {
        if let (Some(scene), Some(node)) = (&mut self.scene, self.says.get(line)) {
            scene.set(*node, 0, 0, string(what));
        }
    }

    fn key(&mut self, cx: &mut Shell, key: &mosaic_scene::Key) {
        let held = key.modifiers;
        let mut name = String::new();
        for (on, what) in [
            (held.control, "ctrl+"),
            (held.alt, "alt+"),
            (held.shift, "shift+"),
            (held.meta, "meta+"),
        ] {
            name.push_str(if on { what } else { "" });
        }
        match key.named {
            NamedKey::Character => name.push_str(&key.text),
            named => name.push_str(&format!("{named:?}")),
        }
        self.keys.push(name);
        let last = self.keys.len().saturating_sub(8);
        let keys = format!("keys: {}", self.keys[last..].join(" "));
        self.say(1, &keys);
        match &*key.text {
            "q" => cx.quit(),
            "a" => self.is_busy = !self.is_busy,
            "e" => self.endless = Some(""),
            "c" if !held.control => {
                let result = catch_unwind(|| panic!("caught in the same thread"));
                self.say(
                    2,
                    if result.is_err() {
                        "went on"
                    } else {
                        "nothing"
                    },
                );
            }
            "t" => {
                let waker = cx.waker();
                std::thread::spawn(move || {
                    let result = catch_unwind(AssertUnwindSafe(|| panic!("in another thread")));
                    // The program isn't told: the terminal has to look right anyway.
                    drop((result, waker));
                });
            }
            "w" => {
                for _ in 0..2 {
                    let (sender, waker) = (self.messages.0.clone(), cx.waker());
                    std::thread::spawn(move || {
                        for _ in 0..WAKES {
                            let _ = sender.send(1);
                            waker.wake();
                        }
                    });
                }
            }
            _ => {}
        }
    }
}

impl App for Trouble {
    fn start(&mut self, cx: &mut Shell) {
        let mut scene = Scene::new(cx.fonts());
        scene.set_reduced_motion(true);
        let count = if self.is_small { 4 } else { LINES };
        let lines = (0..count).map(|n| {
            text(match n {
                0 => "ready for trouble",
                1 => "keys:",
                _ => "",
            })
            .named(&n.to_string())
        });
        let page = column()
            .full_width()
            .p(PropId::Color, mosaic_scene::Value::Color(DARK.text))
            .with(lines);
        let root = scene.root();
        let (_, names) = page.add_to(&mut scene, root);
        self.says = (0..count).map(|n| names[&*n.to_string()]).collect();
        self.scene = Some(scene);
    }

    fn event(&mut self, cx: &mut Shell, event: Event) -> bool {
        cx.request_frame();
        match event {
            Event::CloseRequested => cx.quit(),
            Event::Input(Input::Key { key, .. }) => {
                self.key(cx, &key);
                return !key.command;
            }
            Event::Input(Input::Paste(text)) => {
                let text = format!("pasted: {text:?}");
                self.say(2, &text);
            }
            Event::Input(input) => {
                if let Some(scene) = &mut self.scene {
                    return scene.input(input, &mut Nobody);
                }
            }
        }
        true
    }

    fn frame(&mut self, cx: &mut Shell, mut target: Target<'_>) {
        if self.endless == Some("") {
            let (since, waker) = (Instant::now(), cx.waker());
            let is_stopped = || waker.is_interrupted();
            while !is_stopped() && since.elapsed() < LONG {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.endless = Some(match is_stopped() {
                true => "somebody has stopped it, ",
                false => "nobody has stopped it, ",
            });
        }
        if self.is_busy {
            self.frames += 1;
            for line in 3..self.says.len() {
                // Nothing that could be repeated or left out.
                let start = (self.frames as usize * 7 + line * 13) % 26;
                let letters = (0..60).map(|n| char::from(b'a' + ((start + n * 5) % 26) as u8));
                let words = format!("frame {} {}", self.frames, letters.collect::<String>());
                self.say(line, &words);
            }
            cx.request_frame();
        }
        if let Some(scene) = &mut self.scene {
            let frame = scene.frame(target.time, &mut Nobody);
            target.show(scene, &frame);
        }
    }

    fn wake(&mut self, cx: &mut Shell) {
        self.count += self.messages.1.try_iter().sum::<u32>();
        let count = format!("{} messages", self.count);
        self.say(2, &count);
        cx.request_frame();
    }

    fn notice(&mut self, cx: &mut Shell, notice: Notice) {
        if notice == Notice::Resumed {
            self.say(2, "resumed");
        }
        cx.request_frame();
    }
}

fn main() -> std::io::Result<()> {
    let is_small = std::env::args().any(|a| a == "--lines");
    let options = Options {
        full_screen: !is_small,
        title: "Trouble".into(),
        ..Options::default()
    };
    let mut trouble = Trouble {
        scene: None,
        says: Vec::new(),
        keys: Vec::new(),
        count: 0,
        frames: 0,
        is_busy: false,
        endless: None,
        is_small,
        messages: channel(),
    };
    mosaic_tui::run(options, &mut trouble)?;
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let ignored = status.lines().find(|l| l.starts_with("SigIgn"));
    let ignored = ignored.unwrap_or("nothing known").replace('\t', " ");
    let endless = trouble.endless.unwrap_or("");
    println!("{endless}{} frames, {ignored}", trouble.frames);
    Ok(())
}
