//! Conditions as selectors and queries.

use mosaic_abi::Interaction;
use mosaic_ir::style::Widths;

use super::cascade::{Cascade, Context};
use super::layout::Form;
use super::rules::Classes;
use super::symbol::{Owner, Symbol, Symbols};
use super::text::number;
use super::view::{Meaning, ViewId};
use super::web::Web;
use super::when::{All, Fact, Switch, Term, When};

/// A selector for one element of a view, with the queries around it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Selector {
    /// `@media`, without the word. Empty for none.
    pub media: String,
    /// `@container`
    pub container: String,
    /// What is in front of the outermost element, with `>` or a space at the end.
    pub before: String,
    /// The class of the outermost element.
    pub class: String,
    /// More that has to be true of it.
    pub after: String,
    /// The way to the element: `>*` for each step.
    pub steps: String,
}

impl Selector {
    /// The text, with everything but the class in `:where()` if it has to be weak.
    pub fn text(&self, is_weak: bool) -> String {
        let Self { before, class, after, steps, .. } = self;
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
                    let most = super::rules::split_list(&inside).map(strength).max().unwrap_or(0);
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

/// Writes selectors for the views of a program.
pub(crate) struct Selectors<'s, 'a, 'p> {
    pub web: &'s Web<'a, 'p>,
    pub cascade: &'s Cascade<'s, 'a, 'p>,
    pub symbols: &'s Symbols,
    /// By node.
    pub meaning: &'s dyn Fn(ViewId) -> GroupMeaning,
    /// The program can claim presses.
    pub can_claim: bool,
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

/// Words of which each is another way to say the same.
fn one_of(mut all: Vec<String>) -> String {
    all.sort();
    all.dedup();
    if all.len() == 1 { all.remove(0) } else { format!(":is({})", all.join(",")) }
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
        let all_contexts = &self.cascade.contexts[&self.web.node(view)];
        let arounds = match contexts {
            None => vec![String::new()],
            Some(some) => self.arounds(some, all_contexts),
        };
        let only_parent = match all_contexts.as_slice() {
            [context] if context.parents.len() == 1 => Some(context.parents[0]),
            _ => None,
        };
        let mut out = Vec::new();
        for all in &when.0 {
            let Some(compound) = self.compound(view, all, only_parent, switch) else {
                debug_assert!(false, "a condition that no selector can say: {all:?}");
                continue;
            };
            for around in &arounds {
                let mut before = page(all);
                before += if compound.before.is_empty() { around } else { &compound.before };
                let mut selector = Selector {
                    media: media(all),
                    container: self.container(all),
                    before,
                    class: format!(".{}", self.symbols.mark(Symbol::Class)),
                    after: compound.after.clone(),
                    steps: ">*".repeat(element),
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
        let own = all.iter().filter(|term| term.holds).find_map(|term| match &term.fact {
            Fact::Switch(s) => Some(switch(s)).filter(|s| matches!(s, Symbol::Toggle(Owner::Own, _))),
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
        let is_used = |id: ViewId| {
            self.web.window.contains(&id) || self.web.parents.contains_key(&id)
        };
        let group = &self.web.group[&self.web.node(view)];
        let more = group.iter().filter(|id| self.web.views[**id].base == Some(view));
        let more: Vec<String> = more
            .filter(|id| is_used(**id) || self.web.views.iter().any(|v| v.base == Some(**id)))
            .map(|id| of(*id))
            .collect();
        let not = if more.is_empty() { String::new() } else { format!(":not({})", more.join(",")) };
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
                | Fact::Window(_)
                | Fact::Container(..)
                | Fact::Page(_) => continue,
                Fact::Around(attribute) => {
                    let list = format!("{attribute},{attribute} *");
                    out.after += &if term.holds { format!(":is({list})") } else { format!(":not({list})") };
                    continue;
                }
                Fact::State(what) => self.state(*what, form, &meaning),
                Fact::Attribute(text) => (*text).to_string(),
                Fact::Switch(s) => format!(".{}", self.symbols.mark(switch(s))),
                Fact::Content(child, all) => {
                    let path = self.path(view, ViewId(*child), all, switch)?;
                    format!(":has(>{path})")
                }
                Fact::Parent(id, all) => {
                    let id = ViewId(*id);
                    if !term.holds {
                        return None;
                    }
                    match &mut parent {
                        None => parent = Some((id, all.clone())),
                        Some((other, terms)) if *other == id => terms.extend(all.iter().cloned()),
                        // It is in one view only.
                        Some(_) => return None,
                    }
                    continue;
                }
            };
            out.after += &if term.holds { text } else { format!(":not({text})") };
        }
        if let Some((id, terms)) = parent {
            let around = self.compound(id, &terms, None, switch)?;
            let mut own = around.after;
            if only_parent != Some(id) {
                own = self.marker(id) + &own;
            } else if own.is_empty() {
                own = "*".into();
            }
            let steps = "*>".repeat(self.web.form(id).content());
            out.before = format!("{}{own}>{steps}", around.before);
        }
        Some(out)
    }

    /// The way from an element to one inside, without the first `>`.
    fn path(
        &self,
        from: ViewId,
        to: ViewId,
        all: &All,
        switch: SymbolOf<'_>,
    ) -> Option<String> {
        let (deeper, own): (Vec<&Term>, Vec<&Term>) =
            all.iter().partition(|term| matches!(term.fact, Fact::Content(..)));
        let own: All = own.into_iter().cloned().collect();
        let compound = self.compound(to, &own, None, switch)?;
        let steps = "*>".repeat(self.web.form(from).content());
        let mut path = format!("{steps}{}{}", self.marker(to), compound.after);
        match deeper.as_slice() {
            [] => {}
            [Term { fact: Fact::Content(child, all), holds: true }] => {
                path += ">";
                path += &self.path(to, ViewId(*child), all, switch)?;
            }
            // `:has` can't be in itself.
            _ => return None,
        }
        Some(path)
    }

    fn state(&self, what: Interaction, form: Form, meaning: &GroupMeaning) -> String {
        let any = |is: fn(&Meaning) -> bool| meaning.all.iter().any(is);
        // A layer is in the element of the view that it belongs to, but not in the view.
        let outside = |state: &str| {
            if meaning.has_layer { format!("{state}:not(:has(.L{state}))") } else { state.to_string() }
        };
        match what {
            Interaction::Hovered => outside(":hover"),
            Interaction::Pressed => {
                let mut text = outside(":active");
                if self.can_claim {
                    text += ":not([data-held] *,:has([data-held]))";
                }
                text
            }
            Interaction::Focused if form == Form::Field || any(|m| m.focus_inside) => {
                outside(":focus-within")
            }
            Interaction::Focused => ":focus".into(),
            Interaction::FocusVisible if form == Form::Field => ":has(:focus-visible)".into(),
            Interaction::FocusVisible => ":focus-visible".into(),
            Interaction::Disabled if form == Form::Field => {
                if any(|m| m.disabled_around) {
                    ":is(:has(:disabled),[aria-disabled=true] *)".into()
                } else {
                    ":has(:disabled)".into()
                }
            }
            Interaction::Disabled if any(|m| m.disabled_around) => {
                ":is(:disabled,[aria-disabled=true],:disabled *,[aria-disabled=true] *)".into()
            }
            Interaction::Disabled => {
                let of = |m: &Meaning| if m.has_disabled { ":disabled" } else { "[aria-disabled=true]" };
                one_of(meaning.all.iter().map(|m| of(m).to_string()).collect())
            }
            Interaction::Selected => {
                one_of(meaning.all.iter().map(|m| m.selected.to_string()).collect())
            }
            Interaction::Checked => {
                one_of(meaning.all.iter().map(|m| m.checked.to_string()).collect())
            }
        }
    }

    fn container(&self, all: &All) -> String {
        let query = |term: &Term| match &term.fact {
            Fact::Container(comp, widths) => Some((*comp, *widths)),
            _ => None,
        };
        match all.iter().find_map(query) {
            None => String::new(),
            Some((comp, widths)) => {
                let name = self.cascade.settings.values().any(|s| {
                    s.container.as_ref().is_some_and(|names| !names.is_empty())
                });
                let name = name.then(|| self.symbols.mark(Symbol::Container(comp)) + " ");
                name.unwrap_or_default() + &range(widths)
            }
        }
    }

    /// Selectors for what is around a view, for some of the contexts that it can be in.
    fn arounds(&self, some: &[usize], all: &[Context]) -> Vec<String> {
        // The classes that the parent of the view has in the HTML.
        let classes = |context: &Context| -> Vec<Classes> {
            if context.parents.is_empty() {
                return vec![Classes::COLUMN];
            }
            let of = |view: &ViewId| self.cascade.place_by_classes(*view).parent;
            context.parents.iter().map(of).collect()
        };
        let (mut ours, mut others) = (Vec::new(), Vec::new());
        for (i, context) in all.iter().enumerate() {
            let list = if some.contains(&i) { &mut ours } else { &mut others };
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
        for context in some.iter().map(|i| &all[*i]) {
            if context.parents.is_empty() {
                names.push("body>".to_string());
            }
            for view in &context.parents {
                let steps = "*>".repeat(self.web.form(*view).content());
                names.push(format!("{}>{steps}", self.marker(*view)));
            }
        }
        names
    }
}

/// Conditions about the `<html>` element.
fn page(all: &All) -> String {
    let mut out = String::new();
    let mut has_not = false;
    for term in all {
        if let Fact::Page(attribute) = &term.fact {
            has_not |= !term.holds;
            out += &if term.holds { attribute.clone() } else { format!(":not({attribute})") };
        }
    }
    match (out.is_empty(), has_not) {
        (true, _) => out,
        (_, false) => out + " ",
        // Something else around it has no such attribute either.
        (_, true) => format!(":root{out} "),
    }
}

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
    fn queries() {
        let of = |fact, holds| Term { fact, holds };
        let small = Widths { from: f32::NEG_INFINITY, below: 600.0 };
        let all = vec![of(Fact::CanHover, true), of(Fact::Window(small), true)];
        assert_eq!(media(&all), "(hover:hover) and (width<600px)");
        assert_eq!(media(&vec![of(Fact::CanHover, false)]), "not (hover:hover)");
        let between = Widths { from: 600.0, below: 900.0 };
        assert_eq!(range(between), "(600px<=width<900px)");
        assert_eq!(page(&vec![of(Fact::Page("[a]".into()), false)]), ":root:not([a]) ");
    }
}
