//! A question in the middle of a script: it takes a few lines below the prompt, and the answer stays there. It also goes
//! to the standard error output, for the script.
//!
//! ```sh
//! name=$(ask "What is it called?" 3>&1 1>&2 2>&3)
//! ```

mod kit;

use std::ops::Range;

use kit::window::{Program, Window};
use kit::{Look, column, icon, row, string, text};
use mosaic_abi::{Align, EventId, NodeKind, PropId};
use mosaic_scene::{
    ArrangeCx, Canvas, EventData, Host, ImageRef, Key, NamedKey, NodeId, Scene, Size, Value,
};
use mosaic_tui::Options;

#[derive(Default)]
struct Question {
    words: String,
    typed: String,
    /// Where the hint and the field are, and what goes away with the answer.
    field: Option<NodeId>,
    hint: Option<NodeId>,
    is_done: bool,
    is_answered: bool,
}

impl Question {
    /// Leaves only the answer behind.
    fn end(&mut self, scene: &mut Scene, is_answered: bool) {
        self.is_done = true;
        self.is_answered = is_answered;
        scene.focus(None, false);
        if let Some(hint) = self.hint.take() {
            scene.remove(hint);
        }
    }
}

impl Program for Question {
    fn start(&mut self, scene: &mut Scene, look: &'static Look) {
        let page = column()
            .full_width()
            .color(look.text)
            .p(PropId::FocusRing, Value::Color(look.focus))
            .on(EventId::Key)
            .with([
                row().gap(8.0).with([
                    icon("question-mark", 8.0).color(look.focus),
                    text(&self.words).font(700),
                ]),
                row().gap(8.0).align(Align::Start).with([
                    icon("chevron-right", 8.0).color(look.focus),
                    kit::view(NodeKind::TextInput)
                        .grow()
                        .label(&self.words)
                        .named("field")
                        .set(PropId::Value, 0, string(&self.typed))
                        .p(PropId::Placeholder, string("Type your answer"))
                        .p(PropId::PlaceholderColor, Value::Color(look.muted))
                        .p(PropId::SelectionColor, Value::Color(look.selection))
                        .p(PropId::FocusRing, Value::Color(0))
                        .on(EventId::Change)
                        .on(EventId::Submit),
                ]),
                text("Enter to answer, Escape to leave")
                    .color(look.muted)
                    .named("hint"),
            ]);
        let root = scene.root();
        let (_, names) = page.add_to(scene, root);
        (self.field, self.hint) = (Some(names["field"]), Some(names["hint"]));
        scene.focus(self.field, true);
    }

    fn key(&mut self, scene: &mut Scene, key: &Key) -> bool {
        if key.named == NamedKey::Escape {
            self.end(scene, false);
        }
        key.named == NamedKey::Escape
    }

    fn is_done(&self) -> bool {
        self.is_done
    }
}

impl Host for Question {
    fn event(&mut self, scene: &mut Scene, node: NodeId, event: EventId, data: &EventData) -> bool {
        match (event, data) {
            (EventId::Change, EventData::Text(text)) => {
                self.typed = text.to_string();
                scene.set(node, 0, 0, Value::Str(text.clone()));
            }
            (EventId::Submit, _) => self.end(scene, true),
            // It would use every letter, but those are for the field in it.
            (EventId::Key, EventData::Key(key)) => return key.named == NamedKey::Character,
            _ => return false,
        }
        true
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

fn main() -> std::io::Result<()> {
    let words = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "What is your name?".into());
    let options = Options {
        full_screen: false,
        ..Options::default()
    };
    let mut window = Window::new(Question {
        words,
        ..Question::default()
    });
    mosaic_tui::run(options, &mut window)?;
    let Question {
        typed, is_answered, ..
    } = window.program;
    if !is_answered {
        std::process::exit(1);
    }
    eprintln!("{typed}");
    Ok(())
}
