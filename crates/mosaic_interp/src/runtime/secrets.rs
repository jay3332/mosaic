//! What is typed into fields for passwords, and where the device is. The program has it, but nobody else hears of it: neither tools nor whoever
//! reads what they say.
//!
//! What is hidden is found by what it is and not by where it is, because a password goes on from its field: into a state, an event, a request or
//! a line that is printed. So the runtime remembers what was in such a field, and [`Secrets::hide`] takes it out of every text that leaves the
//! program. What a program makes of a password, such as its length, is something else, and is told.
//!
//! What is selected in such a field also says how long the password is, but `3` can't be found in other texts. So it is hidden by where it is: in
//! every cell that the program hands to the `selection` of the field, and in the events of components with such a field in them. See
//! `Runtime::told`.
//!
//! What the program has given to the service `secrets`, or has got from it, is on the same list.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use mosaic_abi::{InputKind, NodeKind, PropId};
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_ir::{BlockId, CellId, CompId, Ty, TyId};
use mosaic_scene::{NodeId, Scene, Str, Value as SceneValue};
use mosaic_secrets::Kept as Given;
pub use mosaic_secrets::{HIDDEN, Secrets};

use super::Runtime;
use crate::instance::Scope;
use crate::views::scopes_in;
use crate::{Trap, Value};

mod bound;

use bound::Bound;

/// So many structs in each other are looked through for a `TextRange`.
const DEEP: usize = 4;

/// So many texts are remembered. Every key that somebody presses in such a field makes one.
const MOST: usize = 2000;

/// So many numbers of places are remembered, by themselves, because a device that is followed has a new place each second.
const PLACES: usize = 200;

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

/// Remembers for a runtime what was in its fields.
#[derive(Default)]
pub(crate) struct Keeper {
    /// Hidden wherever they are.
    whole: Vec<Rc<str>>,
    /// What was there on the way to something longer or to nothing: `hun` for `hunter2`. Many of these are words, so they are only hidden where
    /// they stand by themselves.
    parts: Vec<Rc<str>>,
    /// Where the device was, in degrees. Hidden wherever they are.
    places: VecDeque<Rc<str>>,
    /// All of `whole` and `parts`, each with whether it is hidden wherever it is.
    known: HashSet<(Rc<str>, bool)>,
    /// What is in each field now, by its window.
    fields: HashMap<(u32, NodeId), Str>,
    /// What the system keeps for the program.
    given: Given,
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

    fn secrets(&self) -> Secrets {
        let whole = self.whole.iter().chain(&self.places).map(|text| &**text);
        let parts = self.parts.iter().map(|text| &**text);
        Secrets::new(
            whole.chain(self.given.texts(true)),
            parts.chain(self.given.texts(false)),
        )
    }
}

impl Runtime {
    /// Somebody has typed something into a field, or the program has.
    pub(super) fn typed(&self, window: u32, node: NodeId, text: &Str) {
        if self.is_secret(window, node) {
            self.secrets.borrow_mut().is_in_field((window, node), text);
        }
    }

    /// The device is here. The numbers are about a person, so nobody else hears of them.
    pub(crate) fn hide_place(&self, latitude: f64, longitude: f64) {
        let places = &mut self.secrets.borrow_mut().places;
        for degrees in [latitude, longitude] {
            // Without a sign, so that `2.35° W` is hidden too.
            let text = float_to_string(degrees.abs());
            if !places.iter().any(|known| **known == *text) {
                places.push_back(text.into());
            }
        }
        while places.len() > PLACES {
            places.pop_front();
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
        keeper.secrets()
    }

    /// The program has given this to the service `secrets`, or has got it from there.
    pub(crate) fn keep_secret(&self, text: &str) {
        self.secrets.borrow_mut().given.add(text);
    }

    /// A line for whoever develops the program, without what the service `secrets` keeps.
    pub(super) fn without_secrets<'a>(&self, line: &'a str) -> Cow<'a, str> {
        self.secrets.borrow().given.secrets().hide(line)
    }

    /// The same for why the program stops.
    pub(super) fn stop_without_secrets(&self, trap: Trap) -> Trap {
        let keeper = self.secrets.borrow();
        match keeper.given.secrets() {
            secrets if secrets.is_empty() => trap,
            secrets => trap.without(&|text| secrets.hide(text).into_owned()),
        }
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
        before.places.extend(new.places);
        before.given.add_all(&new.given);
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
        keeper.secrets()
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
    fn what_the_system_keeps_is_hidden_too() {
        let mut keeper = Keeper::default();
        keeper.given.add("tok_4f9a81");
        let keeper = keeper.go_on();
        let said = keeper.secrets().hide("Bearer tok_4f9a81").into_owned();
        assert_eq!(said, "Bearer •••");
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
