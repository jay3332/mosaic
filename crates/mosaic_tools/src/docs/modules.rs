//! `mosaic docs std` and `mosaic docs std.ui`: the public modules of the library, with what each of them exports.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::library::{Home, MODULES, Public, homes, name_in};

use crate::declarations::{Kind, first_sentence};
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

    /// What a module exports: the names in it, the kind of each, and what it is in one sentence.
    fn exports(&self, module: &Public) -> Vec<(&str, &str, String)> {
        let mut found = Vec::new();
        let is_known = |name: &str| {
            let is_known = |home: &Home| !matches!(home, Home::Module(_));
            module.name == "prelude" && homes(name).iter().any(is_known)
        };
        for page in self.pages.iter().filter(|page| page.package.is_none()) {
            // Functions of some modules are shown with the module in front: `json.encode`.
            let (_, name) = page.name.rsplit_once('.').unwrap_or(("", &page.name));
            let declared = page.declarations.iter().find(|d| {
                let is_here = match self.project.import_path(name, d.file, d.file) {
                    Some(path) => path == module.path(),
                    None => is_known(name),
                };
                d.kind != Kind::Extend && is_here
            });
            found.extend(declared.map(|d| {
                let docs = first_sentence(&d.docs).to_string();
                (name_in(module.name, name), d.kind.name(), docs)
            }));
        }
        // What no file declares: `int`, `List`, `Equatable`.
        for entry in self.language {
            let is_type = matches!(entry.kind, "type" | "trait");
            for name in entry.names.iter().filter(|name| is_type && is_known(name)) {
                if found.iter().all(|(other, ..)| other != name) {
                    found.push((name, entry.kind, first_sentence(entry.docs).to_string()));
                }
            }
        }
        found.sort_by_key(|(name, ..)| *name);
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
        let rows = exports.iter().map(|(name, kind, docs)| {
            let name = format!("{} {}", style.name(name), style.dim(kind));
            (name, prose(docs, style))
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
        let exports = self.exports(module).into_iter().map(|(name, kind, docs)| {
            obj! {
                "name" => name,
                "kind" => kind,
                "docs" => docs,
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
