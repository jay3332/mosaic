//! `mosaic docs std` and `mosaic docs std.ui`: the public modules of the library, with what each of them exports.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::library::{Home, MODULES, Public, homes, name_in};

use crate::declarations::{Declaration, Kind, first_sentence};
use crate::style::{Style, prose, table};

use super::Library;

/// A module of the library by its path, or `None` for all of them.
pub(super) type Which = Option<&'static Public>;

impl Library<'_> {
    /// Whether a question is about the modules, as long as files don't know the whole library anyway.
    pub(super) fn module_named(&self, question: &str) -> Option<Which> {
        if !self.project.has_small_prelude() {
            return None;
        }
        if question == "std" {
            return Some(None);
        }
        let module = MODULES.iter().find(|module| module.path() == question)?;
        Some(Some(module))
    }

    /// What a module exports, by the names in it.
    fn exports(&self, module: &Public) -> Vec<(&str, &Declaration)> {
        let mut found = Vec::new();
        for page in self.pages.iter().filter(|page| page.package.is_none()) {
            // Functions of some modules are shown with the module in front: `json.encode`.
            let (_, name) = page.name.rsplit_once('.').unwrap_or(("", &page.name));
            let declared = page.declarations.iter().find(|d| {
                let is_here = match self.project.import_path(name, d.file, d.file) {
                    Some(path) => path == module.path(),
                    None => {
                        let is_known = |home: &Home| !matches!(home, Home::Module(_));
                        module.name == "prelude" && homes(name).iter().any(is_known)
                    }
                };
                d.kind != Kind::Extend && is_here
            });
            found.extend(declared.map(|d| (name_in(module.name, name), d)));
        }
        found.sort_by_key(|(name, _)| *name);
        found
    }

    pub(super) fn modules_text(&self, which: Which, style: Style) -> String {
        let Some(module) = which else {
            let rows: Vec<_> = MODULES
                .iter()
                .map(|module| (style.name(&module.path()), module.about.to_owned()))
                .collect();
            let more = style.name("mosaic docs std.ui");
            return format!(
                "{}\n{more} shows one of them, and a file imports from it: {}\n",
                table(&rows, style, 0),
                style.name("import std.ui.{Button}")
            );
        };
        let path = module.path();
        let mut out = format!("{} {}\n", style.name(&path), style.dim(module.about));
        let exports = self.exports(module);
        let rows = exports.iter().map(|(name, d)| {
            let name = format!("{} {}", style.name(name), style.dim(d.kind.name()));
            (name, prose(&first_sentence(&d.docs), style))
        });
        out.push_str(&table(&rows.collect::<Vec<_>>(), style, 2));
        if module.name == "icons" {
            let find = style.name("mosaic icons <words>");
            out.push_str(&format!("  {find} finds them\n"));
        }
        out
    }

    pub(super) fn modules_json(&self, which: Which) -> Json {
        let Some(module) = which else {
            let modules = MODULES.iter().map(|module| {
                obj! {
                    "name" => module.path(),
                    "about" => module.about,
                    "exports" => module.names().collect::<Vec<_>>(),
                }
            });
            return obj! { "ok" => true, "modules" => Json::Arr(modules.collect()) };
        };
        let exports = self.exports(module).into_iter().map(|(name, d)| {
            obj! {
                "name" => name,
                "kind" => d.kind.name(),
                "docs" => first_sentence(&d.docs),
            }
        });
        obj! {
            "ok" => true,
            "name" => module.path(),
            "about" => module.about,
            "exports" => Json::Arr(exports.collect()),
        }
    }
}
