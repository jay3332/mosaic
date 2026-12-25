//! The fonts in the folder `fonts` of a package, for a program that runs here.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::SystemTime;

use mosaic_text::{FontData, FontDb};

use crate::fonts::open;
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
            let endings = [".ttf", ".otf", ".ttc", ".woff2"];
            (name.starts_with("fonts/") || name.contains("/fonts/"))
                && endings.iter().any(|ending| name.ends_with(ending))
        };
        // If two packages have the same font, that of the program itself is used, which is the first. All others have the name of their package
        // before their folder.
        let fonts = places.iter().filter(|(name, _)| is_font(name));
        let mut fonts: Vec<_> = fonts
            .map(|(name, place)| (!name.starts_with("fonts/"), name, place))
            .collect();
        fonts.sort();
        let fonts = fonts.into_iter().map(|(_, _, place)| {
            let info = std::fs::metadata(place).ok();
            (place.clone(), info.and_then(|info| info.modified().ok()))
        });
        let all = fonts.collect();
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

    /// What is in the files that can be read, as systems have it: WOFF2 is unpacked.
    pub fn read(&self) -> Vec<FontData> {
        // There are no files in the browser, and what unpacks them would be a part of the playground.
        if cfg!(target_family = "wasm") {
            return Vec::new();
        }
        let all = self.0.iter();
        let all = all.filter_map(|(place, _)| open(place).ok());
        all.map(|(data, _)| FontData::from_shared(data)).collect()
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
