use iced::keyboard::{self, key};
use iced::widget::{button, checkbox, column, container, mouse_area, operation, rich_text, row, scrollable, span, text, text_input};
use iced::{Center, Element, Event, Fill, Subscription, Task, event, mouse};

const EDITOR: &str = "editor";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Filter {
    All,
    Open,
    Done,
}

struct Item {
    text: String,
    done: bool,
}

struct Todo {
    items: Vec<Item>,
    filter: Filter,
    draft: String,
    /// The item that is edited, and its new text.
    editor: Option<(usize, String)>,
}

#[derive(Debug, Clone)]
enum Message {
    Draft(String),
    Add,
    Show(Filter),
    Toggle(usize, bool),
    Edit(usize),
    Edited(String),
    Save,
    Cancel,
    /// The mouse was pressed while an item is edited.
    Pressed,
    /// Whether the editor still has the keyboard.
    Focused(bool),
    Delete(usize),
    ClearDone,
}

impl Todo {
    fn new() -> Self {
        Self { items: Vec::new(), filter: Filter::All, draft: String::new(), editor: None }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Draft(draft) => self.draft = draft,
            Message::Add => {
                let text = self.draft.trim();
                if !text.is_empty() {
                    self.items.push(Item { text: text.to_owned(), done: false });
                    self.draft.clear();
                }
            }
            Message::Show(filter) => self.filter = filter,
            Message::Toggle(index, done) => self.items[index].done = done,
            Message::Edit(index) => {
                self.editor = Some((index, self.items[index].text.clone()));
                return operation::focus(EDITOR);
            }
            Message::Edited(text) => {
                if let Some(editor) = &mut self.editor {
                    editor.1 = text;
                }
            }
            Message::Save => {
                if let Some((index, text)) = self.editor.take() {
                    if text.trim().is_empty() {
                        self.items.remove(index);
                    } else {
                        self.items[index].text = text.trim().to_owned();
                    }
                }
            }
            Message::Pressed => return operation::is_focused(EDITOR).map(Message::Focused),
            Message::Focused(true) => {}
            Message::Cancel | Message::Focused(false) => self.editor = None,
            Message::Delete(index) => {
                self.items.remove(index);
                self.editor = None;
            }
            Message::ClearDone => {
                self.items.retain(|item| !item.done);
                self.editor = None;
            }
        }
        Task::none()
    }

    /// A text field doesn't say when it loses the keyboard, so this looks at what could take it away.
    fn subscription(&self) -> Subscription<Message> {
        if self.editor.is_none() {
            return Subscription::none();
        }
        event::listen_with(|event, _, _| match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Message::Pressed),
            Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(key::Named::Escape), .. }) => Some(Message::Cancel),
            _ => None,
        })
    }

    fn view(&self) -> Element<'_, Message> {
        let filled = !self.draft.trim().is_empty();
        let draft = text_input("What needs doing?", &self.draft).on_input(Message::Draft).on_submit(Message::Add);
        let add = button("Add").on_press_maybe(filled.then_some(Message::Add));
        let filter = |title, filter| {
            let style = if self.filter == filter { button::primary } else { button::secondary };
            button(title).style(style).on_press(Message::Show(filter))
        };
        let open = self.items.iter().filter(|item| !item.done).count();
        let mut shown = self.items.iter().enumerate().filter(|(_, item)| self.filter == Filter::All || item.done == (self.filter == Filter::Done)).peekable();
        let list: Element<_> = if shown.peek().is_none() {
            text("Nothing here").style(text::secondary).into()
        } else {
            column(shown.map(|(index, item)| self.item(index, item))).spacing(8).into()
        };
        let content = column![
            text("To do").size(32),
            row![draft, add].spacing(8),
            row![filter("All", Filter::All), filter("Open", Filter::Open), filter("Done", Filter::Done)].spacing(8),
            text!("{open} left"),
            list,
        ]
        .push((open < self.items.len()).then(|| button("Clear done").on_press(Message::ClearDone)));
        scrollable(container(content.spacing(12).max_width(520)).padding(16).center_x(Fill)).height(Fill).into()
    }

    fn item<'a>(&'a self, index: usize, item: &'a Item) -> Element<'a, Message> {
        if let Some((edited, text)) = &self.editor
            && *edited == index
        {
            return text_input("", text).id(EDITOR).on_input(Message::Edited).on_submit(Message::Save).into();
        }
        // The label of a check box can't be struck through, so this text is one of its own.
        let label: text::Rich<(), _> = rich_text![span(&item.text).strikethrough(item.done)].width(Fill).style(if item.done { text::secondary } else { text::default });
        row![
            checkbox(item.done).on_toggle(move |done| Message::Toggle(index, done)),
            mouse_area(label).on_press(Message::Toggle(index, !item.done)),
            button("Edit").on_press(Message::Edit(index)),
            button("Delete").on_press(Message::Delete(index)),
        ]
        .spacing(8)
        .align_y(Center)
        .into()
    }
}

fn main() -> iced::Result {
    iced::application(Todo::new, Todo::update, Todo::view).subscription(Todo::subscription).title("To do").window_size((800, 600)).run()
}
