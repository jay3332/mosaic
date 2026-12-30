//! Conditions as selectors and queries.

use std::rc::Rc;

use mosaic_abi::Interaction;
use mosaic_ir::style::Widths;

use super::cascade::{AROUND, Cascade, Context};
use super::form::Form;
use super::rules::Classes;
use super::symbol::{Owner, Symbol, Symbols};
use super::text::number;
use super::view::{Meaning, ViewId};
use super::web::Web;
use super::when::{All, Fact, Marker, Switch, Term, When, unfolded};

/// A selector for one element of a view, with the queries around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Selector {
    /// `@media`, without the word. Empty for none.
    pub media: String,
    /// `@container`, one for each component whose width is asked for. All of them have to hold.
    pub containers: Vec<String>,
    /// What is in front of the outermost element, with `>` or a space at the end.
    pub before: String,
    /// The class of the outermost element.
    pub class: String,
    /// More that has to be true of it.
    pub after: String,
    /// The way to the element: `>*` for each step. The element for a gradient isn't one of those.
    pub steps: String,
}

impl Selector {
    /// The text, with everything but the class in `:where()` if it has to be weak.
    pub fn text(&self, is_weak: bool) -> String {
        let Self {
            before,
            class,
            after,
            steps,
            ..
        } = self;
        if !is_weak {
            return format!("{before}{class}{after}{steps}");
        }
        let mut out = String::new();
        if let Some((last, _)) = before.char_indices().next_back() {
            out = format!(":where({}){}", &before[..last], &before[last..]);
        }
        out += class;
        if !after.is_empty() {
            out += &format!(":where({after})");
        }
        out + steps
    }

    /// How strong the selector is. A single class is as weak as one can be.
    pub fn strength(&self) -> u32 {
        strength(&self.before) + CLASS + strength(&self.after)
    }
}

/// How strong a class, an attribute or a pseudo-class is. The name of an element counts 1.
pub(crate) const CLASS: u32 = 1000;

/// How strong a selector is, as CSS counts it.
pub(crate) fn strength(selector: &str) -> u32 {
    let chars: Vec<char> = selector.chars().collect();
    let is_name = |i: usize| {
        let part = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii();
        chars.get(i).is_some_and(part)
    };
    let (mut sum, mut i) = (0, 0);
    while i < chars.len() {
        let start = i;
        i += 1;
        match chars[start] {
            '[' => {
                sum += CLASS;
                i = closing(&chars, start, '[', ']') + 1;
            }
            '.' => {
                sum += CLASS;
                while is_name(i) {
                    i += 1;
                }
            }
            ':' => {
                while is_name(i) {
                    i += 1;
                }
                let name: String = chars[start + 1..i].iter().collect();
                if chars.get(i) == Some(&'(') {
                    let end = closing(&chars, i, '(', ')');
                    let inside: String = chars[i + 1..end].iter().collect();
                    let most = super::rules::split_list(&inside)
                        .map(strength)
                        .max()
                        .unwrap_or(0);
                    sum += match name.as_str() {
                        "where" => 0,
                        "is" | "not" | "has" => most,
                        _ => CLASS,
                    };
                    i = end + 1;
                } else {
                    sum += CLASS;
                }
            }
            _ if is_name(start) => {
                sum += 1;
                while is_name(i) {
                    i += 1;
                }
            }
            _ => {}
        }
    }
    sum
}

/// Where a bracket ends.
fn closing(chars: &[char], start: usize, open: char, close: char) -> usize {
    let mut depth = 0;
    for (i, c) in chars.iter().enumerate().skip(start) {
        if *c == open {
            depth += 1;
        } else if *c == close {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    chars.len() - 1
}

/// What an element has to be, and what is around it.
#[derive(Default)]
struct Compound {
    before: String,
    after: String,
}

/// How the HTML says that a view is in a state.
enum Said {
    /// About the element of the view.
    Own(String),
    /// About the field in it, and about the element of the view.
    Field(String, String),
    /// About the element of the view, as long as nothing in it is like the second one.
    Except(String, String),
}

impl Said {
    /// About the element of the view.
    fn text(self) -> String {
        match self {
            Self::Own(text) | Self::Field(_, text) => text,
            Self::Except(own, inside) => match own
                .strip_suffix(')')
                .and_then(|own| own.split_once(":not("))
            {
                Some((state, not)) => format!("{state}:not({not},:has({inside}))"),
                None => format!("{own}:not(:has({inside}))"),
            },
        }
    }
}

/// What is in an element, as ways to elements without the first `>`. `:has` can't be in itself, so it takes several of them to say more about what is inside.
#[derive(Clone, Debug, Default)]
struct Inside {
    has: Vec<String>,
    has_not: Vec<String>,
}

impl Inside {
    /// The same for the element that `way` goes to.
    fn after(&self, way: &str) -> Self {
        let longer = |ways: &[String]| ways.iter().map(|w| format!("{way}>{w}")).collect();
        Self {
            has: longer(&self.has),
            has_not: longer(&self.has_not),
        }
    }

    fn and(&self, other: &Self) -> Self {
        Self {
            has: [&*self.has, &*other.has].concat(),
            has_not: [&*self.has_not, &*other.has_not].concat(),
        }
    }

    fn text(&self) -> String {
        let one = |way: &String| format!(":has(>{way})");
        let mut out: String = self.has.iter().map(one).collect();
        if !self.has_not.is_empty() {
            let ways: Vec<String> = self.has_not.iter().map(|way| format!(">{way}")).collect();
            out += &format!(":not(:has({}))", ways.join(","));
        }
        out
    }
}

/// Writes selectors for the views of a program.
pub(crate) struct Selectors<'s, 'a, 'p> {
    pub web: &'s Web<'a, 'p>,
    pub cascade: &'s Cascade<'s, 'a, 'p>,
    pub symbols: &'s Symbols,
    /// By node.
    pub meaning: &'s dyn Fn(ViewId) -> Rc<GroupMeaning>,
    /// The program can claim presses.
    pub can_claim: bool,
    /// The element that windows are in, and the selector for what is around everything.
    pub window: &'static str,
    pub root: &'static str,
    /// Some elements have a name that queries ask for.
    pub has_containers: bool,
}

/// Gives the symbol for a class that the program switches.
type SymbolOf<'s> = &'s dyn Fn(&Switch) -> Symbol;

/// What the HTML says about the state of a node, whatever calls add to it.
#[derive(Clone, Debug, Default)]
pub(crate) struct GroupMeaning {
    pub all: Vec<Meaning>,
    /// Something can be shown above everything else from inside of it.
    pub has_layer: bool,
}

impl GroupMeaning {
    /// Many calls of a component say the same, so each meaning is there once.
    pub fn new<'m>(meanings: impl Iterator<Item = &'m Meaning>, has_layer: bool) -> Self {
        let mut all: Vec<Meaning> = Vec::new();
        for meaning in meanings {
            if !all.contains(meaning) {
                all.push(meaning.clone());
            }
        }
        Self { all, has_layer }
    }
}

/// Words of which each is another way to say the same.
fn one_of(mut all: Vec<String>) -> String {
    all.sort();
    all.dedup();
    if all.len() == 1 {
        all.remove(0)
    } else {
        format!(":is({})", all.join(","))
    }
}

impl Selectors<'_, '_, '_> {
    /// Selectors for an element of a view under a condition, in some of the contexts of the view.
    pub fn of(
        &self,
        view: ViewId,
        element: usize,
        when: &When,
        contexts: Option<&[usize]>,
        switch: SymbolOf<'_>,
    ) -> Vec<Selector> {
        let node = self.web.node(view);
        let all_contexts = &self.cascade.contexts[&node];
        let mut steps = ">*".repeat(element);
        if element > 0 && self.cascade.settings[&node].has_helper {
            steps.replace_range(1..2, ":not(i)");
        }
        let arounds = match contexts {
            None => vec![String::new()],
            Some(some) => self.arounds(some, all_contexts),
        };
        let only_parent = match all_contexts.as_slice() {
            [context] => {
                let mut views = context.views();
                views.next().filter(|_| views.next().is_none())
            }
            _ => None,
        };
        let mut out = Vec::new();
        let mut compounds = Vec::with_capacity(when.0.len());
        for all in &when.0 {
            if let Some(compound) = self.compound(view, all, only_parent, switch) {
                compounds.push((all.clone(), compound));
                continue;
            }
            for all in unfolded(all).0 {
                match self.compound(view, &all, only_parent, switch) {
                    Some(compound) => compounds.push((all, compound)),
                    None => self.web.leave_unsaid(view),
                }
            }
        }
        for (all, compound) in &compounds {
            for around in &arounds {
                let mut before = page(all, self.root);
                before += if compound.before.is_empty() {
                    around
                } else {
                    &compound.before
                };
                let mut selector = Selector {
                    media: media(all),
                    containers: self.containers(all),
                    before,
                    class: format!(".{}", self.symbols.mark(Symbol::Class)),
                    after: compound.after.clone(),
                    steps: steps.clone(),
                };
                self.shorten(&mut selector, all, switch);
                if !out.contains(&selector) {
                    out.push(selector);
                }
            }
        }
        out
    }

    /// A class that is switched on for this view alone says which view it is.
    fn shorten(&self, selector: &mut Selector, all: &All, switch: SymbolOf<'_>) {
        let own = all
            .iter()
            .filter(|term| term.holds)
            .find_map(|term| match &term.fact {
                Fact::Switch(s) => {
                    Some(switch(s)).filter(|s| matches!(s, Symbol::Toggle(Owner::Own, _)))
                }
                _ => None,
            });
        if let Some(own) = own {
            let class = format!(".{}", self.symbols.mark(own));
            selector.after = selector.after.replacen(&class, "", 1);
            selector.class = class;
        }
    }

    /// What only one view has. What calls make of it are other views, which have its classes too.
    fn marker(&self, view: ViewId) -> String {
        let of = |id: ViewId| format!(".{}", self.symbols.mark(Symbol::View(id)));
        let is_used =
            |id: ViewId| self.web.window.contains(&id) || self.web.parents.contains_key(&id);
        let more = self.web.calls.get(&view).into_iter().flatten();
        let more: Vec<String> = more
            .filter(|id| is_used(**id) || self.web.calls.contains_key(id))
            .map(|id| of(*id))
            .collect();
        let not = if more.is_empty() {
            String::new()
        } else {
            format!(":not({})", more.join(","))
        };
        of(view) + &not
    }

    /// Conditions about a view. `None` if CSS has no way to say them.
    fn compound(
        &self,
        view: ViewId,
        all: &[Term],
        only_parent: Option<ViewId>,
        switch: SymbolOf<'_>,
    ) -> Option<Compound> {
        let meaning = (self.meaning)(self.web.node(view));
        let form = self.web.form(view);
        let mut out = Compound::default();
        let mut parent: Option<(ViewId, Vec<Term>)> = None;
        // Class names first, because they look best there.
        let is_class = |term: &&Term| matches!(term.fact, Fact::Switch(_)) && term.holds;
        let (first, rest): (Vec<&Term>, Vec<&Term>) = all.iter().partition(|term| is_class(term));
        for term in first.into_iter().chain(rest) {
            let text = match &term.fact {
                Fact::CanHover
                | Fact::DarkDevice
                | Fact::ReducedMotion
                | Fact::MoreContrast
                | Fact::Window(_)
                | Fact::Container(..)
                | Fact::Page(_) => continue,
                Fact::Around(attribute) => {
                    let list = format!("{attribute},{attribute} *");
                    out.after += &if term.holds {
                        format!(":is({list})")
                    } else {
                        format!(":not({list})")
                    };
                    continue;
                }
                Fact::State(what) => self.state(*what, form, &meaning).text(),
                Fact::Attribute(text) => (*text).to_string(),
                Fact::Switch(s) => format!(".{}", self.symbols.mark(switch(s))),
                Fact::Content(child, _, all) => {
                    let ways = self.inside(view, ViewId(*child), all, switch)?;
                    let ways: Vec<String> = ways.iter().map(Inside::text).collect();
                    match ways.as_slice() {
                        [way] => way.clone(),
                        _ if term.holds => format!(":is({})", ways.join(",")),
                        _ => ways.join(","),
                    }
                }
                Fact::Parent(id, all) => {
                    let id = ViewId(*id);
                    if !term.holds {
                        return None;
                    }
                    match &mut parent {
                        None => parent = Some((id, all.to_vec())),
                        Some((other, terms)) if *other == id => terms.extend(all.iter().cloned()),
                        // It is in one view only.
                        Some(_) => return None,
                    }
                    continue;
                }
            };
            out.after += &if term.holds {
                text
            } else {
                format!(":not({text})")
            };
        }
        if let Some((id, terms)) = parent {
            let around = self.compound(id, &terms, None, switch)?;
            let mut own = around.after;
            if only_parent != Some(id) {
                own = self.marker(id) + &own;
            } else if own.is_empty() {
                own = "*".into();
            }
            let steps = "*>".repeat(self.web.steps_to(id, view));
            out.before = format!("{}{own}>{steps}", around.before);
        }
        Some(out)
    }

    /// What says that a view with these conditions is directly in another one. Each of them is enough. `None` if CSS has no way to say it.
    fn inside(
        &self,
        from: ViewId,
        to: ViewId,
        all: &All,
        switch: SymbolOf<'_>,
    ) -> Option<Vec<Inside>> {
        let meaning = (self.meaning)(self.web.node(to));
        let form = self.web.form(to);
        // About the element of the view, about the field in it, and about what is in it.
        let mut simple = All::new();
        let (mut field, mut not_field) = (String::new(), Vec::new());
        let mut others: Vec<(String, String, bool)> = Vec::new();
        let mut deeper: Vec<(ViewId, bool, &All, bool)> = Vec::new();
        for term in all {
            match &term.fact {
                Fact::Content(child, is_once, all) => {
                    deeper.push((ViewId(*child), *is_once, all, term.holds));
                }
                Fact::State(what) => match (self.state(*what, form, &meaning), term.holds) {
                    (Said::Own(_), _) => simple.push(term.clone()),
                    (Said::Field(text, _), true) => field += &text,
                    (Said::Field(text, _), false) => not_field.push(text),
                    (Said::Except(own, inside), holds) => others.push((own, inside, holds)),
                },
                _ => simple.push(term.clone()),
            }
        }
        let compound = self.compound(to, &simple, None, switch)?;
        let steps = "*>".repeat(self.web.steps_to(from, to));
        let way = format!("{steps}{}{}", self.marker(to), compound.after);
        let mut ways = vec![(way, Inside::default())];
        for (own, inside, holds) in others {
            let each = |(way, more): &(String, Inside)| {
                let mut both = more.clone();
                if holds {
                    let way = way.clone() + &own;
                    both.has_not.push(format!("{way} {inside}"));
                    return vec![(way, both)];
                }
                both.has.push(format!("{way} {inside}"));
                vec![
                    (format!("{way}:not({own})"), more.clone()),
                    (way.clone(), both),
                ]
            };
            ways = ways.iter().flat_map(each).collect();
        }
        if !not_field.is_empty() {
            // The other element that can be there is for a gradient.
            not_field.push(".g".into());
            field += &format!(":not({})", not_field.join(","));
        }
        let mut out = Vec::new();
        for (way, more) in ways {
            let mut each = vec![more];
            for &(child, is_once, all, holds) in &deeper {
                let inside = self.inside(to, child, all, switch)?;
                if holds {
                    let both = |a: &Inside| {
                        inside
                            .iter()
                            .map(|b| a.and(&b.after(&way)))
                            .collect::<Vec<_>>()
                    };
                    each = each.iter().flat_map(both).collect();
                    continue;
                }
                for one in inside {
                    // Several of them could each say a part of it, and `:has` can't be in itself.
                    if !is_once && (one.has.len() > 1 || !one.has_not.is_empty()) {
                        return None;
                    }
                    // Something of it isn't there, or something is that may not be.
                    let without = |a: &Inside| {
                        let missing = one.has.iter().map(|deep| {
                            let mut a = a.clone();
                            a.has_not.push(format!("{way}>{deep}"));
                            a
                        });
                        let there = one.has_not.iter().map(|deep| {
                            let mut a = a.clone();
                            a.has.push(format!("{way}>{deep}"));
                            a
                        });
                        missing.chain(there).collect::<Vec<_>>()
                    };
                    each = each.iter().flat_map(without).collect();
                }
            }
            for mut one in each {
                if !field.is_empty() {
                    one.has.push(format!("{way}>{field}"));
                } else if !one.has.iter().any(|other| other.starts_with(&way)) {
                    one.has.insert(0, way.clone());
                }
                out.push(one);
            }
        }
        Some(out)
    }

    fn state(&self, what: Interaction, form: Form, meaning: &GroupMeaning) -> Said {
        let any = |is: fn(&Meaning) -> bool| meaning.all.iter().any(is);
        // A layer is in the element of the view that it belongs to, but not in the view.
        let outside = |state: &str| {
            if meaning.has_layer {
                Said::Except(state.into(), format!(".L{state}"))
            } else {
                Said::Own(state.into())
            }
        };
        match what {
            Interaction::Hovered => outside(":hover"),
            Interaction::Pressed if self.can_claim => {
                let layer = if meaning.has_layer { ",.L:active" } else { "" };
                Said::Except(
                    ":active:not([data-held] *)".into(),
                    format!("[data-held]{layer}"),
                )
            }
            Interaction::Pressed => outside(":active"),
            Interaction::Focused if form == Form::Field || any(|m| m.focus_inside) => {
                outside(":focus-within")
            }
            Interaction::Focused => Said::Own(":focus".into()),
            Interaction::FocusVisible if form == Form::Field => {
                Said::Field(":focus-visible".into(), ":has(:focus-visible)".into())
            }
            Interaction::FocusVisible => Said::Own(":focus-visible".into()),
            Interaction::Disabled if form == Form::Field => {
                if any(|m| m.disabled_around) {
                    Said::Field(
                        ":is(:disabled,[aria-disabled=true] *)".into(),
                        ":is(:has(:disabled),[aria-disabled=true] *)".into(),
                    )
                } else {
                    Said::Field(":disabled".into(), ":has(:disabled)".into())
                }
            }
            Interaction::Disabled if any(|m| m.disabled_around) => Said::Own(
                ":is(:disabled,[aria-disabled=true],:disabled *,[aria-disabled=true] *)".into(),
            ),
            Interaction::Disabled => {
                let of = |m: &Meaning| {
                    if m.has_disabled {
                        ":disabled"
                    } else {
                        "[aria-disabled=true]"
                    }
                };
                Said::Own(one_of(
                    meaning.all.iter().map(|m| of(m).to_string()).collect(),
                ))
            }
            Interaction::Selected => Said::Own(one_of(
                meaning.all.iter().map(|m| m.selected.to_string()).collect(),
            )),
            Interaction::Checked => Said::Own(one_of(
                meaning.all.iter().map(|m| m.checked.to_string()).collect(),
            )),
            Interaction::Carried => Said::Own("[data-carried]".into()),
            Interaction::Targeted => Said::Own("[data-targeted]".into()),
        }
    }

    /// One query for each component: a query looks at a single element, so two of them can't be joined with `and`.
    fn containers(&self, all: &All) -> Vec<String> {
        let mut asked: Vec<(Marker, Widths)> = all
            .iter()
            .filter_map(|term| match &term.fact {
                Fact::Container(comp, widths) => Some((*comp, *widths)),
                _ => None,
            })
            .collect();
        // The same ones in another order are the same query.
        asked.sort_by_key(|(comp, _)| *comp);
        let query = |(comp, widths): (Marker, Widths)| {
            let name = self
                .has_containers
                .then(|| self.symbols.mark(Symbol::Container(comp)) + " ");
            name.unwrap_or_default() + &range(widths)
        };
        asked.into_iter().map(query).collect()
    }

    /// Selectors for what is around a view, for some of the contexts that it can be in.
    fn arounds(&self, some: &[usize], all: &[Context]) -> Vec<String> {
        // The classes that the parent of the view has in the HTML.
        let classes = |context: &Context| -> Vec<Classes> {
            if context.parents.is_empty() {
                return vec![Classes::COLUMN];
            }
            if context.is_boxed {
                return vec![AROUND];
            }
            let of = |view: ViewId| self.cascade.place_by_classes(view).parent;
            context.views().map(of).collect()
        };
        let (mut ours, mut others) = (Vec::new(), Vec::new());
        for (i, context) in all.iter().enumerate() {
            let list = if some.contains(&i) {
                &mut ours
            } else {
                &mut others
            };
            list.extend(classes(context));
        }
        let is_in = |class: Classes, all: &[Classes]| all.iter().all(|c| c.has(class));
        let is_out = |class: Classes, all: &[Classes]| all.iter().all(|c| !c.has(class));
        let first = |all: &[Classes]| all.first().copied().unwrap_or_default();
        for class in first(&ours).each() {
            if is_in(class, &ours) && is_out(class, &others) {
                return vec![format!("{}>", self.symbols.layout(class))];
            }
        }
        for class in first(&others).each() {
            if is_in(class, &others) && is_out(class, &ours) {
                return vec![format!(":not({})>", self.symbols.layout(class))];
            }
        }
        let mut names = Vec::new();
        for (context, views) in Context::in_order(some.iter().map(|i| &all[*i])) {
            if views.is_empty() {
                names.push(format!("{}>", self.window));
            }
            for view in views {
                let steps = self.web.form(view).content() + usize::from(context.is_boxed);
                let steps = "*>".repeat(steps);
                names.push(format!("{}>{steps}", self.marker(view)));
            }
        }
        names
    }
}

/// Conditions about the `<html>` element.
fn page(all: &All, root: &str) -> String {
    let mut out = String::new();
    let mut has_not = false;
    for term in all {
        if let Fact::Page(attribute) = &term.fact {
            has_not |= !term.holds;
            out += &if term.holds {
                attribute.clone()
            } else {
                format!(":not({attribute})")
            };
        }
    }
    match (out.is_empty(), has_not) {
        (true, _) => out,
        (_, false) => out + " ",
        // Something else around it has no such attribute either.
        (_, true) => format!("{root}{out} "),
    }
}

/// How a page asks whether the person wants more contrast.
pub(super) const MORE_CONTRAST: &str = "(prefers-contrast:more)";

fn media(all: &All) -> String {
    let mut parts = Vec::new();
    for term in all {
        let part = match (&term.fact, term.holds) {
            (Fact::CanHover, true) => "(hover:hover)".to_string(),
            (Fact::CanHover, false) => "not (hover:hover)".into(),
            (Fact::DarkDevice, true) => "(prefers-color-scheme:dark)".into(),
            (Fact::DarkDevice, false) => "(prefers-color-scheme:light)".into(),
            (Fact::ReducedMotion, true) => "(prefers-reduced-motion:reduce)".into(),
            (Fact::ReducedMotion, false) => "(prefers-reduced-motion:no-preference)".into(),
            (Fact::MoreContrast, true) => MORE_CONTRAST.into(),
            // Less contrast is another answer than none.
            (Fact::MoreContrast, false) => format!("not {MORE_CONTRAST}"),
            (Fact::Window(widths), _) => range(*widths),
            _ => continue,
        };
        parts.push(part);
    }
    parts.sort();
    if parts.len() > 1 {
        for part in parts.iter_mut().filter(|part| part.starts_with("not")) {
            *part = format!("({part})");
        }
    }
    parts.join(" and ")
}

fn range(widths: Widths) -> String {
    let px = |v: f32| format!("{}px", number(f64::from(v)));
    match (widths.from.is_finite(), widths.below.is_finite()) {
        (true, true) => format!("({}<=width<{})", px(widths.from), px(widths.below)),
        (true, false) => format!("(width>={})", px(widths.from)),
        _ => format!("(width<{})", px(widths.below)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strength_is_that_of_css() {
        for (selector, expected) in [
            (".a", 1000),
            (".a.b:hover", 3000),
            (".R>.a", 2000),
            ("*>.a", 1000),
            ("body>.a", 1001),
            ("m-body>.a", 1001),
            (".root:not([data-dark=\"1\"]) .a", 3000),
            (":where(.a.b)>.c", 1000),
            (":not(.a.b,.c)", 2000),
            (":hover:not(:has(.L:hover))", 3000),
            ("[data-dark=\"1\"] .a", 2000),
            (":is([a=b],[a=b] *) .c", 2000),
        ] {
            assert_eq!(strength(selector), expected, "{selector}");
        }
    }

    #[test]
    fn has_is_never_in_itself() {
        let hovered = Said::Except(":hover".into(), ".L:hover".into());
        assert_eq!(hovered.text(), ":hover:not(:has(.L:hover))");
        let pressed = Said::Except(":active:not([data-held] *)".into(), "[data-held]".into());
        assert_eq!(
            pressed.text(),
            ":active:not([data-held] *,:has([data-held]))"
        );
        let inner = Inside {
            has: vec![".b:hover".into()],
            has_not: vec![".b:hover .L:hover".into()],
        };
        let outer = Inside {
            has: vec![".a".into()],
            has_not: Vec::new(),
        }
        .and(&inner.after(".a"));
        assert_eq!(
            outer.text(),
            ":has(>.a):has(>.a>.b:hover):not(:has(>.a>.b:hover .L:hover))"
        );
    }

    #[test]
    fn queries() {
        let of = |fact, holds| Term { fact, holds };
        let small = Widths {
            from: f32::NEG_INFINITY,
            below: 600.0,
        };
        let all = vec![of(Fact::CanHover, true), of(Fact::Window(small), true)];
        assert_eq!(media(&all), "(hover:hover) and (width<600px)");
        assert_eq!(media(&vec![of(Fact::CanHover, false)]), "not (hover:hover)");
        let between = Widths {
            from: 600.0,
            below: 900.0,
        };
        assert_eq!(range(between), "(600px<=width<900px)");
        assert_eq!(
            page(&vec![of(Fact::Page("[a]".into()), false)], ":root"),
            ":root:not([a]) "
        );
        assert_eq!(
            page(&vec![of(Fact::Page("[a]".into()), false)], ".root"),
            ".root:not([a]) "
        );
    }
}
