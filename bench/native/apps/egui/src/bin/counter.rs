use eframe::NativeOptions;
use eframe::egui::{Align2, Area, Button, CentralPanel, Id, RichText, ViewportBuilder};

fn main() -> eframe::Result {
    let options = NativeOptions { viewport: ViewportBuilder::default().with_inner_size([800.0, 600.0]), ..Default::default() };
    let mut count = 0;
    eframe::run_ui_native("Counter", options, move |ui, _| {
        CentralPanel::default().show(ui, |ui| {
            Area::new(Id::unique("counter")).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(count.to_string()).size(40.0));
                });
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(count > 0, Button::new("Less")).clicked() {
                        count -= 1;
                    }
                    if ui.button("More").clicked() {
                        count += 1;
                    }
                });
            });
        });
    })
}
