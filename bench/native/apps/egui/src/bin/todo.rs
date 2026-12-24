use eframe::NativeOptions;
use eframe::egui::{Align, Button, CentralPanel, Checkbox, Key, Layout, RichText, ScrollArea, TextEdit, Ui, ViewportBuilder};

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Open,
    Done,
}

struct Item {
    text: String,
    done: bool,
}

struct Editor {
    index: usize,
    text: String,
    /// Whether the field has been there before, and so has the keyboard.
    shown: bool,
}

struct App {
    items: Vec<Item>,
    filter: Filter,
    draft: String,
    editor: Option<Editor>,
}

/// What happens to the list once all of it was shown.
enum Action {
    Edit(usize),
    Delete(usize),
    Save(usize, String),
    Cancel,
}

impl App {
    fn new() -> Self {
        Self { items: Vec::new(), filter: Filter::All, draft: String::new(), editor: None }
    }

    fn head(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("To do").size(32.0));
        ui.horizontal(|ui| {
            let filled = !self.draft.trim().is_empty();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let clicked = ui.add_enabled(filled, Button::new("Add")).clicked();
                let field = ui.add(TextEdit::singleline(&mut self.draft).hint_text("What needs doing?").desired_width(f32::INFINITY));
                let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if entered {
                    field.request_focus();
                }
                if filled && (clicked || entered) {
                    self.items.push(Item { text: self.draft.trim().to_owned(), done: false });
                    self.draft.clear();
                }
            });
        });
        ui.horizontal(|ui| {
            for (filter, title) in [(Filter::All, "All"), (Filter::Open, "Open"), (Filter::Done, "Done")] {
                ui.selectable_value(&mut self.filter, filter, title);
            }
        });
        ui.label(format!("{} left", self.items.iter().filter(|item| !item.done).count()));
    }

    fn item(&mut self, ui: &mut Ui, index: usize) -> Option<Action> {
        if let Some(editor) = self.editor.as_mut().filter(|editor| editor.index == index) {
            let field = ui.add(TextEdit::singleline(&mut editor.text).desired_width(f32::INFINITY));
            if !editor.shown {
                editor.shown = true;
                field.request_focus();
            } else if field.lost_focus() {
                let entered = ui.input(|input| input.key_pressed(Key::Enter));
                return Some(if entered { Action::Save(index, editor.text.trim().to_owned()) } else { Action::Cancel });
            }
            return None;
        }
        let item = &mut self.items[index];
        let mut action = None;
        ui.horizontal(|ui| {
            let mut text = RichText::new(&item.text);
            if item.done {
                text = text.strikethrough().weak();
            }
            ui.add(Checkbox::new(&mut item.done, text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Delete").clicked() {
                    action = Some(Action::Delete(index));
                }
                if ui.button("Edit").clicked() {
                    action = Some(Action::Edit(index));
                }
            });
        });
        action
    }

    fn list(&mut self, ui: &mut Ui) {
        let filter = self.filter;
        let shown: Vec<usize> = (0..self.items.len()).filter(|&i| filter == Filter::All || self.items[i].done == (filter == Filter::Done)).collect();
        if shown.is_empty() {
            ui.weak("Nothing here");
        }
        let mut action = None;
        for index in shown {
            action = self.item(ui, index).or(action);
        }
        match action {
            Some(Action::Edit(index)) => self.editor = Some(Editor { index, text: self.items[index].text.clone(), shown: false }),
            Some(Action::Save(index, text)) if !text.is_empty() => {
                self.items[index].text = text;
                self.editor = None;
            }
            Some(Action::Delete(index) | Action::Save(index, _)) => {
                self.items.remove(index);
                self.editor = None;
            }
            Some(Action::Cancel) => self.editor = None,
            None => {}
        }
        if self.items.iter().any(|item| item.done) && ui.button("Clear done").clicked() {
            self.items.retain(|item| !item.done);
            self.editor = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        CentralPanel::default().show(ui, |ui| {
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_max_width(520.0);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        self.head(ui);
                        self.list(ui);
                    });
                });
            });
        });
    }
}

fn main() -> eframe::Result {
    let options = NativeOptions { viewport: ViewportBuilder::default().with_inner_size([800.0, 600.0]), ..Default::default() };
    eframe::run_native("To do", options, Box::new(|_| Ok(Box::new(App::new()))))
}
