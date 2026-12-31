//! Stops for the keyboard at what scrolls sideways, on pages without a script.
//!
//! With a script, keys scroll such a view wherever the focus is. Without one that is left to the browser. Chrome and Firefox let the keyboard get to a view that
//! can be scrolled, but Safari doesn't. So the HTML says it, whether the contents are wider than their place or not: only a layout knows that.

use super::dom::{Dom, Id, What};

/// Only entries may be directly in these, so nothing with a role of its own can stand in between.
const WITH_ENTRIES: [&str; 10] = [
    "list", "listbox", "menu", "menubar", "ol", "row", "rowgroup", "tablist", "tree", "ul",
];

/// Rows can be in a part of these.
const TABLES: [&str; 3] = ["grid", "table", "treegrid"];

/// Makes a stop of each view in the page that only goes sideways, unless there is nothing in it or the program says something else about it.
pub(super) fn add(dom: &mut Dom, page: Id) {
    for id in dom.inside(page) {
        let is_sideways = dom.classes(id).iter().any(|class| class == "Sx");
        if !is_sideways || !has_contents(dom, id) || dom.around(id).any(|id| is_hidden(dom, id)) {
            continue;
        }
        let around = nearest_role(dom, id);
        let table = around
            .as_ref()
            .filter(|(_, role)| TABLES.contains(&&**role));
        let has_role = dom.attribute(id, "role").is_some();
        if dom.attribute(id, "tabindex").is_some() {
            // Between a table and its rows, what can have the focus is a part of the table.
            if table.is_some() && !has_role && has_rows(dom, id) {
                dom.set_attribute(id, "role", Some("rowgroup"));
            }
            continue;
        }
        dom.set_attribute(id, "tabindex", Some("0"));
        // What is around it often cuts off a ring that is outside.
        dom.set_style(id, "outline-offset", "-2px");
        if says_its_name(dom, outer(dom, id).unwrap_or(id)) {
            continue;
        }
        let name = name_of(dom, id).or_else(|| dom.attribute(table?.0, "aria-label"));
        let Some(name) = name.filter(|name| !name.is_empty()) else {
            continue;
        };
        if !has_role {
            let role = match &around {
                Some(_) if table.is_some() => {
                    if !has_rows(dom, id) {
                        continue;
                    }
                    "rowgroup"
                }
                Some((_, role)) if WITH_ENTRIES.contains(&&**role) => continue,
                // A `region` would be a landmark, and a page with ten tables would have ten more of them.
                _ => "group",
            };
            dom.set_attribute(id, "role", Some(role));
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

fn has_rows(dom: &Dom, id: Id) -> bool {
    let is_row = |id| dom.attribute(id, "role").as_deref() == Some("row");
    dom.inside(id).into_iter().any(is_row)
}

/// Nobody gets to it, or assistive technology doesn't know it.
fn is_hidden(dom: &Dom, id: Id) -> bool {
    dom.attribute(id, "inert").is_some()
        || dom.attribute(id, "aria-hidden").as_deref() == Some("true")
}

/// The first element of the view, if it has two.
fn outer(dom: &Dom, id: Id) -> Option<Id> {
    dom.parent(id).filter(|outer| {
        let classes = dom.classes(*outer);
        classes.iter().any(|class| class == "scroll")
    })
}

/// Whether it has a name, and a meaning with which a screen reader says it.
fn says_its_name(dom: &Dom, id: Id) -> bool {
    let has_meaning = dom.attribute(id, "role").is_some() || dom.name(id) != Some("div");
    has_meaning && dom.attribute(id, "aria-label").is_some()
}

/// Its own name, that of the element around it if the view has two, or that of the only thing in it, such as a table.
fn name_of(dom: &Dom, id: Id) -> Option<String> {
    let name = |id: Id| {
        dom.attribute(id, "aria-label")
            .filter(|name| !name.is_empty())
    };
    if let Some(name) = name(id).or_else(|| outer(dom, id).and_then(name)) {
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

/// The nearest view around it that has a role.
fn nearest_role(dom: &Dom, id: Id) -> Option<(Id, String)> {
    dom.around(id).skip(1).find_map(|id| {
        let tag = dom.name(id).filter(|tag| ["ul", "ol"].contains(tag));
        let role = dom.attribute(id, "role");
        Some((id, role.or_else(|| tag.map(str::to_owned))?))
    })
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
            // The view says its name already.
            (
                "<section class=scroll aria-label=Plan><div class=Sx><p>1</p><p>2</p></div></section>",
                format!(
                    "<section class=scroll aria-label=Plan><div {stop} {ring}><p>1</p><p>2</p></div></section>"
                ),
            ),
            // Without a name there is no role either.
            (
                "<div class=Sx><p>1</p><p aria-label=b>2</p></div>",
                format!("<div {stop} {ring}><p>1</p><p aria-label=b>2</p></div>"),
            ),
            // Rows belong to the table around them, whose name they have.
            (
                "<div role=table aria-label=a><div class=Sx><div role=row><p>1</p></div></div></div>",
                format!(
                    "<div role=table aria-label=a><div {stop} role=rowgroup aria-label=a {ring}><div role=row><p>1</p></div></div></div>"
                ),
            ),
            (
                "<div role=grid aria-label=a><div class=Sx tabindex=-1><div role=row><p>1</p></div></div></div>",
                "<div role=grid aria-label=a><div class=Sx tabindex=-1 role=rowgroup><div role=row><p>1</p></div></div></div>".to_owned(),
            ),
            (
                "<ul aria-label=a><div class=Sx aria-label=b><li>1</li></div></ul>",
                format!(
                    "<ul aria-label=a><div class=Sx aria-label=b tabindex=0 {ring}><li>1</li></div></ul>"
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
