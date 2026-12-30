//! The components in `cases/`.

use mosaic_ir::{CompId, Program};

/// The hand-made components, by file.
pub const FILES: [(&str, &str); 12] = [
    ("layout", include_str!("../cases/layout.mos")),
    ("text", include_str!("../cases/text.mos")),
    ("conditions", include_str!("../cases/conditions.mos")),
    ("given", include_str!("../cases/given.mos")),
    ("lists", include_str!("../cases/lists.mos")),
    ("meaning", include_str!("../cases/meaning.mos")),
    ("slots", include_str!("../cases/slots.mos")),
    ("themes", include_str!("../cases/themes.mos")),
    ("states", include_str!("../cases/states.mos")),
    ("code", include_str!("../cases/code.mos")),
    ("apps", include_str!("../cases/apps.mos")),
    ("library", include_str!("../cases/library.mos")),
];

/// The components of the source, without those that every source has.
pub fn own_comps(program: &Program) -> Vec<CompId> {
    let comps = program.comps.iter_enumerated();
    let own = comps.filter(|(_, c)| !c.specs.is_empty());
    own.map(|(id, _)| id).collect()
}
