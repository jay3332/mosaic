use iced::widget::{button, center, column, row, text};
use iced::{Center, Element};

#[derive(Default)]
struct Counter {
    count: u32,
}

#[derive(Debug, Clone)]
enum Message {
    Less,
    More,
}

impl Counter {
    fn update(&mut self, message: Message) {
        match message {
            Message::Less => self.count -= 1,
            Message::More => self.count += 1,
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let less = button("Less").on_press_maybe((self.count > 0).then_some(Message::Less));
        let more = button("More").on_press(Message::More);
        center(column![text(self.count).size(40), row![less, more].spacing(8)].spacing(16).align_x(Center)).into()
    }
}

fn main() -> iced::Result {
    iced::application(Counter::default, Counter::update, Counter::view).title("Counter").window_size((800, 600)).run()
}
