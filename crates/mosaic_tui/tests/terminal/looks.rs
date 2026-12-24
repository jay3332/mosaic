//! How views look.

use mosaic_abi::{Align, NodeKind, PropId};

use super::kit::{DARK, boxed, column, icon, row, text, view};
use super::world::World;

#[test]
fn controls() {
    let look = DARK;
    let page = look.window().pad(16.0, 16.0).gap(16.0).with([
        row().gap(8.0).with([
            look.main_button("Save"),
            look.button("Cancel"),
            look.danger_button("Delete"),
            look.button("Disabled").off(true),
        ]),
        row().gap(16.0).align(Align::Start).with([
            look.field("name", "Name", "Ana de Vries", "").grow(),
            look.field("mail", "Mail", "", "ana@example.com").grow(),
        ]),
        look.divider(),
        look.checkbox("Remember me", true),
        look.checkbox("Send news", false),
        look.radio("Once a day", true),
        look.radio("Once a week", false),
        look.switch("Dark colors", true),
        look.switch("Sounds", false),
        look.slider(0.4),
        look.progress("progress", 0.63),
        row().gap(8.0).with([look.badge("New"), look.keys("Ctrl+S"), icon("star", 16.0), icon("nowhere", 16.0)]),
        look.card().with([text("A card").font(600), text("With something in it.").color(look.muted)]),
    ]);
    let mut world = World::show(64, 40, &page);
    let field = world.names["name"];
    world.scene.focus(Some(field), true);
    world.check();
    world.save("controls");
    let _ = (boxed(), column(), view(NodeKind::Box), PropId::Gap);
}
