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

/// What interfaces usually show for something, where that isn't what the icon shows by itself.
const USUAL: &[(&str, &str)] = &[
    ("arrow_left", "back previous"),
    ("arrow_right", "next forward continue"),
    ("banknote", "money cash"),
    ("bell", "notification notifications"),
    ("bookmark", "read later"),
    ("chart_column", "chart statistics analytics"),
    ("check", "done ok confirm accept success"),
    ("chevron_down", "expand dropdown"),
    ("circle_question_mark", "help support"),
    ("clock", "time recent"),
    ("copy", "duplicate copy"),
    ("credit_card", "pay payment billing"),
    ("ellipsis", "more options actions overflow"),
    ("external_link", "new tab window"),
    ("eye", "show preview visible"),
    ("eye_off", "hide hidden invisible"),
    ("folder", "directory"),
    ("funnel", "filter"),
    ("globe", "language web website public"),
    ("heart", "like love favorite"),
    ("house", "home start"),
    ("image", "picture photo"),
    ("info", "about information details"),
    ("link", "url"),
    ("lock", "secure private password"),
    ("log_in", "sign in login"),
    ("log_out", "sign out logout leave"),
    ("mail", "email inbox message"),
    ("map_pin", "location place address"),
    ("menu", "hamburger navigation"),
    ("message_circle", "chat comment"),
    ("moon", "dark mode night"),
    ("palette", "theme colors"),
    ("pause", "stop"),
    ("pencil", "edit change rename write"),
    ("play", "start run music video"),
    ("plus", "add create new"),
    ("refresh_cw", "refresh reload sync retry update"),
    ("search", "find look search"),
    ("send", "submit send"),
    ("settings", "preferences configuration options"),
    ("share_2", "share"),
    ("shopping_cart", "buy cart basket shop"),
    ("sliders_horizontal", "filters adjust controls"),
    ("star", "favorite rating"),
    ("sun", "light mode day"),
    ("tag", "label price"),
    ("trash", "delete remove bin"),
    (
        "triangle_exclamation_point",
        "warning danger caution alert error",
    ),
    ("undo", "undo revert"),
    ("upload", "upload import"),
    ("user", "person account profile"),
    ("users", "people team group members"),
    ("volume_2", "sound volume audio"),
    ("x", "close cancel dismiss clear"),
];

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
    let files = project
        .files()
        .filter(|file| project.is_std(*file) && sources.file(*file).path.starts_with("std/icons/"));
    let mut icons = Vec::new();
    for file in files {
        for item in &project.parsed(file).module.items {
            let ItemKind::Extend(set) = &item.kind else {
                continue;
            };
            for member in &set.members {
                if let TypeMember::Const {
                    docs, decl: icon, ..
                } = member
                {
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
        return Err(
            Failure::usage("`mosaic icons` needs words that say what the icon means")
                .hint("For example: `mosaic icons delete`."),
        );
    }
    let icons = all(project);
    let mut index = Index::default();
    let name = question
        .trim_start_matches('.')
        .to_lowercase()
        .replace([' ', '-'], "_");
    let mut exact = None;
    for (i, icon) in icons.iter().enumerate() {
        let words = icon.words.split([',', ';']).map(str::trim);
        let mut old_names = words
            .clone()
            .filter_map(|word| word.strip_prefix("formerly "));
        if icon.name == name || exact.is_none() && old_names.any(|old| old == name) {
            exact = Some(i);
        }
        // `file` is the plain one, `file_minus` a variant.
        let parts = icon.name.split('_').count();
        let plainness = 1.0 / (1.0 + 0.1 * parts as f32);
        index.add(i, &icon.name, 8.0 * plainness);
        // The first words are what it shows, and the last ones what else it could stand for.
        for (at, word) in words.enumerate() {
            let word = word.trim_start_matches("formerly ");
            index.add(i, word, (5.0 - 0.2 * at as f32) * plainness);
        }
        if let Some((_, uses)) = USUAL.iter().find(|(usual, _)| *usual == icon.name) {
            index.add(i, uses, 12.0 * plainness);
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
        found: found
            .into_iter()
            .take(RESULTS)
            .map(|at| icons[at].clone())
            .collect(),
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
        for (name, _) in USUAL {
            assert!(
                icons.iter().any(|icon| icon.name == *name),
                "there is no icon `{name}`"
            );
        }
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
            // They have had other names.
            (".trash-2", "trash"),
            ("sidebar", "panel_left"),
            ("house plus", "house_plus"),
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
            ("warning", "triangle_exclamation_point"),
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
                wrong.push(format!(
                    "{question:?} should find {expected}, but finds {names:?}"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        assert!(icons(&project, "qqqqqqqq").is_err());
        assert!(icons(&project, " ").is_err());
    }
}
