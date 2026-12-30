//! Stops for the keyboard at what scrolls sideways, on pages without a script.
//!
//! With a script, keys scroll such a view wherever the focus is. Without one that is left to the browser. Chrome and Firefox let the keyboard get to a view that
//! can be scrolled, but Safari doesn't. So the HTML says it, whether the contents are wider than their place or not: only a layout knows that.

use super::dom::{Dom, Id, What};

/// Only entries, rows and cells may be directly in these, so nothing with a role of its own can stand in between.
const WITH_ENTRIES: [&str; 13] = [
    "grid", "list", "listbox", "menu", "menubar", "ol", "row", "rowgroup", "table", "tablist",
    "tree", "treegrid", "ul",
];

/// Makes a stop of each view in the page that only goes sideways, unless there is nothing in it.
pub(super) fn add(dom: &mut Dom, page: Id) {
    for id in dom.inside(page) {
        let is_sideways = dom.classes(id).iter().any(|class| class == "Sx");
        if !is_sideways
            || dom.attribute(id, "tabindex").is_some()
            || !has_contents(dom, id)
            || dom.around(id).any(|id| is_hidden(dom, id))
        {
            continue;
        }
        dom.set_attribute(id, "tabindex", Some("0"));
        // What is around it often cuts off a ring that is outside.
        dom.set_style(id, "outline-offset", "-2px");
        let has_role = dom.attribute(id, "role").is_some();
        if dom.attribute(id, "aria-label").is_some() && has_role {
            continue;
        }
        let Some(name) = name_of(dom, id) else {
            continue;
        };
        if !has_role {
            if is_between_entries(dom, id) {
                continue;
            }
            // A `region` would be a landmark, and a page with ten tables would have ten more of them.
            dom.set_attribute(id, "role", Some("group"));
        }
        dom.set_attribute(id, "aria-label", Some(&name));
    }
}

/// Whether there is more in it than the container of its children, which can also be the element itself.
fn has_contents(dom: &Dom, id: Id) -> bool {
    let is_container = dom.classes(id).iter().any(|class| class == "X");
    let mut elements = 0;
    for id in dom.inside(id) {
        match dom.what(id) {
            What::Element { .. } => elements += 1,
            What::Text(text) if !text.trim().is_empty() => return true,
            _ => {}
        }
    }
    elements > usize::from(!is_container)
}

/// Nobody gets to it, or assistive technology doesn't know it.
fn is_hidden(dom: &Dom, id: Id) -> bool {
    dom.attribute(id, "inert").is_some()
        || dom.attribute(id, "aria-hidden").as_deref() == Some("true")
}

/// Its own name, that of the element around it if the view has two, or that of the only thing in it, such as a table.
fn name_of(dom: &Dom, id: Id) -> Option<String> {
    let name = |id: Id| {
        dom.attribute(id, "aria-label")
            .filter(|name| !name.is_empty())
    };
    let outer = dom.parent(id).filter(|outer| {
        let classes = dom.classes(*outer);
        classes.iter().any(|class| class == "scroll")
    });
    if let Some(name) = name(id).or_else(|| outer.and_then(name)) {
        return Some(name);
    }
    let mut at = id;
    loop {
        let mut only = None;
        for child in dom.children(at) {
            match dom.what(*child) {
                What::Element { .. } if only.is_none() => only = Some(*child),
                What::Comment(_) => {}
                What::Text(text) if text.trim().is_empty() => {}
                _ => return None,
            }
        }
        at = only?;
        if let Some(name) = name(at) {
            return Some(name);
        }
    }
}

/// Whether the nearest role around it is one whose entries are in here.
fn is_between_entries(dom: &Dom, id: Id) -> bool {
    let mut around = dom.around(id).skip(1);
    let nearest = around.find_map(|id| {
        let tag = dom.name(id).filter(|tag| ["ul", "ol"].contains(tag));
        let role = dom.attribute(id, "role");
        role.or_else(|| tag.map(str::to_owned))
    });
    nearest.is_some_and(|role| WITH_ENTRIES.contains(&&*role))
}

#[cfg(test)]
mod tests {
    use super::super::html;
    use super::*;

    fn with_stops(text: &str) -> String {
        let mut dom = Dom::default();
        let page = dom.add(What::Fragment, true);
        html::read(&mut dom, page, text).expect("HTML");
        add(&mut dom, page);
        let mut out = String::new();
        html::write(&dom, page, None, &mut out).expect("HTML");
        out
    }

    #[test]
    fn what_goes_sideways_can_have_the_focus() {
        let stop = "class=Sx tabindex=0";
        let ring = "style=outline-offset:-2px";
        for (before, after) in [
            // The name of the only thing in it, or its own, which is at the element around it.
            (
                "<div class=Sx><div><div role=table aria-label=Prices><p>1</p></div></div></div>",
                format!(
                    "<div {stop} role=group aria-label=Prices {ring}><div><div role=table aria-label=Prices><p>1</p></div></div></div>"
                ),
            ),
            (
                "<div class=scroll aria-label=Plan><div class=Sx><p>1</p><p>2</p></div></div>",
                format!(
                    "<div class=scroll aria-label=Plan><div {stop} role=group aria-label=Plan {ring}><p>1</p><p>2</p></div></div>"
                ),
            ),
            // Without a name there is no role either.
            (
                "<div class=Sx><p>1</p><p aria-label=b>2</p></div>",
                format!("<div {stop} {ring}><p>1</p><p aria-label=b>2</p></div>"),
            ),
            // Rows belong to their table.
            (
                "<div role=table><div class=Sx aria-label=a><div role=row><p>1</p></div></div></div>",
                format!(
                    "<div role=table><div class=Sx aria-label=a tabindex=0 {ring}><div role=row><p>1</p></div></div></div>"
                ),
            ),
        ] {
            assert_eq!(with_stops(before), after);
        }
        for same in [
            "<div class=Sx></div>",
            "<div class=\"Sx X\"></div>",
            "<div class=Sx><div><!----></div></div>",
            "<div class=Sx tabindex=-1><p>1</p></div>",
            "<div class=\"Sy Sb\"><p>1</p></div>",
            "<div aria-hidden=true><div class=Sx><p>1</p></div></div>",
            "<div inert=\"\"><div class=Sx><p>1</p></div></div>",
        ] {
            assert!(!with_stops(same).contains("tabindex=0"), "{same}");
        }
    }
}
