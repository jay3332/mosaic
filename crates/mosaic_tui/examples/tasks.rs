//! A list of things to do, made on the scene directly, with what most programs have: a list with a selection, a text
//! field, buttons, a dialog, text that scrolls, and a bar for how much is done.
//!
//! ```sh
//! cargo run --release -p mosaic_tui --example tasks
//! ```
//!
//! With `--crash` it panics when F12 is pressed, and runs out of stack with F11, to see what is left of the terminal.

mod kit;

use std::ops::Range;

use kit::window::{Program, Window};
use kit::{Look, View, boxed, column, icon, row, string, text, view};
use mosaic_abi::{Align, Axis, EventId, Extent, NodeKind, PropId, Role};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Heard, Host, ImageRef, Key, NamedKey, NodeId, Scene, Size, Value,
};
use mosaic_tui::Options;

const NOTES: &str = "Everything about it, in as many lines as it takes.\n\nThis text is longer than its place, so it \
scrolls: with the wheel, or with the arrow keys once it has the focus. The bar at its side shows where it is.\n\n\
Lines are broken between words. Letters may be wide (漢字, かな), combined (e\u{301}, n\u{303}) or pictures (🌱), and \
whatever they are, the ones after them are where they should be.\n\nA terminal only gets what is different from \
before. When this text moves by a line, the terminal moves it by itself, and only the new line is sent.\n\nThe end.";

struct Task {
    name: String,
    done: bool,
    parts: Option<Parts>,
}

/// The row of a task, and what changes in it.
#[derive(Clone, Copy)]
struct Parts {
    row: NodeId,
    mark: NodeId,
    label: NodeId,
}

#[derive(Default)]
struct Views {
    list: Option<NodeId>,
    field: Option<NodeId>,
    add: Option<NodeId>,
    remove: Option<NodeId>,
    title: Option<NodeId>,
    bar: Option<NodeId>,
    count: Option<NodeId>,
    dialog: Option<(NodeId, NodeId, NodeId)>,
}

struct Tasks {
    look: &'static Look,
    tasks: Vec<Task>,
    chosen: usize,
    typed: String,
    views: Views,
    is_done: bool,
    crashes: bool,
}

impl Tasks {
    fn new(crashes: bool) -> Self {
        let names = [
            ("Water the plants", true),
            ("Answer Marta", true),
            ("Book the train to Porto", false),
            ("Fix the bike's back light", false),
            ("Read chapter 7", false),
            ("Buy 牛乳 and bread", false),
        ];
        let task = |(name, done): (&str, bool)| Task {
            name: name.into(),
            done,
            parts: None,
        };
        Self {
            look: &kit::DARK,
            tasks: names.map(task).into(),
            chosen: 2,
            typed: String::new(),
            views: Views::default(),
            is_done: false,
            crashes,
        }
    }

    fn page(&self) -> View {
        let look = self.look;
        let key = |key: &str, what: &str| {
            row()
                .gap(8.0)
                .with([text(key).color(look.focus), text(what).color(look.muted)])
        };
        let list = view(NodeKind::Scroll).grow().with([column()
            .named("list")
            .is(Role::ListBox)
            .label("Tasks")
            .p(PropId::FocusGroup, Value::Enum(Axis::Vertical as u8))]);
        let left = column().grow().full_height().gap(16.0).with([
            row().gap(8.0).align(Align::End).with([
                look.field("field", "New task", &self.typed, "What is there to do?")
                    .grow(),
                look.main_button("Add").named("add"),
            ]),
            list,
        ]);
        let right = column()
            .width(296.0)
            .full_height()
            .border(1.0, look.strong)
            .radius(8.0)
            .with([
                text("").font(700).named("title").pad(8.0, 0.0).short(),
                look.divider().fill(look.strong),
                view(NodeKind::Scroll)
                    .grow()
                    .yes(PropId::Focusable)
                    .with([text(NOTES).color(look.muted).pad(8.0, 0.0)]),
                look.divider().fill(look.strong),
                row().pad(8.0, 0.0).with([
                    boxed().grow(),
                    look.danger_button("Delete…").named("remove"),
                ]),
            ]);
        look.window().pad(16.0, 0.0).with([
            row().height(48.0).gap(16.0).with([
                text("Tasks").font(700),
                look.progress("bar", 0.0).grow(),
                text("").color(look.muted).named("count"),
            ]),
            row()
                .grow()
                .gap(16.0)
                .align(Align::Stretch)
                .with([left, right]),
            row().height(32.0).gap(16.0).align(Align::End).with([
                key("Tab", "Next"),
                key("↑↓", "Choose"),
                key("Space", "Done"),
                key("n", "New"),
                key("d", "Delete"),
                key("q", "Quit"),
            ]),
        ])
    }

    fn add_row(&mut self, scene: &mut Scene, at: usize) {
        let Some(list) = self.views.list else {
            return;
        };
        let look = self.look;
        let task = &mut self.tasks[at];
        let mark = icon("circle", 16.0)
            .set(PropId::Data, 0, circle(task.done))
            .set(PropId::Color, 1, Value::Color(0));
        let label = text(&task.name)
            .grow()
            .short()
            .set(PropId::Strikethrough, 1, Value::Bool(false))
            .set(PropId::Color, 2, Value::Color(look.text));
        let row = look
            .option(false)
            .label(&task.name)
            .on(EventId::Focus)
            .with([mark.named("mark"), label.named("label")]);
        let (node, names) = row.add_to(scene, list);
        task.parts = Some(Parts {
            row: node,
            mark: names["mark"],
            label: names["label"],
        });
        self.update(scene);
    }

    /// Shows what is so now.
    fn update(&mut self, scene: &mut Scene) {
        let look = self.look;
        for (at, task) in self.tasks.iter().enumerate() {
            let Some(Parts { row, mark, label }) = task.parts else {
                continue;
            };
            let chosen = at == self.chosen;
            let color = if task.done { look.muted } else { look.text };
            scene.set(row, 0, 1, Value::Color(if chosen { look.soft } else { 0 }));
            scene.set(row, 0, 2, Value::Bool(chosen));
            scene.set(mark, 0, 0, circle(task.done));
            scene.set(
                mark,
                0,
                1,
                Value::Color(if task.done { look.success } else { look.muted }),
            );
            scene.set(label, 0, 1, Value::Bool(task.done));
            scene.set(label, 0, 2, Value::Color(color));
        }
        let (done, all) = (
            self.tasks.iter().filter(|t| t.done).count(),
            self.tasks.len(),
        );
        let part = done as f32 / all.max(1) as f32;
        let mut set = |node: Option<NodeId>, value| {
            if let Some(node) = node {
                scene.set(node, 0, 0, value);
            }
        };
        set(self.views.bar, Value::Extent(Extent::Ratio(part)));
        set(self.views.count, string(&format!("{done} of {all}")));
        let title = self
            .tasks
            .get(self.chosen)
            .map_or("Nothing to do", |t| &t.name);
        set(self.views.title, string(title));
    }

    fn choose(&mut self, scene: &mut Scene, at: usize) {
        if at < self.tasks.len() {
            self.chosen = at;
            self.update(scene);
        }
    }

    fn add(&mut self, scene: &mut Scene) {
        let name = self.typed.trim().to_owned();
        if name.is_empty() {
            return;
        }
        self.tasks.push(Task {
            name,
            done: false,
            parts: None,
        });
        self.chosen = self.tasks.len() - 1;
        self.add_row(scene, self.chosen);
        self.typed.clear();
        if let Some(field) = self.views.field {
            scene.set(field, 0, 0, string(""));
        }
    }

    fn ask(&mut self, scene: &mut Scene) {
        let Some(task) = self
            .tasks
            .get(self.chosen)
            .filter(|_| self.views.dialog.is_none())
        else {
            return;
        };
        let look = self.look;
        let words = text(&format!("“{}” will be gone for good.", task.name));
        let buttons = vec![
            look.button("Keep it").named("no").yes(PropId::Autofocus),
            look.danger_button("Delete").named("yes"),
        ];
        let dialog = look.dialog("Delete this task?", words, buttons);
        let root = scene.root();
        let (node, names) = dialog.add_to(scene, root);
        self.views.dialog = Some((node, names["yes"], names["no"]));
    }

    fn answer(&mut self, scene: &mut Scene, is_yes: bool) {
        let Some((dialog, ..)) = self.views.dialog.take() else {
            return;
        };
        scene.remove(dialog);
        if is_yes && self.chosen < self.tasks.len() {
            if let Some(parts) = self.tasks.remove(self.chosen).parts {
                scene.remove(parts.row);
            }
            self.chosen = self.chosen.min(self.tasks.len().saturating_sub(1));
            self.update(scene);
        }
        self.focus(scene);
    }

    /// Gives the chosen task the focus.
    fn focus(&self, scene: &mut Scene) {
        let parts = self.tasks.get(self.chosen).and_then(|t| t.parts);
        scene.focus(parts.map(|p| p.row), true);
    }
}

fn circle(done: bool) -> Value {
    let icon = mosaic_scene::Icon {
        name: if done { "circle-check" } else { "circle" }.into(),
        size: 24.0,
        path: kit::CHECK.into(),
        stroke: 2.0,
        fill_rule: mosaic_scene::FillRule::NonZero,
    };
    Value::Icon(std::rc::Rc::new(icon))
}

impl Program for Tasks {
    fn start(&mut self, scene: &mut Scene, look: &'static Look) {
        self.look = look;
        let root = scene.root();
        let (_, names) = self.page().add_to(scene, root);
        let find = |name: &str| Some(names[name]);
        self.views = Views {
            list: find("list"),
            field: find("field"),
            add: find("add"),
            remove: find("remove"),
            title: find("title"),
            bar: find("bar"),
            count: find("count"),
            dialog: None,
        };
        for at in 0..self.tasks.len() {
            self.add_row(scene, at);
        }
        self.focus(scene);
    }

    fn key(&mut self, scene: &mut Scene, key: &Key) -> bool {
        if self.views.dialog.is_some() || key.command {
            return false;
        }
        match (&*key.text, key.named) {
            ("q", _) => self.is_done = true,
            ("d", _) | (_, NamedKey::Delete) => self.ask(scene),
            ("n", _) => scene.focus(self.views.field, true),
            (_, NamedKey::F12) if self.crashes => panic!("this is what was asked for"),
            (_, NamedKey::F11) if self.crashes => self.is_done = sink(1) == 0,
            _ => return false,
        }
        true
    }

    fn is_done(&self) -> bool {
        self.is_done
    }
}

impl Host for Tasks {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        let at = self
            .tasks
            .iter()
            .position(|t| t.parts.is_some_and(|p| p.row == node));
        let node = Some(node);
        match (event, at) {
            (EventId::Focus, Some(at)) => self.choose(scene, at),
            (EventId::Click, Some(at)) => {
                self.tasks[at].done = !self.tasks[at].done;
                self.choose(scene, at);
            }
            (EventId::Click, None) if node == self.views.add => self.add(scene),
            (EventId::Submit, None) => self.add(scene),
            (EventId::Click, None) if node == self.views.remove => self.ask(scene),
            (EventId::Click, None) => {
                let is_yes = self
                    .views
                    .dialog
                    .is_some_and(|(_, yes, _)| Some(yes) == node);
                self.answer(scene, is_yes);
            }
            (EventId::Dismiss, None) => self.answer(scene, false),
            (EventId::Change, None) => {
                if let (EventData::Text(text), Some(field)) = (data, self.views.field) {
                    self.typed = text.to_string();
                    scene.set(field, 0, 0, Value::Str(text.clone()));
                }
            }
            _ => return false,
        }
        true
    }

    fn arrange(&mut self, _: &mut ArrangeCx<'_>, _: NodeId, _: Size) -> Size {
        Size::default()
    }
    fn draw(&mut self, _: NodeId, _: &mut Canvas<'_>, _: Size) {}
    fn resized(&mut self, _: &mut Scene, _: NodeId, _: Size, again: bool) -> Heard {
        Heard::once(again)
    }
    fn items(&mut self, _: &mut Scene, _: NodeId, _: &[Range<u32>]) {}
    fn settle(&mut self, _: &mut Scene, _: f64) {}
    fn mounted(&mut self, _: &mut Scene, _: f64) {}
    fn wake_at(&self) -> Option<f64> {
        None
    }
    fn image_wanted(&mut self, _: &mut Scene, _: ImageRef) {}
}

/// Never comes to an end.
fn sink(depth: u64) -> u64 {
    let room = std::hint::black_box([depth; 64]);
    if room[0] == 0 {
        return 0;
    }
    sink(depth + 1) + room[1]
}

fn main() -> std::io::Result<()> {
    let crashes = std::env::args().any(|a| a == "--crash");
    let options = Options {
        title: "Tasks".into(),
        least: (50, 12),
        ..Options::default()
    };
    mosaic_tui::run(options, Window::new(Tasks::new(crashes)))
}
