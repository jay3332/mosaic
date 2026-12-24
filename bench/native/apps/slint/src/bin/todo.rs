use std::cell::Cell;
use std::rc::Rc;

use slint::{ComponentHandle, FilterModel, Model, ModelRc, VecModel, Weak};

slint::slint!(#[edition = "1.19"] export { Todo, Item, Filter } from "ui/todo.slint";);

type Accepts = Box<dyn Fn(&Item) -> bool>;

struct App {
    window: Weak<Todo>,
    items: Rc<VecModel<Item>>,
    shown: Rc<FilterModel<Rc<VecModel<Item>>, Accepts>>,
    filter: Rc<Cell<Filter>>,
}

impl App {
    fn new(window: &Todo) -> Self {
        let items = Rc::new(VecModel::default());
        let filter = Rc::new(Cell::new(Filter::All));
        let accepts: Accepts = Box::new({
            let filter = filter.clone();
            move |item| match filter.get() {
                Filter::All => true,
                Filter::Open => !item.done,
                Filter::Done => item.done,
            }
        });
        Self { window: window.as_weak(), shown: Rc::new(FilterModel::new(items.clone(), accepts)), items, filter }
    }

    fn count(&self) {
        let done = self.items.iter().filter(|item| item.done).count();
        let window = self.window.unwrap();
        window.set_open((self.items.row_count() - done) as i32);
        window.set_done(done as i32);
    }

    fn add(&self, text: &str) {
        self.items.push(Item { text: text.trim().into(), done: false });
        self.count();
    }

    fn show(&self, filter: Filter) {
        self.filter.set(filter);
        self.shown.reset();
    }

    fn toggle(&self, shown: i32) {
        let index = self.shown.unfiltered_row(shown as usize);
        let mut item = self.items.row_data(index).unwrap();
        item.done = !item.done;
        self.items.set_row_data(index, item);
        self.count();
    }

    fn save(&self, shown: i32, text: &str) {
        if text.trim().is_empty() {
            return self.remove(shown);
        }
        let index = self.shown.unfiltered_row(shown as usize);
        let item = self.items.row_data(index).unwrap();
        self.items.set_row_data(index, Item { text: text.trim().into(), ..item });
    }

    fn remove(&self, shown: i32) {
        self.items.remove(self.shown.unfiltered_row(shown as usize));
        self.count();
    }

    fn clear_done(&self) {
        for index in (0..self.items.row_count()).rev() {
            if self.items.row_data(index).unwrap().done {
                self.items.remove(index);
            }
        }
        self.count();
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let window = Todo::new()?;
    let app = Rc::new(App::new(&window));
    window.set_items(ModelRc::from(app.shown.clone()));
    window.on_is_blank(|text| text.trim().is_empty());
    window.on_add({
        let app = app.clone();
        move |text| app.add(text.as_str())
    });
    window.on_show({
        let app = app.clone();
        move |filter| app.show(filter)
    });
    window.on_toggle({
        let app = app.clone();
        move |item| app.toggle(item)
    });
    window.on_save({
        let app = app.clone();
        move |item, text| app.save(item, text.as_str())
    });
    window.on_remove({
        let app = app.clone();
        move |item| app.remove(item)
    });
    window.on_clear_done(move || app.clear_done());
    window.run()
}
