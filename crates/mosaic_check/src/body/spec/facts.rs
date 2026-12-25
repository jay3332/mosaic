//! Names after a view, a state or a transition that nothing is known about.

use mosaic_base::{Diagnostic, FixStatus};
use mosaic_syntax::ast::Ident;

use super::super::Body;
use super::{ALL_TIMES, ANY, LISTS, MEASURES, OTHERS, SIZES, Subject, relations};
use crate::text::{list_of_names, similar};

/// What a fact is called here that people know by another name.
fn called(name: &str) -> Option<&'static str> {
    Some(match name {
        "w" => "width",
        "h" => "height",
        "x" | "start" | "min_x" => "left",
        "y" | "min_y" => "top",
        "end" | "max_x" => "right",
        "max_y" => "bottom",
        "is_visible" | "isVisible" | "shown" => "visible",
        "position" => "index",
        "state" => "states",
        "text" | "title" | "name" => "label",
        "buttons" | "inputs" | "links" | "fields" => "controls",
        "views" | "elements" | "subviews" | "nodes" | "all" => "descendants",
        "pictures" | "icons" => "images",
        "focusable" | "is_focusable" | "isFocusable" => "reachable_by_keyboard",
        _ => return None,
    })
}

/// How a spec says what others ask by a name.
fn said_otherwise(name: &str) -> Option<&'static str> {
    Some(match name {
        "truncated" | "is_truncated" | "isTruncated" | "clipped" | "ellipsized" => {
            "a text that is cut off has `t.width < t.natural_width`, and `t.overflow is .ellipsis` says that this is wanted"
        }
        "size" | "font" | "font_size" | "fontSize" | "color" | "background" | "opacity" => {
            "how a view looks is up to the theme; a spec knows its places and sizes, such as `v.width` and `v.height`, and `v.contrast`"
        }
        "accessible" | "is_accessible" | "isAccessible" => {
            "this is a function about the whole component: `accessible(self)`"
        }
        "fits" => "this is a function about the whole component: `fits(self)`",
        "no_dead_ends" => "this is a function about the whole component: `no_dead_ends(self)`",
        _ => return None,
    })
}

impl Body<'_, '_> {
    pub(super) fn unknown_fact(&mut self, subject: Subject, name: Ident) {
        let what = match subject {
            Subject::Component => "a component",
            Subject::View => "a view",
            Subject::State(_) => "a state",
            Subject::Turn(_) => "a transition",
        };
        let mut names: Vec<&str> = relations(subject).to_vec();
        match subject {
            Subject::Component | Subject::View => {
                names.extend(SIZES.iter().chain(&LISTS).chain(&OTHERS));
                if subject == Subject::Component {
                    names.extend(ALL_TIMES);
                }
            }
            Subject::State(comp) if comp != ANY => {
                let members = self.c.comps[comp].members.iter();
                let cells =
                    members.filter(|(_, m)| matches!(m.kind, crate::comps::InstanceKind::Cell(..)));
                names.extend(cells.map(|(name, _)| name.as_str()));
            }
            Subject::State(_) => {}
            Subject::Turn(_) => names.extend(["from", "to", "event"]),
        }
        names.sort_unstable();
        let text = name.name.as_str();
        let mut diagnostic = Diagnostic::error(
            "spec.fact",
            name.span,
            format!("nothing is known about `{text}` of {what}"),
        );
        let is_of_component = [&ALL_TIMES[..], &MEASURES]
            .iter()
            .any(|n| n.contains(&text));
        if subject == Subject::Component && ALL_TIMES.contains(&text) {
            diagnostic.message = format!("a layout or drawing has no {text}");
            self.report(diagnostic.note("it is placed and painted again from its parameters"));
            return;
        }
        if subject == Subject::View && is_of_component {
            self.report(diagnostic.note(format!(
                "only `self`, or a parameter with the type `Component`, has `{text}`"
            )));
            return;
        }
        if let Some(how) = said_otherwise(text) {
            self.report(diagnostic.note(how));
            return;
        }
        let better = called(text)
            .filter(|o| names.contains(o))
            .or_else(|| similar(text, names.iter().copied()));
        diagnostic = match better {
            Some(better) => diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                name.span,
                better,
            ),
            None => diagnostic.note(format!("there is {}", list_of_names(names.iter()))),
        };
        self.report(diagnostic);
    }
}
