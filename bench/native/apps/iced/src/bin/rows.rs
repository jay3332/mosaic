use iced::widget::{column, container, operation, responsive, row, scrollable, space, text, text_input};
use iced::{Center, Element, Fill, Task};

#[path = "../../../../shared/rows.rs"]
mod shared;
use shared::{Row, rows};

const ROW_HEIGHT: f32 = 32.0;
const LIST: &str = "list";

struct Rows {
    all: Vec<Row>,
    /// Which rows are shown.
    shown: Vec<usize>,
    filter: String,
    /// How far the list is scrolled.
    offset: f32,
}

#[derive(Debug, Clone)]
enum Message {
    Find(String),
    Scrolled(scrollable::Viewport),
}

impl Rows {
    fn new() -> Self {
        let all = rows(10_000);
        Self { shown: (0..all.len()).collect(), all, filter: String::new(), offset: 0.0 }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Find(filter) => {
                let wanted = filter.to_lowercase();
                self.shown = (0..self.all.len()).filter(|&i| self.all[i].label.contains(&wanted)).collect();
                self.filter = filter;
                self.offset = 0.0;
                operation::scroll_to(LIST, scrollable::AbsoluteOffset { x: 0.0, y: 0.0 })
            }
            Message::Scrolled(viewport) => {
                self.offset = viewport.absolute_offset().y;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let head = column![
            text_input("Filter", &self.filter).on_input(Message::Find),
            text!("{} of {}", self.shown.len(), self.all.len()),
        ];
        column![container(head.spacing(8)).padding(16).height(96), responsive(|size| self.list(size.height))].into()
    }

    /// Iced has no list that makes only what can be seen, so this one makes those rows and leaves room for the others.
    fn list(&self, height: f32) -> Element<'_, Message> {
        let first = ((self.offset / ROW_HEIGHT) as usize).min(self.shown.len());
        let last = (first + (height / ROW_HEIGHT).ceil() as usize + 1).min(self.shown.len());
        let rows = self.shown[first..last].iter().map(|&i| {
            let Row { id, label } = &self.all[i];
            row![text(id).width(64).style(text::secondary), text(label)].height(ROW_HEIGHT).padding([0, 16]).align_y(Center).into()
        });
        let content = column![
            space().height(first as f32 * ROW_HEIGHT),
            column(rows),
            space().height((self.shown.len() - last) as f32 * ROW_HEIGHT),
        ];
        scrollable(content.width(Fill)).id(LIST).on_scroll(Message::Scrolled).height(Fill).into()
    }
}

fn main() -> iced::Result {
    iced::application(Rows::new, Rows::update, Rows::view).title("Rows").window_size((800, 600)).run()
}
