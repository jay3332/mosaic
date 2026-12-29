//! The rules of all views as one style sheet: views with the same rules share them, and the order is that of the cascade.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use mosaic_ir::Program;

use super::cascade::Cascade;
use super::look::LESS_MOTION;
use super::selector::{CLASS, Selector, Selectors};
use super::slot::{Format, Reading};
use super::state::{self, Hole, Reader};
use super::symbol::{CLOSE, EntryId, OPEN, Owner, Symbol, Symbols, replaced};
use super::view::ViewId;
use super::when::{Switch, What};

/// Values for one element under one condition.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Part {
    pub selectors: Vec<Selector>,
    pub values: Vec<(String, String)>,
}

impl Part {
    /// Whether it always applies to the outermost element.
    pub fn is_plain(&self) -> bool {
        let is_plain = |s: &Selector| {
            s.containers.is_empty()
                && [&s.media, &s.before, &s.after, &s.steps]
                    .iter()
                    .all(|text| text.is_empty())
        };
        // With a class that is switched on it is a condition.
        self.selectors.len() == 1 && is_plain(&self.selectors[0])
    }

    /// Of the weakest and of the strongest selector.
    fn strength(&self) -> (u32, u32) {
        let each = self.selectors.iter().map(Selector::strength);
        (
            each.clone().min().unwrap_or(CLASS),
            each.max().unwrap_or(CLASS),
        )
    }

    /// The texts of selectors, and of queries around them.
    fn selector_texts(&self) -> impl Iterator<Item = &str> {
        let selectors = self.selectors.iter().flat_map(|s| {
            let queries = s.containers.iter();
            queries.chain([&s.before, &s.class, &s.after])
        });
        selectors.map(String::as_str)
    }

    fn texts(&self) -> impl Iterator<Item = &str> {
        let values = self.values.iter().map(|(_, value)| value.as_str());
        self.selector_texts().chain(values)
    }

    fn map(&mut self, f: &dyn Fn(&str) -> String) {
        for s in &mut self.selectors {
            let queries = s.containers.iter_mut();
            for text in queries.chain([&mut s.before, &mut s.class, &mut s.after]) {
                *text = f(text);
            }
        }
        for (_, value) in &mut self.values {
            *value = f(value);
        }
    }
}

/// What the program sets for a view, by its slots.
pub(crate) type Set = BTreeSet<SetBy>;

/// A class or a value that the program sets.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum SetBy {
    Class(What),
    Value(u8, Reading),
}

impl PartialOrd for SetBy {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SetBy {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        format!("{self:?}").cmp(&format!("{other:?}"))
    }
}

/// The rules that a view adds to those of the one it is made of. Others can add the same.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub parts: Vec<Part>,
    /// Whether what is in front of the class has to go into `:where()`, for each part.
    pub weak: Vec<bool>,
    /// What other entries ask of views that have this one.
    asked: Set,
    pub views: Vec<ViewId>,
    /// Entries that have to come before it.
    lower: BTreeSet<EntryId>,
    /// Whether it has to come before another.
    is_lower: bool,
    /// Entries that a view has together with it.
    pub others: BTreeSet<EntryId>,
    /// What the program sets.
    pub set: Set,
    /// Values that are written into the element, with the property.
    pub inline: BTreeMap<SetBy, String>,
}

impl Entry {
    /// All texts in which names can be.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().flat_map(Part::texts)
    }
}

/// All entries.
pub(crate) struct Entries {
    pub all: Vec<Entry>,
    pub of: HashMap<ViewId, EntryId>,
    /// In the order in which they are written.
    pub order: Vec<EntryId>,
}

impl Entries {
    pub fn new(
        program: &Program,
        read: &Reader<'_>,
        cascade: &Cascade<'_, '_, '_>,
        selectors: &Selectors<'_, '_, '_>,
    ) -> Self {
        let web = cascade.web;
        let symbols = selectors.symbols;
        let ids: Vec<ViewId> = {
            let mut ids: Vec<ViewId> = cascade.written.keys().copied().collect();
            ids.sort_unstable();
            ids
        };
        let mut parts: HashMap<ViewId, Vec<Part>> = HashMap::new();
        for &view in &ids {
            let owner = |marker| {
                let id = ViewId(marker);
                if id == view {
                    Owner::Own
                } else {
                    Owner::View(id)
                }
            };
            let symbol = |hole| symbol_of(program, read, hole, &owner);
            let text = |text: &str| marked(text, read, symbols, &symbol);
            let switch = |s: &Switch| Symbol::Toggle(owner(s.owner), s.what);
            let mut own = Vec::new();
            for (when, rule) in cascade.own_rules(view) {
                let of = selectors.of(view, rule.element, &when, rule.contexts.as_deref(), &switch);
                if of.is_empty() {
                    continue;
                }
                let values = rule
                    .values
                    .iter()
                    .map(|(name, value)| (name.clone(), text(value)));
                add_part(&mut own, of, values.collect());
            }
            parts.insert(view, own);
        }

        // What views ask of each other is part of what makes them different.
        let mut asked: HashMap<ViewId, Set> = HashMap::new();
        for text in ids
            .iter()
            .flat_map(|view| &parts[view])
            .flat_map(Part::texts)
        {
            for symbol in symbols.in_text(text) {
                match symbol {
                    Symbol::Toggle(Owner::View(id), what) => {
                        asked.entry(id).or_default().insert(SetBy::Class(what));
                    }
                    Symbol::Value(Owner::View(id), slot, reading) => {
                        asked
                            .entry(id)
                            .or_default()
                            .insert(SetBy::Value(slot, reading));
                    }
                    _ => {}
                }
            }
        }

        let mut out = Self {
            all: Vec::new(),
            of: HashMap::new(),
            order: Vec::new(),
        };
        let mut known: HashMap<Vec<Part>, Vec<EntryId>> = HashMap::new();
        for &view in &ids {
            let chain = web.chain(view);
            let lower: Vec<EntryId> = chain[..chain.len() - 1]
                .iter()
                .map(|id| out.of[id])
                .collect();
            // Those that it is made of are known by now.
            let known_owner = |symbol: Symbol| match symbol {
                Symbol::Toggle(Owner::View(id), what) if chain.contains(&id) => {
                    Symbol::Toggle(Owner::Entry(out.of[&id]), what)
                }
                Symbol::Value(Owner::View(id), slot, reading) if chain.contains(&id) => {
                    Symbol::Value(Owner::Entry(out.of[&id]), slot, reading)
                }
                symbol => symbol,
            };
            let renamed = |text: &str| {
                replaced(text, OPEN, CLOSE, &mut |n| {
                    symbols.mark(known_owner(symbols.get(n)))
                })
            };
            let mut parts = parts.remove(&view).unwrap_or_default();
            parts.iter_mut().for_each(|part| part.map(&renamed));
            let asked = asked.remove(&view).unwrap_or_default();

            let same = known.entry(parts.clone()).or_default();
            let fits = |id: &&EntryId| {
                out.all[**id].asked == asked && !lower.iter().any(|l| out.is_before(**id, *l))
            };
            let id = same.iter().find(fits).copied().unwrap_or(out.all.len());
            if id == out.all.len() {
                same.push(id);
                out.all.push(Entry {
                    weak: vec![false; parts.len()],
                    parts,
                    set: asked.clone(),
                    asked,
                    views: Vec::new(),
                    lower: BTreeSet::new(),
                    is_lower: false,
                    others: BTreeSet::new(),
                    inline: BTreeMap::new(),
                });
            }
            out.all[id].views.push(view);
            out.all[id].lower.extend(&lower);
            for &lower in &lower {
                out.all[lower].is_lower = true;
            }
            out.of.insert(view, id);
            for &a in lower.iter().chain([&id]) {
                let others = lower.iter().chain([&id]).filter(|b| **b != a);
                let others: Vec<EntryId> = others.copied().collect();
                out.all[a].others.extend(others);
            }
        }
        out.put_in_order();
        let stacks: BTreeSet<Vec<EntryId>> = ids
            .iter()
            .map(|view| web.chain(*view).iter().map(|id| out.of[id]).collect())
            .collect();
        out.weaken(&stacks);
        out.find_set(symbols);
        out.find_inline(symbols, &stacks);
        out
    }

    /// Whether `a` has to come before `b`, or is it.
    fn is_before(&self, a: EntryId, b: EntryId) -> bool {
        if a == b || !self.all[a].is_lower {
            return a == b;
        }
        let mut seen = HashSet::new();
        let mut next = vec![b];
        while let Some(id) = next.pop() {
            let lower = &self.all[id].lower;
            if lower.contains(&a) {
                return true;
            }
            next.extend(lower.iter().filter(|id| seen.insert(**id)));
        }
        false
    }

    /// As they were made, as far as nothing has to come earlier.
    fn put_in_order(&mut self) {
        fn put(all: &[Entry], id: EntryId, done: &mut Vec<bool>, order: &mut Vec<EntryId>) {
            if std::mem::replace(&mut done[id], true) {
                return;
            }
            for lower in &all[id].lower {
                put(all, *lower, done, order);
            }
            order.push(id);
        }
        let mut done = vec![false; self.all.len()];
        for id in 0..self.all.len() {
            put(&self.all, id, &mut done, &mut self.order);
        }
    }

    /// What comes later has to win, so nothing before it that sets the same may be stronger.
    fn weaken(&mut self, stacks: &BTreeSet<Vec<EntryId>>) {
        let strength = |all: &[Entry], (entry, part): (EntryId, usize)| {
            let entry = &all[entry];
            if entry.weak[part] {
                (CLASS, CLASS)
            } else {
                entry.parts[part].strength()
            }
        };
        loop {
            let mut has_changed = false;
            for stack in stacks {
                let parts = stack
                    .iter()
                    .flat_map(|id| (0..self.all[*id].parts.len()).map(|i| (*id, i)));
                let parts: Vec<(EntryId, usize)> = parts.collect();
                for (i, &earlier) in parts.iter().enumerate() {
                    let (_, own) = strength(&self.all, earlier);
                    if own <= CLASS {
                        continue;
                    }
                    let is_beaten = parts[i + 1..].iter().any(|&later| {
                        strength(&self.all, later).0 < own
                            && share(
                                &self.all[earlier.0].parts[earlier.1],
                                &self.all[later.0].parts[later.1],
                            )
                    });
                    if is_beaten {
                        self.all[earlier.0].weak[earlier.1] = true;
                        has_changed = true;
                    }
                }
            }
            if !has_changed {
                break;
            }
        }
    }

    /// Finds everything that the program has to set.
    fn find_set(&mut self, symbols: &Symbols) {
        let mut found: Vec<(EntryId, SetBy)> = Vec::new();
        for (id, entry) in self.all.iter().enumerate() {
            for symbol in entry
                .parts
                .iter()
                .flat_map(Part::texts)
                .flat_map(|t| symbols.in_text(t))
            {
                let (owner, set) = match symbol {
                    Symbol::Toggle(owner, what) => (owner, SetBy::Class(what)),
                    Symbol::Value(owner, slot, reading) => (owner, SetBy::Value(slot, reading)),
                    _ => continue,
                };
                let owner = match owner {
                    Owner::Own => id,
                    Owner::Entry(id) => id,
                    Owner::View(view) => self.of[&view],
                };
                found.push((owner, set));
            }
        }
        for (id, set) in found {
            self.all[id].set.insert(set);
        }
    }

    /// A value that is all of one declaration, which nothing else has to win over, is written into the element.
    fn find_inline(&mut self, symbols: &Symbols, stacks: &BTreeSet<Vec<EntryId>>) {
        let mut later = vec![BTreeSet::new(); self.all.len()];
        for stack in stacks {
            for (i, id) in stack.iter().enumerate() {
                later[*id].extend(&stack[i + 1..]);
            }
        }
        for id in 0..self.all.len() {
            let mut uses: HashMap<SetBy, Vec<(usize, usize)>> = HashMap::new();
            for (p, part) in self.all[id].parts.iter().enumerate() {
                debug_assert!(
                    !part
                        .selector_texts()
                        .flat_map(|t| symbols.in_text(t))
                        .any(|s| matches!(s, Symbol::Value(..)))
                );
                for (v, (_, value)) in part.values.iter().enumerate() {
                    for symbol in symbols.in_text(value) {
                        if let Symbol::Value(Owner::Own, slot, reading) = symbol {
                            uses.entry(SetBy::Value(slot, reading))
                                .or_default()
                                .push((p, v));
                        }
                    }
                }
            }
            let mut removed: Vec<(usize, usize)> = Vec::new();
            for (set, uses) in uses {
                let [(p, v)] = uses.as_slice() else {
                    continue;
                };
                let entry = &self.all[id];
                let part = &entry.parts[*p];
                let (name, value) = &part.values[*v];
                let is_whole = value.starts_with("var(--")
                    && value.matches([OPEN, '(']).count() == 2
                    && value.ends_with(&format!("{CLOSE})"));
                let is_class =
                    part.is_plain() && symbols.in_text(&part.selectors[0].class) == [Symbol::Class];
                if !is_whole || !is_class || entry.asked.contains(&set) || name == LESS_MOTION {
                    continue;
                }
                let sets = |part: &Part| {
                    part.selectors.iter().any(|s| s.steps.is_empty())
                        && part.values.iter().any(|(other, _)| touches(name, other))
                };
                let mut rest = entry.parts.iter().enumerate();
                let in_own = rest.any(|(i, part)| {
                    sets(part)
                        && (i != *p
                            || part.values.iter().filter(|(n, _)| touches(name, n)).count() > 1)
                });
                let mut later = later[id].iter();
                let in_later = later.any(|e: &EntryId| self.all[*e].parts.iter().any(sets));
                if !in_own && !in_later {
                    let name = name.clone();
                    self.all[id].inline.insert(set, name);
                    removed.push((*p, *v));
                }
            }
            removed.sort_unstable();
            for (p, v) in removed.into_iter().rev() {
                self.all[id].parts[p].values.remove(v);
            }
            let entry = &mut self.all[id];
            let mut weak = std::mem::take(&mut entry.weak).into_iter();
            let mut kept = Vec::new();
            entry.parts.retain(|part| {
                let is_weak = weak.next().unwrap_or(false);
                if !part.values.is_empty() {
                    kept.push(is_weak);
                }
                !part.values.is_empty()
            });
            entry.weak = kept;
        }
    }
}

/// Adds a part. What moves on its own gets one for people who want that, and one for those who don't.
fn add_part(out: &mut Vec<Part>, selectors: Vec<Selector>, mut values: Vec<(String, String)>) {
    let of = |wanted: &str| {
        values
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, value)| value)
    };
    let is_for_all = of(LESS_MOTION).is_some() && of(LESS_MOTION) == of("animation");
    if is_for_all {
        values.retain(|(name, _)| name != LESS_MOTION);
    }
    let (moving, quiet): (Vec<_>, Vec<_>) = values
        .into_iter()
        .partition(|(name, _)| name == "animation" && !is_for_all || name == LESS_MOTION);
    if !quiet.is_empty() {
        match out.last_mut() {
            // Several conditions of one kind of element in a row often say the same.
            Some(last) if last.values == quiet => last.selectors.extend(selectors.iter().cloned()),
            _ => out.push(Part {
                selectors: selectors.clone(),
                values: quiet,
            }),
        }
    }
    for (name, value) in moving {
        let query = if name == LESS_MOTION {
            "reduce"
        } else {
            "no-preference"
        };
        let query = format!("(prefers-reduced-motion:{query})");
        let mut selectors = selectors.clone();
        selectors.retain_mut(|s| {
            if s.media.contains("prefers-reduced-motion") {
                return s.media.contains(&query);
            }
            s.media = if s.media.is_empty() {
                query.clone()
            } else {
                format!("{} and {query}", s.media)
            };
            true
        });
        if !selectors.is_empty() {
            out.push(Part {
                selectors,
                values: vec![("animation".into(), value)],
            });
        }
    }
}

/// Whether two parts say something about the same property of the same element.
fn share(a: &Part, b: &Part) -> bool {
    let steps = |part: &Part| part.selectors[0].steps.clone();
    steps(a) == steps(b)
        && a.values
            .iter()
            .any(|(name, _)| b.values.iter().any(|(other, _)| touches(name, other)))
}

/// Whether setting one property changes the other too.
fn touches(a: &str, b: &str) -> bool {
    let is_part = |a: &str, b: &str| a == "font" && b.starts_with("font-variant-");
    a == b || is_part(a, b) || is_part(b, a)
}

/// A text with marks for symbols in place of those for holes.
pub(crate) fn marked(
    text: &str,
    read: &Reader<'_>,
    symbols: &Symbols,
    symbol: &dyn Fn(Hole) -> Symbol,
) -> String {
    replaced(text, state::OPEN, state::CLOSE, &mut |number| {
        let symbol = symbol(read.hole(number));
        let is_name = matches!(symbol, Symbol::Keyframes(_) | Symbol::Container(_));
        let mark = symbols.mark(symbol);
        if is_name {
            mark
        } else {
            format!("var(--{mark})")
        }
    })
}

/// What stands for a hole.
pub(crate) fn symbol_of(
    program: &Program,
    read: &Reader<'_>,
    hole: Hole,
    owner: &dyn Fn(u32) -> Owner,
) -> Symbol {
    match hole {
        Hole::Token(id, reading) => {
            let texts = read.themes.modes.iter().map(|mode| {
                let value = read.themes.value(mode, id);
                let text = value.and_then(|value| read.constant(value, &reading));
                text.map_or_else(
                    || reading.format.unset().into(),
                    |text| with_unit(text, &reading.format),
                )
            });
            Symbol::Token(texts.collect(), program.tokens[id].name.to_string())
        }
        Hole::Slot(marker, slot, reading) => Symbol::Value(owner(marker), slot, reading),
        Hole::Keyframes(frames) => Symbol::Keyframes(frames),
        Hole::Container(comp) => Symbol::Container(comp),
    }
}

/// In a calculation, 0 needs a unit.
pub(crate) fn with_unit(text: String, format: &Format) -> String {
    match format {
        Format::Px | Format::SignedPx | Format::Limit if text == "0" => "0px".into(),
        Format::Percent | Format::SignedPercent if text == "0" => "0%".into(),
        _ => text,
    }
}
