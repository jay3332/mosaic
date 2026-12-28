//! The two forms of the answer.

use mosaic_base::json::Json;
use mosaic_base::obj;

use super::things::Change;
use super::{Diff, Difference, How, Thing, What, When};
use crate::answer::{Answer, Exit};
use crate::report::{count, thousands};
use crate::style::{Style, printable};

/// As many differences of one thing are written as text. Who asks for one component gets all of them, and programs always do.
const LISTED: usize = 10;
/// As many errors of the older version. The rest follows from them more often than not.
const ERRORS: usize = 3;

impl Answer for Diff {
    fn text(&self, style: Style) -> String {
        let mut out = format!(
            "{} since {} {}\n",
            style.bold(&printable(&self.name)),
            self.commit.id,
            style.dim(&format!("{:?}", printable(&self.commit.title)))
        );
        let headings = [
            (
                How::Accident,
                false,
                "different, though nobody has changed them",
            ),
            (
                How::Changed,
                true,
                "changed in a way that breaks those who use them",
            ),
            (How::Gone, true, "gone"),
            (How::Changed, false, "changed"),
            (How::New, false, "new"),
        ];
        for (how, breaks, heading) in headings {
            let fits = |thing: &&Thing| {
                thing.how == how && (thing.breaks() == breaks || how == How::Accident)
            };
            let things: Vec<&Thing> = self.things.iter().filter(fits).collect();
            if !things.is_empty() {
                out.push_str(&format!("\n{}\n", style.bold(heading)));
            }
            // One theme can change every component.
            let mut groups: Vec<Vec<&Thing>> = Vec::new();
            for thing in things {
                let is_same = |group: &&mut Vec<&Thing>| {
                    how == How::Accident && group[0].because_of == thing.because_of
                };
                match groups.iter_mut().find(is_same) {
                    Some(group) => group.push(thing),
                    None => groups.push(vec![thing]),
                }
            }
            groups
                .iter()
                .for_each(|group| self.things_text(group, style, &mut out));
        }
        if !self.weaker.is_empty() {
            out.push_str(&format!("\n{}\n", style.bold("specs that promise less")));
        }
        for weaker in &self.weaker {
            let accepted = if weaker.is_approved {
                "  accepted with `mosaic approve`"
            } else {
                ""
            };
            out.push_str(&format!("  {}{accepted}\n", weaker.name));
            for (what, place) in &weaker.lost {
                out.push_str(&format!("    {}  {}\n", printable(what), style.dim(place)));
            }
        }
        if !self.allowed.is_empty() {
            out.push_str(&format!(
                "\n{}\n",
                style.bold("warnings that are allowed now")
            ));
        }
        for one in &self.allowed {
            let reason = printable(&one.reason);
            out.push_str(&format!(
                "  {}  {reason}  {}\n",
                one.code,
                style.dim(&one.place)
            ));
        }
        let mut end = String::new();
        if let Some((was, is)) = self.size {
            let more = is as i64 - was as i64;
            let sign = if more > 0 { "+" } else { "-" };
            let more = thousands(more.unsigned_abs() as usize);
            let size = format!(
                "{} → {} bytes ({sign}{more})",
                thousands(was),
                thousands(is)
            );
            end.push_str(&format!("the program for the web: {size}\n"));
        }
        if !self.others.is_empty() {
            let names = printable(&self.others.join(", ")).into_owned();
            end.push_str(&format!("also changed: {names}\n"));
        }
        let mut told: Vec<&str> = Vec::new();
        for (_, why) in &self.left_out {
            // Those with the same reason are on one line.
            if told.contains(&why.as_str()) {
                continue;
            }
            told.push(why);
            let same = self.left_out.iter().filter(|(_, other)| other == why);
            let names = and(&same.map(|(name, _)| name.clone()).collect::<Vec<_>>());
            end.push_str(&format!(
                "not compared: {}\n",
                printable(&format!("{names}, because {why}"))
            ));
        }
        for error in self.errors.iter().take(ERRORS) {
            end.push_str(&format!("  {}\n", printable(error)));
        }
        if let Some(more @ 1..) = self.errors.len().checked_sub(ERRORS) {
            end.push_str(&format!("  and {}\n", count(more, "more error")));
        }
        let is_nothing_told =
            self.things.is_empty() && self.weaker.is_empty() && self.errors.is_empty();
        match (is_nothing_told, self.same) {
            (false, 0) if self.things.is_empty() && self.weaker.is_empty() => {
                end.push_str("nothing was compared\n");
            }
            (true, 0) => end.push_str("nothing behaves differently\n"),
            (true, same) => {
                end.push_str(&format!(
                    "nothing behaves differently: {} as before\n",
                    count(same, "component")
                ));
            }
            (false, 0) => {}
            (false, same) => end.push_str(&format!("as before: {}\n", count(same, "component"))),
        }
        if !end.is_empty() {
            out.push('\n');
        }
        out + &end
    }

    fn json(&self) -> Json {
        let things = self.things.iter().map(thing_json);
        let weaker = self.weaker.iter().map(|weaker| {
            let lost = weaker.lost.iter();
            let lost = lost
                .map(|(what, place)| obj! { "what" => what.as_str(), "source" => place.as_str() });
            obj! {
                "name" => weaker.name.as_str(),
                "lost" => Json::Arr(lost.collect()),
                "approved" => weaker.is_approved,
            }
        });
        let allowed = self.allowed.iter().map(|one| {
            obj! {
                "code" => one.code.as_str(),
                "reason" => one.reason.as_str(),
                "source" => one.place.as_str(),
            }
        });
        let left_out = self.left_out.iter();
        let left_out =
            left_out.map(|(name, why)| obj! { "name" => name.as_str(), "why" => why.as_str() });
        let mut fields = vec![
            ("ok".to_owned(), Json::from(self.exit() == Exit::Fine)),
            ("package".to_owned(), self.name.as_str().into()),
            (
                "since".to_owned(),
                obj! {
                    "name" => self.since.as_str(),
                    "commit" => self.commit.id.as_str(),
                    "title" => self.commit.title.as_str(),
                },
            ),
            ("different".to_owned(), Json::Arr(things.collect())),
            ("weaker_specs".to_owned(), Json::Arr(weaker.collect())),
            ("allowed_warnings".to_owned(), Json::Arr(allowed.collect())),
            ("also_changed".to_owned(), texts(&self.others)),
            ("same".to_owned(), (self.same as u32).into()),
            ("not_compared".to_owned(), Json::Arr(left_out.collect())),
        ];
        if !self.errors.is_empty() {
            fields.push(("errors_before".to_owned(), texts(&self.errors)));
        }
        if let Some((was, is)) = self.size {
            fields.push((
                "bytes".to_owned(),
                obj! { "from" => was as f64, "to" => is as f64 },
            ));
        }
        Json::Obj(fields)
    }

    /// A difference is no problem by itself. Something that stops now is, and so is a spec that promises less until somebody accepts that.
    fn exit(&self) -> Exit {
        let is_weaker = self.weaker.iter().any(|weaker| !weaker.is_approved);
        match is_weaker || self.things.iter().any(Thing::stops) {
            true => Exit::Problem,
            false => Exit::Fine,
        }
    }
}

fn texts(all: &[String]) -> Json {
    Json::Arr(all.iter().map(|text| text.as_str().into()).collect())
}

/// `App`, `App and List`, `App, List and Row`
fn and(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl Diff {
    /// One thing, or several that are different for the same reason.
    fn things_text(&self, things: &[&Thing], style: Style, out: &mut String) {
        let first = things[0];
        let kind = match first.kind.name() {
            "component" | "app" if !matches!(first.how, How::New | How::Gone) => String::new(),
            kind => format!("{kind} "),
        };
        let because = match &first.because_of[..] {
            [] => String::new(),
            names => format!(", because of {}", and(names)),
        };
        let names: Vec<String> = things
            .iter()
            .map(|thing| style.name(&printable(&thing.name)))
            .collect();
        let place = if things.len() == 1 {
            style.dim(&first.place)
        } else {
            String::new()
        };
        out.push_str(format!("  {kind}{}{because}  {place}", and(&names)).trim_end());
        out.push('\n');
        for change in things.iter().flat_map(|thing| &thing.changes) {
            out.push_str(&format!("    {}\n", change_text(change, style)));
        }
        let lines = Line::all(things);
        let listed = if self.things.len() == 1 {
            usize::MAX
        } else {
            LISTED
        };
        for line in lines.iter().take(listed) {
            out.push_str(&format!("    {}\n", line.text(style)));
        }
        if let more @ 1.. = lines.len().saturating_sub(listed) {
            let name = first.name.split(' ').next().unwrap_or_default();
            out.push_str(&format!(
                "    … and {more} more: `mosaic diff {} --component {name}`\n",
                self.since
            ));
        }
        let mut seen_in: Vec<String> = things
            .iter()
            .flat_map(|thing| &thing.seen_in)
            .cloned()
            .collect();
        seen_in.sort();
        seen_in.dedup();
        seen_in.retain(|name| !things.iter().any(|thing| thing.name == *name));
        if !seen_in.is_empty() {
            let verb = if seen_in.len() == 1 { "shows" } else { "show" };
            out.push_str(&format!("    {} {verb} it too\n", and(&seen_in)));
        }
    }
}

/// A line of text about one difference, or about views that look different in the same way.
struct Line<'a> {
    first: &'a Difference,
    /// The names of the views, each once.
    views: Vec<&'a str>,
    /// How many views there are.
    count: usize,
    seen: Vec<When>,
}

impl<'a> Line<'a> {
    /// The lines about some things, the most important first.
    fn all(things: &[&'a Thing]) -> Vec<Self> {
        let mut lines: Vec<Self> = Vec::new();
        for difference in things.iter().flat_map(|thing| &thing.differences) {
            let is_same = |line: &&mut Self| {
                let first = line.first;
                difference.what == What::Look
                    && (
                        first.what,
                        &first.name,
                        &first.from,
                        &first.to,
                        &first.within,
                    ) == (
                        What::Look,
                        &difference.name,
                        &difference.from,
                        &difference.to,
                        &difference.within,
                    )
            };
            let Some(line) = lines.iter_mut().find(is_same) else {
                lines.push(Self {
                    first: difference,
                    views: vec![&difference.view],
                    count: difference.views,
                    seen: difference.seen.clone(),
                });
                continue;
            };
            line.count += difference.views;
            if !line.views.contains(&difference.view.as_str()) {
                line.views.push(&difference.view);
            }
            let new = difference
                .seen
                .iter()
                .filter(|when| !line.seen.contains(when));
            let new: Vec<When> = new.cloned().collect();
            line.seen.extend(new);
            if line
                .seen
                .iter()
                .any(|when| matches!(when, When::Window { .. }))
            {
                // It doesn't take more than looking.
                line.seen.retain(|when| matches!(when, When::Window { .. }));
            } else {
                line.seen.truncate(1);
            }
        }
        lines.sort_by_key(|line| (line.first.what, std::cmp::Reverse(line.count)));
        lines
    }

    fn text(&self, style: Style) -> String {
        const NAMED: usize = 3;
        let names = self
            .views
            .iter()
            .filter(|name| !name.is_empty())
            .take(NAMED);
        let names: Vec<_> = names.map(|name| printable(name).into_owned()).collect();
        let more = self.count.saturating_sub(self.views.len().min(NAMED));
        let mut out = match (names.is_empty(), more) {
            (true, _) => String::new(),
            (false, 0) => and(&names) + " ",
            (false, more) => format!("{} and {more} more like it ", names.join(", ")),
        };
        out.push_str(&printable(&self.first.phrase()));
        if let Some(name) = &self.first.within {
            out.push_str(&format!(", in {}", printable(name)));
        }
        let seen = seen(&self.seen);
        if !seen.is_empty() {
            out.push_str(&format!(", {}", printable(&seen)));
        }
        if let Some(place) = &self.first.place {
            out.push_str(&format!("  {}", style.dim(place)));
        }
        out
    }
}

fn change_text(change: &Change, style: Style) -> String {
    let breaks = if change.breaks {
        style.warning("breaks: ")
    } else {
        String::new()
    };
    let text = |text: &str| format!("`{}`", printable(text));
    breaks
        + &match (&change.from, &change.to) {
            (Some(from), Some(to)) => format!("{} is {} now", text(from), text(to)),
            (Some(from), None) => format!("{} is gone", text(from)),
            (None, Some(to)) => format!("{} is new", text(to)),
            (None, None) => String::new(),
        }
}

impl Difference {
    /// What is different, without which view it is about.
    fn phrase(&self) -> String {
        let name = &self.name;
        let is_new = self.from.is_none();
        let (from, to) = (
            self.from.as_deref().unwrap_or("nothing"),
            self.to.as_deref().unwrap_or("nothing"),
        );
        match self.what {
            What::Stop if is_new => format!("stops: {to}"),
            What::Stop if self.to.is_none() => format!("doesn't stop any more: {from}"),
            What::Problem if is_new => format!("has a new problem, {name}: {to}"),
            What::Problem => format!("doesn't have the problem {name} any more"),
            What::View => match (&self.from, &self.to) {
                (Some(from), Some(to)) => format!("is a {to} now, and was a {from}"),
                (None, _) => format!("{} is new", if name.is_empty() { "" } else { to })
                    .trim_start()
                    .to_owned(),
                (_, None) => format!("{} is gone", if name.is_empty() { "" } else { from })
                    .trim_start()
                    .to_owned(),
            },
            What::Words if name == "states" => match (from, to) {
                ("", to) => format!("is {to} now"),
                (from, "") => format!("isn't {from} any more"),
                (from, to) => format!("is {to} now, and was {from}"),
            },
            What::Event if is_new => format!("reacts to {name} now"),
            What::Event => format!("doesn't react to {name} any more"),
            What::Action if !is_new && self.to.is_some() => format!("`{from}` is `{to}` now"),
            What::Action if is_new => format!("`{to}` is possible now"),
            What::Action => format!("`{from}` isn't possible any more"),
            What::Picture => "looks different".to_owned(),
            _ => format!("{name} {from} → {to}"),
        }
    }
}

/// Where something was seen: nothing if that is everywhere, or `at 390px in the dark`.
fn seen(all: &[When]) -> String {
    let widths = |of_dark: bool| -> Vec<String> {
        let widths = all.iter().filter_map(|when| match when {
            When::Window { width, dark } if *dark == of_dark => Some(width),
            _ => None,
        });
        widths.map(|width| format!("{width}px")).collect()
    };
    let at = |widths: &[String]| match widths.len() == super::WIDTHS.len() {
        true => String::new(),
        false => format!("at {}", and(widths)),
    };
    let (light, dark) = (widths(false), widths(true));
    let mut parts = Vec::new();
    if light == dark && !light.is_empty() {
        parts.push(at(&light));
    } else {
        for (widths, name) in [(light, "in light"), (dark, "in the dark")] {
            if !widths.is_empty() {
                parts.push(format!("{} {name}", at(&widths)).trim_start().to_owned());
            }
        }
    }
    parts.extend(all.iter().filter_map(|when| match when {
        When::Window { .. } => None,
        When::With { name, value } => Some(format!("with {name}: {value}")),
        When::After(actions) => Some(format!("after {actions}")),
    }));
    parts.retain(|part| !part.is_empty());
    parts.join(", ")
}

fn thing_json(thing: &Thing) -> Json {
    let how = match thing.how {
        How::Accident => "not touched",
        How::Changed => "changed",
        How::New => "new",
        How::Gone => "gone",
    };
    let text = |text: &Option<String>| text.as_deref().map_or(Json::Null, Json::from);
    let changes = thing.changes.iter().map(|change| {
        obj! {
            "part" => change.part.map_or("signature", |part| part.name()),
            "name" => change.name.as_str(),
            "from" => text(&change.from),
            "to" => text(&change.to),
            "breaks" => change.breaks,
        }
    });
    let differences = thing.differences.iter().map(|difference| {
        let seen = difference.seen.iter().map(|when| match when {
            When::Window { width, dark } => obj! { "width" => *width, "dark" => *dark },
            When::With { name, value } => obj! { "with" => format!("{name}: {value}") },
            When::After(actions) => obj! { "after" => actions.as_str() },
        });
        let mut fields = vec![
            ("view".to_owned(), Json::from(difference.view.as_str())),
            ("views".to_owned(), (difference.views as u32).into()),
            ("what".to_owned(), difference.what.name().into()),
            ("name".to_owned(), difference.name.as_str().into()),
            ("from".to_owned(), text(&difference.from)),
            ("to".to_owned(), text(&difference.to)),
            ("text".to_owned(), difference.phrase().into()),
            ("seen".to_owned(), Json::Arr(seen.collect())),
        ];
        fields.extend(
            difference
                .within
                .as_deref()
                .map(|name| ("within".to_owned(), name.into())),
        );
        fields.extend(
            difference
                .place
                .as_deref()
                .map(|place| ("source".to_owned(), place.into())),
        );
        Json::Obj(fields)
    });
    obj! {
        "kind" => thing.kind.name(),
        "name" => thing.name.as_str(),
        "how" => how,
        "source" => thing.place.as_str(),
        "breaks" => thing.breaks(),
        "because_of" => texts(&thing.because_of),
        "changes" => Json::Arr(changes.collect()),
        "differences" => Json::Arr(differences.collect()),
        "seen_in" => texts(&thing.seen_in),
        "more_to_reach" => thing.is_cut,
    }
}
