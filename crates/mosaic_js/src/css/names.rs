//! Names of classes, custom properties, animations and containers: short ones where they are used often, or readable ones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mosaic_base::IndexVec;

use super::rules::reserved;
use super::sheet::{Entries, SetBy};
use super::symbol::{CLOSE, EntryId, OPEN, Owner, Symbol, Symbols, replaced};
use super::view::{View, ViewId};
use super::when::What;

/// Classes that the runtime has.
const CLASSES_OF_RUNTIME: [&str; 19] = [
    "away", "drag", "g", "e", "es", "ep", "leaves", "ad", "carry", "grip", "lifted", "turned",
    "carrying", "picture", "scene", "thing", "pinned", "back", "hears",
];

/// Custom properties with a meaning of their own.
pub(super) const PROPERTIES: [&str; 47] = [
    "room-w", "room-h", "room-x", "room-y", "no", "ring", "caret", "hint", "picked", "scrim",
    "dir", "paint", "edge-x", "edge-y", "fade", "fx", "fy", "fl", "ax", "ay", "ratio", "icon",
    "by", "least", "span", "in", "col", "n", "gx", "gy", "aw", "ah", "kt", "kb", "ks", "ke", "x",
    "y", "al", "ar", "ll", "lr", "cx", "cy", "cw", "ch", "ct",
];

/// The names that everything got.
#[derive(Default)]
pub(crate) struct Names {
    /// The class of an entry, if it needs one.
    pub entries: HashMap<EntryId, String>,
    pub toggles: HashMap<(EntryId, What), String>,
    pub values: HashMap<(EntryId, SetBy), String>,
    /// Classes that single views have, besides those of their entries.
    pub views: HashMap<ViewId, String>,
    /// By number of the symbol: tokens, animations and containers.
    others: HashMap<usize, String>,
    of: HashMap<ViewId, EntryId>,
}

/// `a` to `Z`, then two characters, and so on.
fn short(mut number: usize) -> String {
    const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const NEXT: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_";
    let mut text = String::from(char::from(FIRST[number % FIRST.len()]));
    number /= FIRST.len();
    while number > 0 {
        number -= 1;
        text.push(char::from(NEXT[number % NEXT.len()]));
        number /= NEXT.len();
    }
    text
}

/// Gives names that aren't taken.
struct Free {
    taken: HashSet<String>,
    next: usize,
    /// The first number that a readable name can have which is taken.
    numbers: HashMap<String, usize>,
    /// `c` is taken where `C` is.
    ignores_case: bool,
}

impl Free {
    fn new(taken: impl Iterator<Item = &'static str>) -> Self {
        Self {
            taken: taken.map(str::to_string).collect(),
            next: 0,
            numbers: HashMap::new(),
            ignores_case: false,
        }
    }

    /// The same for names that have to differ in more than capital letters.
    fn ignoring_case(taken: impl Iterator<Item = &'static str>) -> Self {
        let mut free = Self::new(taken);
        free.taken = (free.taken.iter())
            .map(|name| name.to_ascii_lowercase())
            .collect();
        free.ignores_case = true;
        free
    }

    fn take(&mut self, name: &str) -> bool {
        self.taken.insert(match self.ignores_case {
            true => name.to_ascii_lowercase(),
            false => name.to_owned(),
        })
    }

    fn short(&mut self) -> String {
        loop {
            let name = short(self.next);
            self.next += 1;
            // Extensions that hide advertisements hide what begins so.
            if !name.starts_with("ad") && self.take(&name) {
                return name;
            }
        }
    }

    /// The readable name, with a number if it is taken.
    fn readable(&mut self, name: &str) -> String {
        let name = kebab(name);
        if self.take(&name) {
            return name;
        }
        let mut next = self.numbers.get(&name).copied().unwrap_or(2);
        loop {
            let numbered = format!("{name}-{next}");
            next += 1;
            if self.take(&numbered) {
                self.numbers.insert(name, next);
                return numbered;
            }
        }
    }
}

fn kebab(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        match c {
            c if c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()),
            _ if out.is_empty() || out.ends_with('-') => {}
            _ => out.push('-'),
        }
    }
    let out = out.trim_end_matches('-');
    match out.chars().next() {
        None => "view".into(),
        Some(c) if c.is_ascii_digit() => format!("_{out}"),
        _ => out.into(),
    }
}

/// Something that needs a class.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Named {
    Entry(EntryId),
    /// The number of the toggle in its entry.
    Toggle(EntryId, usize),
    View(ViewId),
}

impl Names {
    /// Finds names for all that is in the entries, and in `more` texts that belong to none. No class is called `taken`, which only elements for other pages have.
    pub fn new(
        entries: &Entries,
        symbols: &Symbols,
        views: &IndexVec<ViewId, View>,
        more: &[String],
        dev: bool,
        taken: Option<&'static str>,
    ) -> Self {
        let mut names = Self {
            of: entries.of.clone(),
            ..Self::default()
        };
        // How often each occurs in the sheet, and in how many views.
        let mut classes: BTreeMap<Named, usize> = BTreeMap::new();
        let mut others: BTreeMap<usize, usize> = BTreeMap::new();
        let mut unique: BTreeSet<ViewId> = BTreeSet::new();
        let toggles = |id: EntryId| {
            let set = entries.all[id].set.iter();
            set.filter_map(|set| match set {
                SetBy::Class(what) => Some(*what),
                SetBy::Value(..) => None,
            })
        };
        for &id in &entries.order {
            for symbol in entries.all[id]
                .texts()
                .flat_map(|text| symbols.numbers(text))
            {
                let named = match symbols.get(symbol) {
                    Symbol::Class => Named::Entry(id),
                    Symbol::View(view) => {
                        let entry = entries.of[&view];
                        if entries.all[entry].views == [view] {
                            Named::Entry(entry)
                        } else {
                            unique.insert(view);
                            Named::View(view)
                        }
                    }
                    Symbol::Toggle(owner, what) => {
                        let entry = names.entry_of(owner, id);
                        let number = toggles(entry).position(|other| other == what);
                        Named::Toggle(entry, number.unwrap_or(0))
                    }
                    Symbol::Value(..) => continue,
                    _ => {
                        *others.entry(symbol).or_default() += 1;
                        continue;
                    }
                };
                *classes.entry(named).or_default() += 1;
            }
        }
        for symbol in more.iter().flat_map(|text| symbols.numbers(text)) {
            *others.entry(symbol).or_default() += 1;
        }
        let places = entries.order.iter().enumerate();
        let places: HashMap<EntryId, usize> = places.map(|(place, id)| (*id, place)).collect();
        let mut list: Vec<(Named, usize)> = classes.into_iter().collect();
        for (named, count) in &mut list {
            if let Named::Entry(id) = named {
                *count += entries.all[*id].views.len();
            }
        }
        list.sort_by_key(|(named, count)| {
            let place = places[match named {
                Named::Entry(id) | Named::Toggle(id, _) => id,
                Named::View(view) => &entries.of[view],
            }];
            (if dev { 0 } else { usize::MAX - count }, place, *named)
        });
        let known = reserved().chain(CLASSES_OF_RUNTIME).chain(taken);
        // A page without a `<!doctype>` doesn't tell `c` from `C`, also in an element. Pages of Mosaic have one.
        let mut free = match taken {
            Some(_) => Free::ignoring_case(known),
            None => Free::new(known),
        };
        let view_name = |id: EntryId| views[entries.all[id].views[0]].name.clone();
        for (named, _) in list {
            let name = match named {
                _ if !dev => free.short(),
                Named::Entry(id) => free.readable(&view_name(id)),
                Named::Toggle(id, number) => {
                    let entry = names
                        .entries
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| view_name(id));
                    let what = toggles(id).nth(number).map(word).unwrap_or_default();
                    free.readable(&format!("{entry}-{what}"))
                }
                Named::View(view) => free.readable(&format!("{}-{}", views[view].name, view.0)),
            };
            match named {
                Named::Entry(id) => {
                    names.entries.insert(id, name);
                }
                Named::Toggle(id, number) => {
                    if let Some(what) = toggles(id).nth(number) {
                        names.toggles.insert((id, what), name);
                    }
                }
                Named::View(view) => {
                    names.views.insert(view, name);
                }
            }
        }
        names.name_others(symbols, others, dev);
        names.name_values(entries, symbols, dev);
        names
    }

    fn entry_of(&self, owner: Owner, own: EntryId) -> EntryId {
        match owner {
            Owner::Own => own,
            Owner::Entry(id) => id,
            Owner::View(view) => self.of[&view],
        }
    }

    fn name_others(&mut self, symbols: &Symbols, counts: BTreeMap<usize, usize>, dev: bool) {
        let mut properties = Free::new(PROPERTIES.into_iter());
        let mut animations = Free::new(["none"].into_iter());
        let mut containers = Free::new(["none", "and", "or", "not"].into_iter());
        let mut list: Vec<(usize, usize)> = counts.into_iter().collect();
        list.sort_by_key(|(symbol, count)| (std::cmp::Reverse(*count), *symbol));
        for (symbol, _) in list {
            let (free, name) = match symbols.get(symbol) {
                Symbol::Token(_, name) => (&mut properties, name),
                Symbol::Keyframes(_) => (&mut animations, "move".into()),
                _ => (&mut containers, "part".into()),
            };
            let name = if dev {
                free.readable(&name)
            } else {
                free.short()
            };
            self.others.insert(symbol, name);
        }
    }

    /// Each view with a value sets it itself, so only entries that a view has together need different names.
    fn name_values(&mut self, entries: &Entries, symbols: &Symbols, dev: bool) {
        for &id in &entries.order {
            let entry = &entries.all[id];
            let all_others = entry.others.iter().flat_map(|other| {
                let set = &entries.all[*other].set;
                set.iter()
                    .filter_map(|set| self.values.get(&(*other, set.clone())))
            });
            let mut taken: HashSet<String> = all_others.cloned().collect();
            for set in entry
                .set
                .iter()
                .filter(|set| !entry.inline.contains_key(*set))
            {
                let SetBy::Value(slot, reading) = set else {
                    continue;
                };
                let name = if dev {
                    // By the first property that uses it.
                    let value = Symbol::Value(Owner::Own, *slot, reading.clone());
                    let mut values = entry.parts.iter().flat_map(|part| &part.values);
                    let first = values.find(|(_, text)| symbols.in_text(text).contains(&value));
                    let first = first.map_or("value", |(name, _)| name.trim_start_matches('-'));
                    let mut names = std::iter::once(format!("its-{first}"))
                        .chain((2..).map(|n| format!("its-{first}-{n}")));
                    names.find(|name| !taken.contains(name))
                } else {
                    (0..)
                        .map(|n: u32| n.to_string())
                        .find(|name| !taken.contains(name))
                };
                let name = name.unwrap_or_default();
                taken.insert(name.clone());
                self.values.insert((id, set.clone()), name);
            }
        }
    }

    /// The class that says which view it is.
    fn marker(&self, view: ViewId) -> String {
        let own = self
            .views
            .get(&view)
            .or_else(|| self.entries.get(&self.of[&view]));
        own.cloned().unwrap_or_default()
    }

    /// A text with names in place of the marks. `own` is the entry that it belongs to.
    pub fn text(&self, text: &str, symbols: &Symbols, own: EntryId) -> String {
        replaced(text, OPEN, CLOSE, &mut |number| {
            let name = match symbols.get(number) {
                Symbol::Class => self.entries.get(&own),
                Symbol::Toggle(owner, what) => self.toggles.get(&(self.entry_of(owner, own), what)),
                Symbol::Value(owner, slot, reading) => {
                    let key = (self.entry_of(owner, own), SetBy::Value(slot, reading));
                    self.values.get(&key)
                }
                Symbol::View(view) => return self.marker(view),
                _ => self.others.get(&number),
            };
            debug_assert!(name.is_some(), "no name for {:?}", symbols.get(number));
            name.cloned().unwrap_or_default()
        })
    }

    /// Everything that isn't about a view, in the order of the alphabet. A token, an animation and a container can have the same name.
    pub fn others(&self) -> Vec<(&str, usize)> {
        let all = self.others.iter();
        let mut all: Vec<(&str, usize)> =
            all.map(|(symbol, name)| (name.as_str(), *symbol)).collect();
        all.sort_unstable();
        all
    }
}

/// A readable word for a class that is switched on.
fn word(what: What) -> String {
    match what {
        What::Slot(slot, test) => {
            let test = format!("{test:?}").to_lowercase().replace(['(', ')'], "");
            format!("{test}-{slot}")
        }
        What::SelfWidth(_) => "wide".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names_differ() {
        let names: Vec<String> = (0..10_000).map(short).collect();
        assert_eq!(names[0], "a");
        assert_eq!(names[51], "Z");
        assert_eq!(names[52], "aa");
        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
        assert!(names[..3000].iter().all(|name| name.len() <= 2));
    }

    #[test]
    fn a_page_without_a_doctype_tells_all_classes_apart() {
        let known = || reserved().chain(CLASSES_OF_RUNTIME);
        let mut free = Free::ignoring_case(known());
        let all: Vec<String> = (known().map(str::to_owned))
            .chain((0..500).map(|_| free.short()))
            .collect();
        let apart: HashSet<String> = all.iter().map(|name| name.to_lowercase()).collect();
        assert_eq!(apart.len(), all.len());
    }

    #[test]
    fn readable_names() {
        assert_eq!(kebab("PrimaryButton"), "primary-button");
        assert_eq!(kebab("color.text_muted"), "color-text-muted");
        assert_eq!(kebab("2 columns"), "_2-columns");
        assert_eq!(kebab("…"), "view");
        let mut free = Free::new(["row"].into_iter());
        assert_eq!(
            [free.readable("Row"), free.readable("Row")],
            ["row-2", "row-3"]
        );
    }
}
