//! What is typed into fields for passwords. The program has it, but nobody else hears of it: neither tools nor whoever reads what they say.
//!
//! What is hidden is found by what it is and not by where it is, because a password goes on from its field: into a state, an event, a request or
//! a line that is printed. So the runtime remembers what was in such a field, and [`Secrets::hide`] takes it out of every text that leaves the
//! program. What a program makes of a password, such as its length, is something else, and is told.
//!
//! What is selected in such a field also says how long the password is, but `3` can't be found in other texts. So it is hidden by where it is: in
//! every cell that the program hands to the `selection` of the field, and in the events of components with such a field in them. See
//! `Runtime::told`.

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{InputKind, NodeKind, PropId};
use mosaic_ir::{BlockId, CellId, CompId, Ty, TyId};
use mosaic_scene::{NodeId, Scene, Str, Value as SceneValue};

use super::Runtime;
use crate::Value;
use crate::instance::Scope;
use crate::views::scopes_in;

mod bound;

use bound::Bound;

/// Stands for all that is hidden. It is as long for a short password as for a long one.
pub const HIDDEN: &str = "•••";

/// From so many characters on, a password is found inside of other texts. Something shorter is in too many of them, and only hidden where it is a
/// value by itself.
const LONG: usize = 4;

/// So many structs in each other are looked through for a `TextRange`.
const DEEP: usize = 4;

/// So many texts are remembered. Every key that somebody presses in such a field makes one.
const MOST: usize = 2000;

/// Whether what is typed into a view is a secret, also while its field shows it because somebody has asked for that.
pub(crate) fn is_secret(scene: &Scene, node: NodeId) -> bool {
    let is_for_passwords = || match scene.prop(node, PropId::Input) {
        SceneValue::Enum(kind) => {
            kind == InputKind::Password as u8 || kind == InputKind::NewPassword as u8
        }
        _ => false,
    };
    scene.kind(node) == Some(NodeKind::TextInput)
        && (scene.prop(node, PropId::Secure) == SceneValue::Bool(true) || is_for_passwords())
}

/// Takes what was in fields for passwords out of texts.
#[derive(Clone, Debug, Default)]
pub struct Secrets {
    /// The longest first, so that nothing is left of one when another one is a part of it.
    forms: Vec<Form>,
    /// How the long ones begin. Most texts have none of these in them, so nobody has to look any further.
    heads: Vec<String>,
    /// There is a short one.
    has_short: bool,
}

/// A password as it can be in a text.
#[derive(Clone, Debug)]
struct Form {
    text: String,
    is_long: bool,
    /// Hidden also in the middle of a word.
    is_whole: bool,
}

impl Secrets {
    fn of(keeper: &Keeper) -> Self {
        let whole = keeper.whole.iter().map(|secret| (secret, true));
        let parts = keeper.parts.iter().map(|secret| (secret, false));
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

    /// Whether nobody has typed a password.
    pub fn is_empty(&self) -> bool {
        self.forms.is_empty()
    }

    /// A text without passwords.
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

    /// The text without the beginnings of passwords in front of a `…`, where a long value was cut.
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
    let json = mosaic_base::json::Json::from(secret).to_string();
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

/// Remembers for a runtime what was in its fields.
#[derive(Default)]
pub(crate) struct Keeper {
    /// Hidden wherever they are.
    whole: Vec<Rc<str>>,
    /// What was there on the way to something longer or to nothing: `hun` for `hunter2`. Many of these are words, so they are only hidden where
    /// they stand by themselves.
    parts: Vec<Rc<str>>,
    /// All of these, each with whether it is hidden wherever it is.
    known: HashSet<(Rc<str>, bool)>,
    /// What is in each field now, by its window.
    fields: HashMap<(u32, NodeId), Str>,
    /// States that belong to such a field, once somebody has asked.
    bound: Option<Rc<Bound>>,
}

impl Keeper {
    /// Another version of the program goes on: what was typed stays a secret.
    pub fn go_on(self) -> Self {
        Self {
            fields: HashMap::new(),
            bound: None,
            ..self
        }
    }

    fn add(&mut self, text: &str, is_whole: bool) {
        // Programs often take away the spaces at both ends.
        for text in [text, text.trim()] {
            let text: Rc<str> = text.into();
            if text.is_empty() || !self.known.insert((text.clone(), is_whole)) {
                continue;
            }
            let list = match is_whole {
                true => &mut self.whole,
                false => &mut self.parts,
            };
            list.push(text);
            if list.len() > MOST {
                let old = list.remove(0);
                self.known.remove(&(old, is_whole));
            }
        }
    }

    /// Adds what a state has, unless somebody was still typing it.
    fn add_value(&mut self, text: &str) {
        if !self.known.contains(&(text.into(), false)) {
            self.add(text, true);
        }
    }

    fn is_in_field(&mut self, field: (u32, NodeId), text: &Str) {
        let before = self.fields.insert(field, text.clone());
        let before = before.unwrap_or_default();
        if before == *text {
            return;
        }
        if text.starts_with(before.as_str()) && !before.is_empty() {
            // Something longer has come in its place.
            if self.known.remove(&(before.as_str().into(), true)) {
                self.whole.retain(|other| **other != *before.as_str());
            }
            self.add(&before, false);
        }
        let is_shorter = before.starts_with(text.as_str());
        self.add(text, !is_shorter);
    }
}

impl Runtime {
    /// Somebody has typed something into a field, or the program has.
    pub(super) fn typed(&self, window: u32, node: NodeId, text: &Str) {
        if self.is_secret(window, node) {
            self.secrets.borrow_mut().is_in_field((window, node), text);
        }
    }

    /// Whether what is typed into a view is a secret.
    pub fn is_secret(&self, window: u32, node: NodeId) -> bool {
        let state = self.windows.get(window as usize);
        state.is_some_and(|state| is_secret(&state.scene, node))
    }

    /// Everything that nobody may hear of.
    pub fn secrets(&self) -> Secrets {
        let mut pieces = Vec::new();
        for number in self.windows() {
            let state = &self.windows[number as usize];
            for view in state.nodes.iter().flatten() {
                if is_secret(&state.scene, view.id)
                    && let SceneValue::Str(text) = state.scene.prop(view.id, PropId::Value)
                {
                    self.typed(number, view.id, &text);
                    pieces.push(text);
                }
            }
        }
        let bound = self.bound();
        let mut texts = Vec::new();
        if !bound.is_empty() {
            for top in self.tops() {
                self.bound_in(&top, &bound, &mut texts);
            }
        }
        let mut keeper = self.secrets.borrow_mut();
        texts.iter().for_each(|text| keeper.add_value(text));
        if pieces.len() > 1 {
            // One field for each digit.
            let all: String = pieces.iter().map(Str::as_str).collect();
            keeper.add(&all, true);
        }
        Secrets::of(&keeper)
    }

    /// A state has this value now, or had it until now.
    pub(super) fn has_been(&self, comp: CompId, cell: CellId, value: &Value) {
        let mut texts = Vec::new();
        self.bound().texts(comp, cell, value, &mut texts);
        let mut keeper = self.secrets.borrow_mut();
        texts.iter().for_each(|text| keeper.add_value(text));
    }

    /// The value of a cell as others hear it: without what is selected in a password.
    pub(super) fn told(&self, scope: &Rc<Scope>, cell: CellId, value: &Value) -> Value {
        let comp = scope.plan.comp;
        if !self.has_range(self.program.comps[comp].cells[cell].ty, DEEP) {
            return value.clone();
        }
        let now = |cell: CellId| {
            let place = self.facts.places[comp][cell];
            let is_own = place.block.is_none_or(|block| block == BlockId(0));
            let slot = scope.instance().cells.get(place.index as usize);
            Some(slot.filter(|_| is_own)?.value.borrow().clone())
        };
        self.bound().told(comp, cell, value, &now)
    }

    /// The same for something that an instance tells whoever uses it.
    pub(super) fn told_by(&self, instance: &Rc<Scope>, ty: TyId, value: &Value) -> Value {
        // Only the range itself, as fields and components around them tell it.
        match self.has_range(ty, 1) && self.has_secret_field(instance) {
            true if !matches!(value, Value::None) => Value::Str(HIDDEN.into()),
            _ => value.clone(),
        }
    }

    /// Whether a field for passwords is shown somewhere in an instance.
    fn has_secret_field(&self, instance: &Rc<Scope>) -> bool {
        let Some(state) = self.windows.get(instance.inst().window as usize) else {
            return false;
        };
        let views = state.nodes.iter().flatten();
        views
            .filter(|view| is_secret(&state.scene, view.id))
            .any(|view| {
                let mut at = Some(view.scope.clone());
                while let Some(scope) = at {
                    if Rc::ptr_eq(&scope, instance) {
                        return true;
                    }
                    at = scope.above.borrow().upgrade();
                }
                false
            })
    }

    /// Whether a value can have a `TextRange` in it, up to so many steps into it. Most have none, and need no further look.
    fn has_range(&self, ty: TyId, deep: usize) -> bool {
        match self.program.types.get(ty) {
            Ty::Optional(inner) => self.has_range(*inner, deep),
            Ty::Struct(id, _) => {
                let decl = &self.program.structs[*id];
                let mut fields = decl.fields.iter();
                decl.name.as_str() == "TextRange"
                    || deep > 1 && fields.any(|field| self.has_range(field.ty, deep - 1))
            }
            _ => false,
        }
    }

    /// Goes on from another runtime: what was typed there stays a secret.
    pub(crate) fn go_on_hiding(&self, before: &Self) {
        let mut before = before.secrets.take().go_on();
        let new = self.secrets.take();
        new.whole.iter().for_each(|text| before.add(text, true));
        new.parts.iter().for_each(|text| before.add(text, false));
        self.secrets.replace(Keeper {
            fields: new.fields,
            ..before
        });
    }

    fn bound(&self) -> Rc<Bound> {
        let mut keeper = self.secrets.borrow_mut();
        let bound = &mut keeper.bound;
        let bound = bound.get_or_insert_with(|| Rc::new(Bound::of(&self.program)));
        bound.clone()
    }

    fn bound_in(&self, scope: &Rc<Scope>, bound: &Bound, texts: &mut Vec<Str>) {
        if scope.gone.get() {
            return;
        }
        let comp = scope.plan.comp;
        for cell in bound.cells(comp).filter(|_| scope.inst.is_some()) {
            let place = self.facts.places[comp][cell];
            let slot = scope.cells.get(place.index as usize);
            let is_own = place.block.is_none_or(|block| block == BlockId(0));
            if let Some(slot) = slot.filter(|_| is_own) {
                bound.texts(comp, cell, &slot.value.borrow(), texts);
            }
        }
        for inner in scopes_in(scope) {
            self.bound_in(&inner, bound, texts);
        }
    }
}

/// See [`Keeper`]. Everybody who can look at the program can add something.
pub(crate) type Kept = RefCell<Keeper>;

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(texts: &[&str]) -> Secrets {
        let mut keeper = Keeper::default();
        let field = (0, NodeId::from_u64(1 << 32).expect("a node"));
        for text in texts {
            keeper.is_in_field(field, &Str::new(text));
        }
        Secrets::of(&keeper)
    }

    #[test]
    fn a_password_is_hidden_wherever_it_is() {
        let secrets = typed(&["hunter2"]);
        for (text, expected) in [
            ("hunter2", "•••"),
            ("login(\"hunter2\")", "login(•••)"),
            (
                "Form(name: \"Ana\", word: \"hunter2\")",
                "Form(name: \"Ana\", word: •••)",
            ),
            ("your password is hunter2.", "your password is •••."),
            (
                "GET https://a.b/?q=hunter2&x=1",
                "GET https://a.b/?q=•••&x=1",
            ),
            ("xhunter2x", "x•••x"),
            ("Hunter", "Hunter"),
            ("", ""),
        ] {
            assert_eq!(secrets.hide(text), expected);
        }
    }

    #[test]
    fn a_password_is_known_in_every_form() {
        let secrets = typed(&["a\"$ü &b"]);
        assert_eq!(secrets.hide("x = \"a\\\"$ü &b\""), "x = •••");
        assert_eq!(secrets.hide("?p=a%22%24%C3%BC%20%26b&q"), "?p=•••&q");
        assert_eq!(secrets.hide("?p=a%22%24%C3%BC+%26b&q"), "?p=•••&q");
        // The program may take away spaces.
        assert_eq!(typed(&[" hunter2 "]).hide("\"hunter2\""), "•••");
    }

    #[test]
    fn what_is_typed_key_by_key_is_hidden_and_words_are_not() {
        let keys: Vec<String> = (1..=8).map(|n| "password"[..n].to_owned()).collect();
        let mut keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        keys.push("password1");
        let secrets = typed(&keys);
        assert_eq!(secrets.hide("change(\"pass\")"), "change(•••)");
        assert_eq!(secrets.hide("change(\"p\")"), "change(•••)");
        assert_eq!(secrets.hide("?q=pas"), "?q=•••");
        assert_eq!(
            secrets.hide("a passport, page 1 of 3"),
            "a passport, page 1 of 3"
        );
        assert_eq!(secrets.hide("password12"), "•••2");
        // It is still one when the field is empty again.
        let mut all = keys.clone();
        all.push("");
        assert_eq!(typed(&all).hide("was password1"), "was •••");
    }

    #[test]
    fn what_was_cut_shows_no_part_of_a_password() {
        let secrets = typed(&["correct horse"]);
        assert_eq!(secrets.hide("[\"a\", \"correct ho…"), "[\"a\", \"•••…");
        assert_eq!(secrets.hide("a corridor…"), "a corridor…");
    }

    #[test]
    fn short_ones_are_values_only() {
        let secrets = typed(&["12"]);
        assert_eq!(secrets.hide("12"), "•••");
        assert_eq!(
            secrets.hide("pin = \"12\", 12 items"),
            "pin = •••, 12 items"
        );
    }
}
