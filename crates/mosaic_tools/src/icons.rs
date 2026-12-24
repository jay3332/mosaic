//! Finding icons by meaning.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::Project;
use mosaic_syntax::ast::{ArgKind, Expr, ExprKind, ItemKind, StrPart, TypeMember};

use crate::answer::{Answer, Failure};
use crate::search::Index;
use crate::style::{Style, table};

/// How many icons are shown.
const RESULTS: usize = 12;

/// Icons that fit some words.
#[derive(Clone, PartialEq, Debug)]
pub struct Icons {
    /// What was asked.
    pub question: String,
    /// The best ones, the best first.
    pub found: Vec<IconEntry>,
    /// How many others fit, too.
    pub omitted: usize,
}

/// An icon.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct IconEntry {
    /// `trash_2`; in a program `.trash_2`.
    pub name: String,
    /// Words that describe it.
    pub words: String,
    /// Its lines, in the notation of SVG, in a square of 24 by 24.
    pub path: String,
}

/// Every icon of the library.
pub fn all(project: &Project) -> Vec<IconEntry> {
    let sources = project.sources();
    let files = project.files().filter(|file| {
        project.is_std(*file) && sources.file(*file).path.starts_with("std/icons/")
    });
    let mut icons = Vec::new();
    for file in files {
        for item in &project.parsed(file).module.items {
            let ItemKind::Extend(set) = &item.kind else {
                continue;
            };
            for member in &set.members {
                if let TypeMember::Const(docs, icon) = member {
                    icons.push(IconEntry {
                        name: icon.name.name.to_string(),
                        words: docs.as_deref().unwrap_or_default().trim().to_owned(),
                        path: path_of(&icon.value).unwrap_or_default(),
                    });
                }
            }
        }
    }
    icons
}

/// Finds icons by their name or by what they show or mean. The best comes first.
pub fn icons(project: &Project, question: &str) -> Result<Icons, Failure> {
    let question = question.trim();
    if question.is_empty() {
        return Err(Failure::usage("`mosaic icons` needs words that say what the icon means")
            .hint("For example: `mosaic icons delete`."));
    }
    let icons = all(project);
    let mut index = Index::default();
    let name = question
        .trim_start_matches('.')
        .to_lowercase()
        .replace([' ', '-'], "_");
    let mut exact = None;
    for (i, icon) in icons.iter().enumerate() {
        if icon.name == name {
            exact = Some(i);
        }
        // `trash` is the plain one, `trash_2` a variant.
        let is_plain = !icon.name.contains('_');
        index.add(i, &icon.name, if is_plain { 8.0 } else { 6.0 });
        // The first words are what it shows, and the last ones what else it could stand for.
        for (at, word) in icon.words.split([',', ';']).enumerate() {
            let word = word.trim().trim_start_matches("formerly ");
            index.add(i, word, if at < 4 { 4.0 } else { 3.0 });
        }
    }
    let mut hits = index.search(question);
    if let Some(exact) = exact {
        hits.retain(|hit| hit.thing != exact);
    }
    let is_complete = hits.iter().any(|hit| hit.complete);
    let others = hits.iter().filter(|hit| hit.complete || !is_complete);
    let found = exact.into_iter().chain(others.map(|hit| hit.thing));
    let found: Vec<usize> = found.collect();
    if found.is_empty() {
        return Err(Failure::usage(format!("no icon fits `{question}`"))
            .hint("Try one or two other words for what it shows or means."));
    }
    Ok(Icons {
        question: question.to_owned(),
        omitted: found.len().saturating_sub(RESULTS),
        found: found.into_iter().take(RESULTS).map(|at| icons[at].clone()).collect(),
    })
}

/// The lines of an icon, from `IconData("trash", path: "…")`.
fn path_of(value: &Expr) -> Option<String> {
    let ExprKind::Call(call) = &value.kind else {
        return None;
    };
    call.args.iter().flatten().find_map(|arg| match &arg.kind {
        ArgKind::Value {
            name: Some(name),
            value,
            ..
        } if name.name.as_str() == "path" => match &value.kind {
            ExprKind::Str(parts) => match parts.as_slice() {
                [StrPart::Text(text)] => Some(text.to_string()),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    })
}

impl Answer for Icons {
    fn text(&self, style: Style) -> String {
        let rows: Vec<_> = self
            .found
            .iter()
            .map(|icon| (style.name(&format!(".{}", icon.name)), icon.words.clone()))
            .collect();
        let mut out = table(&rows, style, 0);
        if self.omitted > 0 {
            out.push_str(&style.dim(&format!("{} more fit `{}`\n", self.omitted, self.question)));
        }
        out
    }

    fn json(&self) -> Json {
        let icons = self.found.iter().map(|icon| {
            obj! {
                "name" => icon.name.as_str(),
                "words" => icon.words.as_str(),
            }
        });
        obj! {
            "ok" => true,
            "question" => self.question.as_str(),
            "found" => Json::Arr(icons.collect()),
            "omitted" => self.omitted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_have_lines() {
        let icons = all(&Project::new());
        assert!(icons.len() > 2000);
        for icon in icons {
            assert!(icon.path.starts_with(['M', 'm']), "{icon:?}");
            assert!(!icon.words.is_empty(), "{icon:?}");
        }
    }

    /// An icon that fits has to be among the first five.
    #[test]
    fn words_find_what_they_mean() {
        let project = Project::new();
        let mut wrong = Vec::new();
        for (question, expected) in [
            ("delete", "trash"),
            ("trash 2", "trash_2"),
            (".trash-2", "trash_2"),
            ("settings", "settings"),
            ("search", "search"),
            ("find", "search"),
            ("close", "x"),
            ("home", "house"),
            ("user", "user"),
            ("log out", "log_out"),
            ("save", "save"),
            ("edit", "pencil"),
            ("email", "mail"),
            ("phone call", "phone"),
            ("dark mode", "moon"),
            ("play music", "play"),
            ("warning", "triangle_alert"),
            ("deleting", "trash"),
            ("clendar", "calendar"),
            ("add", "plus"),
            ("share", "share"),
            ("download", "download"),
            ("money", "banknote"),
        ] {
            let found = icons(&project, question).unwrap().found;
            let names: Vec<_> = found.iter().map(|icon| icon.name.as_str()).collect();
            if !names.iter().take(5).any(|name| *name == expected) {
                wrong.push(format!("{question:?} should find {expected}, but finds {names:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(icons(&project, "qqqqqqqq").is_err());
        assert!(icons(&project, " ").is_err());
    }
}
