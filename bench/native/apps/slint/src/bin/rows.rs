use std::cell::RefCell;
use std::rc::Rc;

use slint::{ComponentHandle, FilterModel, ModelRc, VecModel};

#[path = "../../../../shared/rows.rs"]
mod shared;

slint::slint!(#[edition = "1.19"] export { Rows, Row } from "ui/rows.slint";);

fn main() -> Result<(), slint::PlatformError> {
    let rows: Vec<Row> = shared::rows(10_000).into_iter().map(|row| Row { id: row.id as i32, label: row.label.into() }).collect();
    let window = Rows::new()?;
    window.set_total(rows.len() as i32);

    let filter = Rc::new(RefCell::new(String::new()));
    let shown = Rc::new(FilterModel::new(VecModel::from(rows), {
        let filter = filter.clone();
        move |row| row.label.contains(filter.borrow().as_str())
    }));
    window.set_rows(ModelRc::from(shown.clone()));
    window.on_find(move |text| {
        *filter.borrow_mut() = text.to_lowercase();
        shown.reset();
    });
    window.run()
}
