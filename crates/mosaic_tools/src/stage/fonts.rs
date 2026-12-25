//! The fonts in the folder `fonts` of a package, for a program that runs here.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use mosaic_text::{FontData, FontDb};

use crate::workspace::Workspace;

/// The files of fonts among all that belong to a program, and when they were written.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct OwnFonts(Vec<(PathBuf, Option<SystemTime>)>);

impl OwnFonts {
    /// Those of a package, and of the packages that it uses.
    pub fn of(workspace: &Workspace) -> Self {
        let project = workspace.project();
        let fonts = project.fonts().into_iter();
        let places =
            fonts.filter_map(|font| Some((font.name.clone(), project.place_of_asset(&font)?)));
        Self::among(&places.collect())
    }

    /// Finds them by their names in the program.
    pub fn among(places: &HashMap<String, PathBuf>) -> Self {
        let is_font = |name: &str| {
            let name = name.to_ascii_lowercase();
            let endings = [".ttf", ".otf", ".ttc"];
            (name.starts_with("fonts/") || name.contains("/fonts/"))
                && endings.iter().any(|ending| name.ends_with(ending))
        };
        let fonts = places.iter().filter(|(name, _)| is_font(name));
        let mut all: Vec<_> = fonts
            .map(|(_, place)| {
                let info = std::fs::metadata(place).ok();
                (place.clone(), info.and_then(|info| info.modified().ok()))
            })
            .collect();
        all.sort();
        Self(all)
    }

    /// Adds them to others, before which they are used. A terminal shows its own.
    pub fn add_to(&self, fonts: &mut FontDb) {
        if fonts.as_cells().is_some() {
            return;
        }
        for data in self.read() {
            _ = fonts.register(data);
        }
    }

    /// What is in the files that can be read.
    pub fn read(&self) -> Vec<FontData> {
        let all = self.0.iter();
        let all = all.filter_map(|(place, _)| std::fs::read(place).ok());
        all.map(FontData::from).collect()
    }

    /// The same fonts as before, and these.
    pub fn with(self, make: Rc<dyn Fn() -> FontDb>) -> Rc<dyn Fn() -> FontDb> {
        Rc::new(move || {
            let mut fonts = make();
            self.add_to(&mut fonts);
            fonts
        })
    }
}
