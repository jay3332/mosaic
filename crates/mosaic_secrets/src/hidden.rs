//! Takes secrets out of texts that leave a program.
//!
//! They are found by what they are and not by where they are, because a secret goes on from its place: into a state, a request or a line that is
//! printed. What a program makes of one, such as its length or a hash, is something else.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::fmt;

use mosaic_base::json::Json;

/// Stands for all that is hidden. It is as long for a short secret as for a long one.
pub const HIDDEN: &str = "•••";

/// From so many characters on, a secret is found inside of other texts. Something shorter is in too many of them, and only hidden where it is a
/// value by itself.
const LONG: usize = 4;

/// From so many characters on, one that a program keeps is hidden also in the middle of a word. Tokens are longer, and few words with other
/// letters around them are.
const SURE: usize = 8;

/// So many that a program keeps are remembered.
const MOST: usize = 2000;

/// What a program has given to the system or has got from it.
#[derive(Clone, Default)]
pub struct Kept {
    texts: Vec<String>,
    /// What takes them out of texts, until there is another one.
    secrets: OnceCell<Secrets>,
}

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Kept({} texts)", self.texts.len())
    }
}

impl Kept {
    /// Remembers a text. If it is JSON, the texts in it are secrets, too: a program that keeps two tokens in one text sends them one by one.
    pub fn add(&mut self, text: &str) {
        self.add_text(text);
        if text.trim_start().starts_with(['{', '['])
            && let Ok(json) = Json::parse(text)
        {
            self.add_parts(&json);
        }
    }

    fn add_parts(&mut self, json: &Json) {
        match json {
            // A shorter one is a kind or a number, and stands in many other texts.
            Json::Str(text) if text.chars().nth(SURE - 1).is_some() => self.add_text(text),
            Json::Arr(items) => items.iter().for_each(|item| self.add_parts(item)),
            Json::Obj(fields) => fields.iter().for_each(|(_, field)| self.add_parts(field)),
            _ => {}
        }
    }

    /// Also without the spaces at both ends, which programs often take away.
    fn add_text(&mut self, text: &str) {
        for text in [text, text.trim()] {
            if text.is_empty() || self.texts.iter().any(|other| other == text) {
                continue;
            }
            self.secrets.take();
            self.texts.push(text.to_owned());
            if self.texts.len() > MOST {
                self.texts.remove(0);
            }
        }
    }

    /// The same for all that another list has.
    pub fn add_all(&mut self, other: &Self) {
        other.texts.iter().for_each(|text| self.add(text));
    }

    /// Those that are hidden wherever they are, or the others.
    pub fn texts(&self, is_whole: bool) -> impl Iterator<Item = &str> {
        let texts = self.texts.iter().map(String::as_str);
        texts.filter(move |text| {
            let count = text.chars().take(SURE).count();
            // What is shorter than `LONG` is hidden with care already.
            !(LONG..SURE).contains(&count) == is_whole
        })
    }

    /// What takes these out of texts.
    pub fn secrets(&self) -> &Secrets {
        (self.secrets).get_or_init(|| Secrets::new(self.texts(true), self.texts(false)))
    }
}

/// Takes secrets out of texts.
#[derive(Clone, Default)]
pub struct Secrets {
    /// The longest first, so that nothing is left of one when another one is a part of it.
    forms: Vec<Form>,
    /// How the long ones begin. Most texts have none of these in them, so nobody has to look any further.
    heads: Vec<String>,
    /// There is a short one.
    has_short: bool,
}

/// A secret as it can be in a text.
#[derive(Clone)]
struct Form {
    text: String,
    is_long: bool,
    /// Hidden also in the middle of a word.
    is_whole: bool,
}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secrets({} forms)", self.forms.len())
    }
}

impl Secrets {
    /// `whole` are hidden wherever they are, and `parts` only where no letter or digit is next to them.
    pub fn new<'a>(
        whole: impl IntoIterator<Item = &'a str>,
        parts: impl IntoIterator<Item = &'a str>,
    ) -> Self {
        let whole = whole.into_iter().map(|secret| (secret, true));
        let parts = parts.into_iter().map(|secret| (secret, false));
        let mut all = Self::default();
        for (secret, is_whole) in whole.chain(parts) {
            let is_long = secret.chars().nth(LONG - 1).is_some();
            all.has_short |= !is_long;
            for text in forms(secret) {
                let head: String = text.chars().take(LONG).collect();
                if is_long && !all.heads.contains(&head) {
                    all.heads.push(head);
                }
                all.forms.push(Form {
                    text,
                    is_long,
                    is_whole,
                });
            }
        }
        all.forms.sort_by_key(|form| Reverse(form.text.len()));
        all
    }

    /// Whether there is nothing to hide.
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    /// A text without secrets.
    pub fn hide<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.is_empty() || text.is_empty() {
            return Cow::Borrowed(text);
        }
        let is_short = |form: &Form| !form.is_long && form.is_whole && form.text == text;
        if self.has_short && self.forms.iter().any(is_short) {
            return Cow::Borrowed(HIDDEN);
        }
        if text.contains('…')
            && let Some(cut) = self.without_beginnings(text)
        {
            return Cow::Owned(self.hide(&cut).into_owned());
        }
        let has_long = self.heads.iter().any(|head| text.contains(head.as_str()));
        let has_short = self.has_short && text.contains(['"', '=']);
        if !has_long && !has_short {
            return Cow::Borrowed(text);
        }
        let mut out = Cow::Borrowed(text);
        for form in &self.forms {
            let is_possible = if form.is_long { has_long } else { has_short };
            if let Some(new) = is_possible.then(|| form.taken_from(&out)).flatten() {
                out = Cow::Owned(new);
            }
        }
        match out {
            // With quotes it would look like a text that somebody has written.
            Cow::Owned(text) => Cow::Owned(text.replace("\"•••\"", HIDDEN)),
            out => out,
        }
    }

    /// The text without the beginnings of secrets in front of a `…`, where a long value was cut.
    fn without_beginnings(&self, text: &str) -> Option<String> {
        let mut out = String::new();
        let mut done = 0;
        for (at, _) in text.match_indices('…') {
            let before = &text[done..at];
            let forms = self
                .forms
                .iter()
                .filter(|form| form.is_long && form.is_whole);
            let ends = forms.filter_map(|form| {
                let ends = form.text.char_indices().map(|(end, _)| end).skip(LONG);
                ends.filter(|end| before.ends_with(&form.text[..*end]))
                    .last()
            });
            if let Some(end) = ends.max() {
                out.push_str(&before[..before.len() - end]);
                out.push_str(HIDDEN);
                done = at;
            }
        }
        (done > 0).then(|| out + &text[done..])
    }

    /// The same in place.
    pub fn hide_in(&self, text: &mut String) {
        let hidden = self.hide(text);
        if *hidden != **text {
            *text = hidden.into_owned();
        }
    }
}

/// How a text can stand in another one: as it is, as it is written in a program or as JSON, and in an address.
fn forms(secret: &str) -> Vec<String> {
    let mut forms = vec![secret.to_owned()];
    let quoted = format!("{secret:?}");
    let json = Json::from(secret).to_string();
    let inside = |text: &str| text[1..text.len() - 1].to_owned();
    let address = |space: &str, keeps: &str| {
        let bytes = secret.bytes().map(|byte| match byte {
            b' ' => space.to_owned(),
            byte if byte.is_ascii_alphanumeric() || keeps.as_bytes().contains(&byte) => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        });
        bytes.collect::<String>()
    };
    let more = [
        inside(&quoted),
        inside(&json),
        address("%20", "-_.~"),
        address("+", "-_.~"),
        address("%20", "-_.!~*'()"),
        address("%20", "-_.!~*'();/?:@&=+$,#"),
    ];
    for form in more {
        if !forms.contains(&form) {
            forms.push(form);
        }
    }
    forms
}

impl Form {
    /// The text without this, if it is there.
    fn taken_from(&self, text: &str) -> Option<String> {
        let mut out = String::new();
        let mut done = 0;
        for (at, _) in text.match_indices(&self.text) {
            let (before, after) = (&text[..at], &text[at + self.text.len()..]);
            let is_inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let ends_there = !is_inside(after.chars().next());
            let is_there = if self.is_long {
                self.is_whole || ends_there && !is_inside(before.chars().next_back())
            } else {
                // `"abc"`, or `pin=123` in an address.
                before.ends_with('"') && after.starts_with('"')
                    || before.ends_with('=') && ends_there
            };
            if is_there {
                out.push_str(&text[done..at]);
                out.push_str(HIDDEN);
                done = at + self.text.len();
            }
        }
        (done > 0).then(|| out + &text[done..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(texts: &[&str]) -> Secrets {
        let mut kept = Kept::default();
        texts.iter().for_each(|text| kept.add(text));
        kept.secrets().clone()
    }

    #[test]
    fn a_token_is_hidden_wherever_it_is() {
        let secrets = kept(&["tok_4f9a81"]);
        for (text, expected) in [
            ("tok_4f9a81", "•••"),
            (
                "Authorization: Bearer tok_4f9a81",
                "Authorization: Bearer •••",
            ),
            ("xtok_4f9a81x", "x•••x"),
            ("{\"token\":\"tok_4f9a81\"}", "{\"token\":•••}"),
            ("tok_4f9a8", "tok_4f9a8"),
        ] {
            assert_eq!(secrets.hide(text), expected);
        }
    }

    #[test]
    fn short_ones_leave_other_texts_as_they_are() {
        let secrets = kept(&["a", "true", ""]);
        assert_eq!(secrets.hide("a banana"), "a banana");
        assert_eq!(secrets.hide("a"), "•••");
        assert_eq!(secrets.hide("pin = \"a\", a banana"), "pin = •••, a banana");
        assert_eq!(secrets.hide("?pin=a&b=2"), "?pin=•••&b=2");
        // From four letters on also in the middle of a text, and from eight on in the middle of a word.
        assert_eq!(secrets.hide("it is true, untrue"), "it is •••, untrue");
        assert!(kept(&[]).is_empty());
    }

    #[test]
    fn what_is_in_json_is_hidden_by_itself() {
        let secrets = kept(&[
            r#"{"kind": "Bearer", "all": [{"access": "tok_\u00fc4f9a81"}], "until": 3600000}"#,
        ]);
        assert_eq!(
            secrets.hide("Authorization: Bearer tok_ü4f9a81, 3600000"),
            "Authorization: Bearer •••, 3600000"
        );
        // This only looks like it.
        assert_eq!(kept(&["{tok_4f9a81"]).hide("tok_4f9a81"), "tok_4f9a81");
    }

    #[test]
    fn spaces_at_the_ends_do_not_matter() {
        assert_eq!(kept(&["tok_4f9a81\n"]).hide("is tok_4f9a81."), "is •••.");
    }
}
