//! Declarations and rules as text: shorthands where they are shorter, and with line breaks or without.

use std::collections::BTreeMap;

use super::rules::{Decl, split_list};
use super::{Target, Value};

/// How declarations can be put together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    /// The page can be shown from right to left, so start and end aren't left and right.
    pub can_mirror: bool,
    /// Nothing before these says anything about padding, borders and the like, which are 0 then.
    pub is_first: bool,
}

/// `[top, end, bottom, start]` in as few words as possible.
fn four(parts: [&str; 4]) -> String {
    let [top, end, bottom, start] = parts;
    match (end == start, top == bottom, top == end) {
        (true, true, true) => top.into(),
        (true, true, _) => format!("{top} {end}"),
        (true, ..) => format!("{top} {end} {bottom}"),
        _ => parts.join(" "),
    }
}

pub(super) fn two(first: &str, last: &str) -> String {
    if first == last {
        first.into()
    } else {
        format!("{first} {last}")
    }
}

/// Names of four sides: those that depend on the direction of text, those that don't, and those for two sides together.
struct Sides {
    logical: [&'static str; 4],
    physical: [&'static str; 4],
    /// Top and bottom, then start and end.
    pairs: Option<[&'static str; 2]>,
    all: &'static str,
    /// What a side is about which nothing is said.
    usual: &'static str,
}

const SIDES: [Sides; 6] = [
    Sides {
        logical: [
            "padding-block-start",
            "padding-inline-end",
            "padding-block-end",
            "padding-inline-start",
        ],
        physical: [
            "padding-top",
            "padding-right",
            "padding-bottom",
            "padding-left",
        ],
        pairs: Some(["padding-block", "padding-inline"]),
        all: "padding",
        usual: "0",
    },
    Sides {
        logical: [
            "margin-block-start",
            "margin-inline-end",
            "margin-block-end",
            "margin-inline-start",
        ],
        physical: ["margin-top", "margin-right", "margin-bottom", "margin-left"],
        pairs: Some(["margin-block", "margin-inline"]),
        all: "margin",
        usual: "0",
    },
    Sides {
        logical: super::rules::BORDER_WIDTHS,
        physical: [
            "border-top-width",
            "border-right-width",
            "border-bottom-width",
            "border-left-width",
        ],
        pairs: Some(["border-block-width", "border-inline-width"]),
        all: "border-width",
        usual: "0",
    },
    Sides {
        logical: super::rules::BORDER_COLORS,
        physical: [
            "border-top-color",
            "border-right-color",
            "border-bottom-color",
            "border-left-color",
        ],
        pairs: Some(["border-block-color", "border-inline-color"]),
        all: "border-color",
        usual: "currentColor",
    },
    Sides {
        logical: super::rules::BORDER_STYLES,
        physical: [
            "border-top-style",
            "border-right-style",
            "border-bottom-style",
            "border-left-style",
        ],
        pairs: Some(["border-block-style", "border-inline-style"]),
        all: "border-style",
        usual: "solid",
    },
    Sides {
        // The order of `border-radius`, which begins at the left.
        logical: [
            "border-start-start-radius",
            "border-start-end-radius",
            "border-end-end-radius",
            "border-end-start-radius",
        ],
        physical: [
            "border-top-left-radius",
            "border-top-right-radius",
            "border-bottom-right-radius",
            "border-bottom-left-radius",
        ],
        pairs: None,
        all: "border-radius",
        usual: "0",
    },
];

/// Values that a program sets for two or four sides alike are set once.
pub(super) fn sides_at_once(mut values: Vec<Value>) -> Vec<Value> {
    let mut join = |sides: &[&str], all: &str| {
        let place = |side: &&str| {
            let is_it = |v: &Value| matches!(&v.target, Target::Style(name) if name == side);
            values.iter().position(is_it)
        };
        let Some(places) = sides.iter().map(place).collect::<Option<Vec<_>>>() else {
            return;
        };
        let first = Value {
            target: Target::Style(all.to_owned()),
            ..values[places[0]].clone()
        };
        let is_same = |i: &usize| {
            let target = first.target.clone();
            let value = values[*i].clone();
            Value { target, ..value } == first
        };
        if places.iter().all(is_same) {
            values[places[0]] = first;
            let mut i = 0;
            values.retain(|_| {
                i += 1;
                !places[1..].contains(&(i - 1))
            });
        }
    };
    for sides in &SIDES {
        let [start, end, bottom, left] = sides.logical;
        join(&sides.logical, sides.all);
        if let Some([block, inline]) = sides.pairs {
            join(&[start, bottom], block);
            join(&[end, left], inline);
        }
    }
    values
}

/// Declarations in the shortest form that says the same.
pub(crate) fn combined(values: &[Decl], style: Style) -> Vec<Decl> {
    let mut all: BTreeMap<String, String> = values.iter().cloned().collect();
    for sides in &SIDES {
        combine_sides(&mut all, sides, style);
    }
    border(&mut all, style);
    let mut pair = |names: [&str; 2], together: &str| {
        if let (Some(first), Some(last)) = (all.get(names[0]), all.get(names[1])) {
            let value = two(first, last);
            names.iter().for_each(|name| drop(all.remove(*name)));
            all.insert(together.into(), value);
        }
    };
    pair(["row-gap", "column-gap"], "gap");
    pair(["overflow-x", "overflow-y"], "overflow");
    pair(["align-items", "justify-items"], "place-items");
    pair(["align-self", "justify-self"], "place-self");
    let flex = ["flex-grow", "flex-shrink", "flex-basis"];
    if let [Some(grow), Some(shrink), Some(basis)] = flex.map(|name| all.get(name).cloned()) {
        flex.iter().for_each(|name| drop(all.remove(*name)));
        let value = match (grow.as_str(), shrink.as_str(), basis.as_str()) {
            ("0", "0", "auto") => "none".into(),
            ("1", "1", "auto") => "auto".into(),
            ("0", "1", "auto") => "0 auto".into(),
            (grow, "1", "0%") => grow.into(),
            (grow, "1", basis) => format!("{grow} {basis}"),
            (grow, shrink, "0%") => format!("{grow} {shrink}"),
            _ => format!("{grow} {shrink} {basis}"),
        };
        // A basis of `0px` would be read as a shrink of 0 without its unit.
        all.insert("flex".into(), value);
    }
    if let (Some(row), Some(column)) = (all.get("grid-row"), all.get("grid-column")) {
        let value = format!("{row}/{column}");
        if value == "1/1" {
            all.remove("grid-row");
            all.remove("grid-column");
            all.insert("grid-area".into(), value);
        }
    }
    motion(&mut all);
    let shorter = [
        ("text-decoration-line", "text-decoration"),
        ("inset-block-start", "top"),
        ("inset-block-end", "bottom"),
    ];
    for (long, short) in shorter {
        if let Some(value) = all.remove(long) {
            all.insert(short.into(), value);
        }
    }
    // Shorthands come before what they would reset.
    let mut out: Vec<Decl> = all.into_iter().collect();
    out.sort_by_key(|(name, _)| usize::from(name.starts_with("--")));
    out
}

fn combine_sides(all: &mut BTreeMap<String, String>, sides: &Sides, style: Style) {
    let mut given = sides.logical.map(|name| all.get(name).cloned());
    let count = given.iter().flatten().count();
    if count == 0 {
        return;
    }
    if count > 1 && style.is_first {
        given = given.map(|value| Some(value.unwrap_or_else(|| sides.usual.into())));
    }
    let names: [&str; 4] = std::array::from_fn(|i| {
        let is_down = sides.pairs.is_some() && i % 2 == 0;
        if is_down || !style.can_mirror {
            sides.physical[i]
        } else {
            sides.logical[i]
        }
    });
    let single = |given: &[Option<String>; 4]| -> Vec<Decl> {
        let each = names.iter().zip(given);
        each.filter_map(|(name, value): (&&str, _)| Some(((*name).into(), value.clone()?)))
            .collect()
    };
    let mut forms = vec![single(&sides.logical.map(|name| all.get(name).cloned()))];
    if let [Some(top), Some(end), Some(bottom), Some(start)] = &given {
        let is_even = match sides.pairs {
            Some(_) => end == start,
            None => top == end && start == bottom,
        };
        if is_even || !style.can_mirror {
            forms.push(vec![(sides.all.into(), four([top, end, bottom, start]))]);
        }
        if let Some([down, across]) = sides.pairs {
            forms.push(vec![
                (down.into(), two(top, bottom)),
                (across.into(), two(start, end)),
            ]);
        }
    }
    if let (Some([down, across]), [top, end, bottom, start]) = (sides.pairs, &given) {
        let mut form = Vec::new();
        for (name, first, last, i) in [(down, top, bottom, 0), (across, start, end, 1)] {
            match (first, last) {
                (Some(first), Some(last)) => form.push((name.to_string(), two(first, last))),
                _ => {
                    let mut only: [Option<String>; 4] = Default::default();
                    only[i] = given[i].clone();
                    only[i + 2] = given[i + 2].clone();
                    form.extend(single(&only));
                }
            }
        }
        forms.push(form);
    }
    let length = |form: &Vec<Decl>| {
        form.iter()
            .map(|(n, v)| n.len() + v.len() + 2)
            .sum::<usize>()
    };
    let best = forms.into_iter().min_by_key(length).unwrap_or_default();
    sides
        .logical
        .iter()
        .for_each(|name| drop(all.remove(*name)));
    all.extend(best);
}

/// `width 1s ease,height 1s ease` with the motion only once. Both parts stay in one rule, as `transition` resets the names.
fn motion(all: &mut BTreeMap<String, String>) {
    let Some(value) = all.get("transition") else {
        return;
    };
    let each: Option<Vec<(&str, &str)>> =
        split_list(value).map(|one| one.split_once(' ')).collect();
    let Some([(_, first), others @ ..]) = each.as_deref() else {
        return;
    };
    if !others.is_empty() && others.iter().all(|(_, motion)| motion == first) {
        let names: Vec<&str> = each.iter().flatten().map(|(name, _)| *name).collect();
        let (names, motion) = (names.join(","), (*first).to_owned());
        all.insert("transition".into(), motion);
        all.insert("transition-property".into(), names);
    }
}

/// Width, style and color of a border at once.
fn border(all: &mut BTreeMap<String, String>, style: Style) {
    let line = all.get("border-style").cloned();
    let line = line.or_else(|| style.is_first.then(|| "solid".to_string()));
    if let (Some(width), Some(line), Some(color)) =
        (all.get("border-width"), line, all.get("border-color"))
        && !width.contains(' ')
        && !line.contains(' ')
        && !color.contains(' ')
    {
        let value = format!("{width} {line} {color}");
        for name in ["border-width", "border-style", "border-color"] {
            all.remove(name);
        }
        all.insert("border".into(), value);
    }
}

/// Writes rules one after the other.
pub(crate) struct Writer {
    pub out: String,
    is_readable: bool,
    /// The queries around the last rule, which is still open.
    open: Vec<String>,
}

impl Writer {
    pub const fn new(is_readable: bool) -> Self {
        Self {
            out: String::new(),
            is_readable,
            open: Vec::new(),
        }
    }

    fn line(&mut self, text: &str) {
        if self.is_readable {
            for _ in 0..self.open.len() {
                self.out.push_str("  ");
            }
            self.out.push_str(text);
            self.out.push('\n');
        } else {
            self.out.push_str(text);
        }
    }

    /// Opens and closes queries until exactly these are around.
    pub fn inside(&mut self, queries: &[String]) {
        let same = self
            .open
            .iter()
            .zip(queries)
            .take_while(|(a, b)| a == b)
            .count();
        while self.open.len() > same {
            self.open.pop();
            self.line("}");
        }
        for query in &queries[same..] {
            let text = if self.is_readable {
                format!("{query} {{")
            } else {
                format!("{query}{{")
            };
            self.line(&text);
            self.open.push(query.clone());
        }
    }

    /// Something that isn't a rule with declarations.
    pub fn raw(&mut self, text: &str) {
        self.line(text);
    }

    pub fn note(&mut self, note: &str) {
        if self.is_readable {
            self.line(&format!("/* {note} */"));
        }
    }

    pub fn rule(&mut self, selector: &str, decls: &[Decl]) {
        if decls.is_empty() {
            return;
        }
        if self.is_readable {
            let decls: Vec<String> = decls.iter().map(|(n, v)| format!("{n}: {v};")).collect();
            self.line(&format!(
                "{} {{ {} }}",
                selector.replace(',', ", "),
                decls.join(" ")
            ));
        } else {
            let decls: Vec<String> = decls.iter().map(|(n, v)| format!("{n}:{v}")).collect();
            self.line(&format!("{selector}{{{}}}", decls.join(";")));
        }
    }

    pub fn finish(mut self) -> String {
        self.inside(&[]);
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(values: &[(&str, &str)], can_mirror: bool, is_first: bool) -> String {
        let values: Vec<Decl> = values
            .iter()
            .map(|(n, v)| ((*n).into(), (*v).into()))
            .collect();
        let decls = combined(
            &values,
            Style {
                can_mirror,
                is_first,
            },
        );
        decls
            .iter()
            .map(|(n, v)| format!("{n}:{v}"))
            .collect::<Vec<_>>()
            .join(";")
    }

    const PADDING: [&str; 4] = [
        "padding-block-start",
        "padding-inline-end",
        "padding-block-end",
        "padding-inline-start",
    ];

    fn padding(values: [&str; 4], can_mirror: bool, is_first: bool) -> String {
        let values: Vec<(&str, &str)> = PADDING
            .into_iter()
            .zip(values)
            .filter(|v| !v.1.is_empty())
            .collect();
        text(&values, can_mirror, is_first)
    }

    #[test]
    fn sides_are_short_and_right() {
        assert_eq!(
            padding(["8px", "8px", "8px", "8px"], true, false),
            "padding:8px"
        );
        assert_eq!(
            padding(["8px", "12px", "8px", "12px"], true, false),
            "padding:8px 12px"
        );
        assert_eq!(
            padding(["1px", "2px", "3px", "4px"], false, false),
            "padding:1px 2px 3px 4px"
        );
        assert_eq!(
            padding(["1px", "2px", "3px", "4px"], true, false),
            "padding-block:1px 3px;padding-inline:4px 2px"
        );
        assert_eq!(padding(["1px", "", "", ""], true, false), "padding-top:1px");
        assert_eq!(
            padding(["", "1px", "", ""], true, false),
            "padding-inline-end:1px"
        );
        assert_eq!(
            padding(["", "1px", "", ""], false, false),
            "padding-right:1px"
        );
        // What isn't said is 0 only where nothing came before.
        assert_eq!(
            padding(["8px", "", "", "8px"], false, true),
            "padding:8px 0 0 8px"
        );
        assert_eq!(
            padding(["8px", "", "", "8px"], false, false),
            "padding-left:8px;padding-top:8px"
        );
        assert_eq!(
            padding(["", "8px", "", "8px"], true, false),
            "padding-inline:8px"
        );
    }

    #[test]
    fn borders_and_corners() {
        let widths = super::super::rules::BORDER_WIDTHS.map(|name| (name, "1px"));
        let mut all = widths.to_vec();
        all.extend(super::super::rules::BORDER_COLORS.map(|name| (name, "#abc")));
        assert_eq!(text(&all, true, true), "border:1px solid #abc");
        assert_eq!(
            text(&all, true, false),
            "border-color:#abc;border-width:1px"
        );
        all.extend(super::super::rules::BORDER_STYLES.map(|name| (name, "dashed")));
        assert_eq!(text(&all, true, false), "border:1px dashed #abc");
        // An edge with a color of its own.
        all[4].1 = "red";
        assert_eq!(
            text(&all, true, false),
            "border-color:red #abc #abc;border-style:dashed;border-width:1px"
        );
        let corners = SIDES[5].logical;
        let radius = |values: [&str; 4], mirror| {
            let values: Vec<(&str, &str)> = corners.into_iter().zip(values).collect();
            text(&values, mirror, false)
        };
        assert_eq!(radius(["8px"; 4], true), "border-radius:8px");
        assert_eq!(
            radius(["8px", "8px", "0", "0"], true),
            "border-radius:8px 8px 0 0"
        );
        assert_eq!(
            radius(["8px", "0", "0", "8px"], false),
            "border-radius:8px 0 0 8px"
        );
        assert!(radius(["8px", "0", "0", "8px"], true).starts_with("border-end-end-radius:0;"));
    }

    #[test]
    fn flex_and_others() {
        let flex = |grow, shrink, basis| {
            let values = [
                ("flex-grow", grow),
                ("flex-shrink", shrink),
                ("flex-basis", basis),
            ];
            text(&values, true, false)
        };
        assert_eq!(flex("1", "1", "0%"), "flex:1");
        assert_eq!(flex("0", "0", "auto"), "flex:none");
        assert_eq!(flex("0", "1", "auto"), "flex:0 auto");
        assert_eq!(flex("2", "1", "0px"), "flex:2 0px");
        assert_eq!(flex("2", "0", "auto"), "flex:2 0 auto");
        assert_eq!(
            text(&[("row-gap", "4px"), ("column-gap", "8px")], true, false),
            "gap:4px 8px"
        );
        assert_eq!(
            text(
                &[("overflow-x", "clip"), ("overflow-y", "clip")],
                true,
                false
            ),
            "overflow:clip"
        );
    }

    #[test]
    fn queries_are_shared() {
        let mut writer = Writer::new(false);
        let decl = |v: &str| vec![("top".to_string(), v.to_string())];
        let media = "@media(width<600px)".to_string();
        writer.rule(".a", &decl("0"));
        writer.inside(std::slice::from_ref(&media));
        writer.rule(".a", &decl("1px"));
        writer.inside(std::slice::from_ref(&media));
        writer.rule(".b", &decl("1px"));
        writer.inside(&[]);
        writer.rule(".c", &decl("0"));
        assert_eq!(
            writer.finish(),
            ".a{top:0}@media(width<600px){.a{top:1px}.b{top:1px}}.c{top:0}"
        );
    }
}
