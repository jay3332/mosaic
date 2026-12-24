use eframe::NativeOptions;
use eframe::egui::{Align, CentralPanel, Frame, Layout, Margin, Panel, ScrollArea, TextEdit, Ui, Vec2, ViewportBuilder, vec2};

#[path = "../../../../shared/rows.rs"]
mod shared;
use shared::{Row, rows};

const ROW_HEIGHT: f32 = 32.0;

struct App {
    rows: Vec<Row>,
    /// Which rows are shown.
    shown: Vec<usize>,
    filter: String,
}

impl App {
    fn new() -> Self {
        let rows = rows(10_000);
        Self { shown: (0..rows.len()).collect(), rows, filter: String::new() }
    }

    fn find(&mut self) {
        let filter = self.filter.to_lowercase();
        self.shown.clear();
        self.shown.extend((0..self.rows.len()).filter(|&i| self.rows[i].label.contains(&filter)));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let mut list = ScrollArea::vertical().auto_shrink(false);
        let panel = Frame::central_panel(ui.style());
        Panel::top("head").frame(panel.inner_margin(16)).exact_size(96.0).show_separator_line(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let field = ui.add(TextEdit::singleline(&mut self.filter).hint_text("Filter").desired_width(f32::INFINITY));
            if field.changed() {
                self.find();
                list = list.clone().vertical_scroll_offset(0.0);
            }
            ui.label(format!("{} of {}", self.shown.len(), self.rows.len()));
        });
        CentralPanel::default().frame(panel.inner_margin(Margin { left: 16, ..Margin::ZERO })).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            list.show_rows(ui, ROW_HEIGHT, self.shown.len(), |ui, range| {
                for &i in &self.shown[range] {
                    let row = &self.rows[i];
                    ui.horizontal(|ui| {
                        ui.set_height(ROW_HEIGHT);
                        ui.allocate_ui_with_layout(vec2(64.0, ROW_HEIGHT), Layout::left_to_right(Align::Center), |ui| {
                            ui.set_width(64.0);
                            ui.weak(row.id.to_string());
                        });
                        ui.label(&row.label);
                    });
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let options = NativeOptions { viewport: ViewportBuilder::default().with_inner_size([800.0, 600.0]), ..Default::default() };
    eframe::run_native("Rows", options, Box::new(|_| Ok(Box::new(App::new()))))
}
