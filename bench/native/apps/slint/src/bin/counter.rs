slint::slint!(#[edition = "1.19"] export { Counter } from "ui/counter.slint";);

fn main() -> Result<(), slint::PlatformError> {
    Counter::new()?.run()
}
