//! Finding icons by meaning.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::Project;
use mosaic_syntax::ast::{ArgKind, Expr, ExprKind, ItemKind, StrPart, TypeMember};

use crate::answer::{Answer, Failure};
use crate::search::{Index, words};
use crate::style::{Style, table};

/// How many icons are shown.
const RESULTS: usize = 12;

/// What interfaces usually show for something, where that isn't what the icon shows by itself, and what other sets of icons call it.
const USUAL: &[(&str, &str)] = &[
    ("arrow_left", "back previous"),
    ("arrow_right", "next forward continue"),
    ("at_sign", "mention"),
    ("badge_check", "verified"),
    ("ban", "block forbidden prohibited"),
    ("banknote", "money cash"),
    ("bell", "notification notifications"),
    ("bookmark", "read later"),
    ("bot", "robot assistant"),
    ("building_complex", "apartment office"),
    ("calendar", "event schedule"),
    ("calendar_clock", "schedule"),
    ("captions", "subtitles"),
    ("chart_column", "chart graph statistics analytics"),
    ("chart_line", "graph"),
    ("check", "done ok confirm accept success tick checkmark"),
    ("chevron_down", "expand dropdown caret more"),
    ("chevron_left", "caret"),
    ("chevron_right", "caret"),
    ("chevron_up", "collapse caret less"),
    ("chevrons_up_down", "unfold more selector"),
    ("circle_question_mark", "help support question questionmark"),
    ("circle_stop", "stop"),
    ("circle_user", "avatar account profile person"),
    ("clipboard_paste", "paste content"),
    ("clock", "time recent schedule"),
    ("cloud_sun", "weather"),
    ("cog", "tooth"),
    ("copy", "duplicate copy content"),
    ("credit_card", "pay payment billing"),
    ("database", "storage"),
    ("diamond", "premium"),
    (
        "ellipsis",
        "more options actions overflow menu dots horizontal",
    ),
    ("ellipsis_vertical", "more options menu dots vertical kebab"),
    ("external_link", "new tab window open launch"),
    ("eye", "show preview visible visibility"),
    ("eye_off", "hide hidden invisible visibility slash"),
    ("face_slightly_smiling", "emoji smiley"),
    ("file_text", "document description article pdf"),
    ("flame", "fire hot"),
    ("folder", "directory"),
    ("funnel", "filter"),
    ("globe", "language web website public"),
    ("hammer", "build construction"),
    ("hard_drive", "storage disk"),
    ("hash", "hashtag number"),
    ("headset", "support"),
    ("heart", "like love favorite"),
    ("heart_pulse", "health"),
    ("house", "home start"),
    ("image", "picture photo"),
    ("image_off", "broken missing picture"),
    ("inbox", "empty"),
    ("info", "about information details"),
    ("landmark", "bank"),
    ("languages", "language translate"),
    ("life_buoy", "support"),
    ("lightbulb", "idea hint"),
    ("link", "url"),
    ("link_broken", "unlink"),
    ("loader_circle", "loading spinner progress"),
    ("lock", "secure private password"),
    ("log_in", "sign in login enter"),
    ("log_out", "sign out logout leave exit"),
    ("mail", "email inbox message envelope"),
    ("map_pin", "location place address"),
    ("maximize", "fullscreen enlarge"),
    ("menu", "hamburger navigation bars 3"),
    ("message_circle", "chat comment bubble"),
    ("messages_square", "forum discussion"),
    ("minus", "subtract"),
    ("monitor", "desktop screen"),
    ("moon", "dark mode night"),
    ("palette", "theme colors"),
    ("pencil", "edit change rename write"),
    ("person_arms_spread", "accessibility"),
    ("pin_off", "unpin"),
    ("plane", "flight airplane travel"),
    ("play", "start run music video"),
    ("plus", "add create new"),
    ("puzzle", "extension plugin"),
    ("radio", "live broadcast"),
    ("receipt", "invoice bill"),
    ("refresh_cw", "refresh reload sync retry update"),
    ("rotate_ccw_clock", "history recent"),
    ("save", "floppy disk"),
    (
        "search",
        "find look search magnifying glass magnifyingglass",
    ),
    ("send", "submit send paperplane paper airplane plane"),
    (
        "settings",
        "preferences configuration options gear gearshape",
    ),
    ("share_2", "share"),
    ("shield_check", "security protected"),
    ("shopping_cart", "buy cart basket"),
    ("signpost", "directions"),
    (
        "sliders_horizontal",
        "filters adjust controls tune adjustments equalizer",
    ),
    ("smartphone", "mobile phone"),
    ("sparkles", "ai magic generate"),
    ("square", "stop"),
    ("square_pen", "edit compose write pencil"),
    ("star", "favorite rating"),
    ("sticky_note", "note memo"),
    ("store", "shop"),
    ("sun", "light mode day"),
    ("tag", "label price"),
    ("terminal", "console shell"),
    ("ticket_percent", "coupon voucher"),
    ("trash", "delete remove bin garbage rubbish"),
    ("trending_up", "trending growth"),
    (
        "triangle_exclamation_point",
        "warning danger caution alert error exclamationmark",
    ),
    ("truck", "shipping delivery"),
    ("undo", "undo revert"),
    ("upload", "upload import"),
    ("user", "person account profile avatar"),
    ("user_cog", "account settings manage"),
    ("user_plus", "invite add person"),
    ("users", "people team group members"),
    ("utensils", "restaurant food eat"),
    ("volume_2", "sound volume audio"),
    ("volume_x", "mute silent"),
    ("wifi_off", "offline no internet connection"),
    ("wrench", "tools build repair"),
    ("x", "close cancel dismiss clear xmark cross"),
    ("zap", "bolt lightning flash"),
];

/// How other sets end the names of variants: `heart.fill`, `error_outline`, `TrashIcon`.
const VARIANTS: &[&str] = &[
    "fill", "filled", "icon", "icons", "outline", "outlined", "rounded", "solid",
];

/// Whose logos people look for. There are none.
const LOGOS: &[&str] = &[
    "android",
    "discord",
    "facebook",
    "figma",
    "github",
    "gitlab",
    "google",
    "instagram",
    "linkedin",
    "microsoft",
    "paypal",
    "reddit",
    "slack",
    "spotify",
    "telegram",
    "tiktok",
    "twitter",
    "whatsapp",
    "youtube",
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
    let mut asked = words(question);
    if let Some(name) = asked.iter().find(|word| LOGOS.contains(&word.as_str())) {
        let hint = format!(
            "Make one from the path of its SVG: `Icon(IconData(\"{name}\", path: \"…\", stroke: 0))`."
        );
        return Err(Failure::usage(format!("there is no logo of `{name}`")).hint(hint));
    }
    let name = asked.join("_");
    while asked.len() > 1 && VARIANTS.contains(&asked[asked.len() - 1].as_str()) {
        asked.pop();
    }
    // `Trash2` and `trash-2` are the same.
    let bare = |name: &str| name.replace('_', "");
    let short = asked.concat();
    let icons = all(project);
    let mut index = Index::default();
    // How exactly the question is the name of an icon, and of which.
    let mut exact = None;
    for (i, icon) in icons.iter().enumerate() {
        let words = icon.words.split([',', ';']).map(str::trim);
        let mut old_names = words
            .clone()
            .filter_map(|word| word.strip_prefix("formerly "));
        let exactness = if icon.name == name {
            3
        } else if bare(&icon.name) == short {
            2
        } else {
            u8::from(old_names.any(|old| bare(old) == short))
        };
        if exactness > exact.map_or(0, |(best, _)| best) {
            exact = Some((exactness, i));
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
    let exact = exact.map(|(_, icon)| icon);
    let mut hits = index.search(&asked.join(" "));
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

    /// The names in Material, SF Symbols, Font Awesome, Feather, Heroicons and Lucide, as people and agents write them, find the same
    /// picture here before anything else.
    #[test]
    fn names_of_other_sets() {
        let project = Project::new();
        let mut wrong = Vec::new();
        for (expected, questions) in [
            ("ban", "block"),
            ("bell", "notifications"),
            ("bell_off", "notifications_off"),
            ("bot", "robot"),
            ("calendar", "event"),
            ("chart_column", "BarChart3 analytics"),
            ("check", "checkmark tick success"),
            ("chevron_down", "expand_more caret-down dropdown"),
            ("chevron_up", "expand_less"),
            ("circle_check", "CheckCircle2"),
            (
                "circle_question_mark",
                "help questionmark.circle help-circle",
            ),
            (
                "circle_user",
                "account_circle person.crop.circle user-circle",
            ),
            ("circle_x", "x-circle"),
            ("clipboard_paste", "content_paste"),
            ("clock", "time"),
            ("copy", "content_copy"),
            ("ellipsis", "more_horiz MoreHorizontal"),
            ("ellipsis_vertical", "kebab more_vert"),
            ("external_link", "open_in_new"),
            ("eye", "visibility"),
            ("eye_off", "visibility_off eye-slash"),
            ("face_slightly_smiling", "emoji"),
            ("file_text", "document description article"),
            ("flame", "fire"),
            ("funnel", "filter filter_alt"),
            ("grid_2x2", "Grid2x2 squares-2x2"),
            ("headset", "support"),
            ("heart", "favorite heart.fill"),
            ("house", "home house.fill HomeIcon"),
            ("info", "information"),
            ("languages", "translate"),
            ("lightbulb", "idea"),
            ("loader_circle", "spinner loading Loader2"),
            ("lock_open", "unlock"),
            ("log_in", "login sign-in"),
            ("log_out", "logout sign-out"),
            ("mail", "envelope email"),
            ("map_pin", "location_on location-dot"),
            ("menu", "bars bars-3"),
            ("message_circle", "chat bubble.left"),
            ("palette", "theme"),
            ("paperclip", "attachment attach_file"),
            ("plane", "flight"),
            ("plus", "add"),
            ("refresh_cw", "refresh sync"),
            ("rotate_ccw_clock", "history"),
            ("save", "floppy-disk"),
            ("scissors", "cut"),
            ("search", "magnifyingglass magnifying-glass"),
            ("send", "paperplane.fill paper-plane"),
            ("settings", "gear gearshape preferences"),
            ("shield_check", "security"),
            ("shopping_cart", "cart"),
            ("sliders_horizontal", "tune adjustments-horizontal"),
            ("smartphone", "mobile"),
            ("sparkles", "ai magic"),
            ("square_pen", "edit pen-to-square square.and.pencil"),
            ("star", "star.fill"),
            ("sun", "light_mode"),
            ("terminal", "console"),
            ("thumbs_up", "thumb_up"),
            ("trash", "garbage Trash2 trash.fill delete_forever"),
            (
                "triangle_exclamation_point",
                "AlertTriangle exclamation-triangle error_outline",
            ),
            ("truck", "local_shipping"),
            ("user", "avatar profile UserIcon"),
            ("user_plus", "person_add"),
            ("users", "people"),
            ("utensils", "restaurant"),
            ("volume_x", "mute"),
            ("wifi_off", "offline"),
            ("wrench", "tools"),
            ("x", "close xmark"),
            ("zap", "lightning flash_on"),
        ] {
            for question in questions.split(' ') {
                let found = icons(&project, question).map(|icons| icons.found[0].name.clone());
                if found.as_deref() != Ok(expected) {
                    wrong.push(format!("{question:?} should find {expected}: {found:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        let failure = icons(&project, "github").unwrap_err();
        assert!(failure.message.contains("no logo"), "{failure:?}");
        // The names here come before those that only look alike.
        for name in ["letters", "letter_s", "import_icon", "apple"] {
            assert_eq!(icons(&project, name).unwrap().found[0].name, name);
        }
    }
}
