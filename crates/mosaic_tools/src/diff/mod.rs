//! `mosaic diff`: what behaves differently since a commit.
//!
//! Not the text is compared, but what the two versions do:
//!
//! 1. [`Commit`] is the older version. Its files come into a folder for a moment, where it is a package like any other.
//! 2. What both declare tells what can be used in another way: properties and events that are new, gone or changed.
//! 3. Every component that runs another program than before is shown in both versions at three widths, in light and dark, with other
//!    values for its properties, and after what people can do there. Views are matched, and what is different about them is told.
//! 4. Specs that say less than before, and the size of the program.
//!
//! What a component shows only because of another one in it is told there. So whoever is left, although nobody has touched the source,
//! is an accident, and comes first.
//!
//! ```no_run
//! use mosaic_tools::diff::{Diff, Options};
//! use mosaic_tools::{Answer, Workspace};
//!
//! let workspace = Workspace::open("examples/mail".as_ref())?;
//! let diff = Diff::of(&workspace, &Options::default())?;
//! println!("{}", diff.text(Default::default()));
//! # Ok::<_, mosaic_tools::stage::Refusal>(())
//! ```

mod align;
mod answer;
mod commit;
mod look;
#[cfg(test)]
mod tests;
mod things;
mod walk;

use std::collections::HashSet;
use std::path::PathBuf;

use mosaic_base::progress;
use mosaic_interp::tools::Action;
use mosaic_prove::weaken::{Approvals, How as Lack, weakened};

pub use commit::Commit;
pub use look::What;
pub use things::Change;

use crate::answer::Failure;
use crate::build;
use crate::declarations::{Kind, PartKind};
use crate::report::View;
use crate::stage::{Refusal, Subject};
use crate::workspace::Workspace;
use commit::Before;
use look::{At, Found};
use things::Things;
use walk::{Pair, Walked, Wrong, walk};

/// A phone, a tablet and a window on a desk.
const WIDTHS: [f32; 3] = [390.0, 768.0, 1280.0];
/// How high they are, for an app.
const HEIGHTS: [f32; 3] = [844.0, 1024.0, 800.0];

const WITH_ERRORS: &str = "the older version has errors";

/// What to compare.
#[derive(Clone, Debug)]
pub struct Options {
    /// A commit, as Git names it: `HEAD`, `main`, `v1.0.0`, `HEAD~2`.
    pub since: String,
    /// Only this component: `Card` or `src/cards.mos:Card`.
    pub component: Option<String>,
    /// The older version may only have what was in this folder, or comes from another repository. A server sets it to the folder that it
    /// serves.
    pub within: Option<PathBuf>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            since: "HEAD".to_owned(),
            component: None,
            within: None,
        }
    }
}

/// What behaves differently.
#[derive(Clone, Debug)]
pub struct Diff {
    /// The name of the package.
    pub name: String,
    /// How the older version was named.
    pub since: String,
    /// The older version.
    pub commit: Commit,
    /// What is new, gone or different, the most important first.
    pub things: Vec<Thing>,
    /// Other declarations with another source. What they have caused, if anything was seen, is told at the components that use them.
    pub others: Vec<String>,
    /// Components that were looked at or run the same program, and are as they were.
    pub same: usize,
    /// Specs that say less.
    pub weaker: Vec<Weaker>,
    /// Warnings that the program allows and didn't before.
    pub allowed: Vec<Allowed>,
    /// Bytes of the program for the web before and now, without pictures and fonts, if the package has an app and it is another one.
    pub size: Option<(usize, usize)>,
    /// What couldn't be compared, and why: `Card` and `the older version has errors`.
    pub left_out: Vec<(String, String)>,
    /// The errors of the older version, if something couldn't be compared because of them, each with its place.
    pub errors: Vec<String>,
}

/// A declaration that is new, gone or different.
#[derive(Clone, Debug)]
pub struct Thing {
    /// What it is.
    pub kind: Kind,
    /// Its name. For an app that was looked at somewhere else than at its start, with that address.
    pub name: String,
    /// Where it is, or where it was: `src/cards.mos:12:18`.
    pub place: String,
    /// What happened to it.
    pub how: How,
    /// How it can be used in another way.
    pub changes: Vec<Change>,
    /// What people notice.
    pub differences: Vec<Difference>,
    /// What it uses that has another source, if its own is the same.
    pub because_of: Vec<String>,
    /// Others that only show the same differences, because they use this one.
    pub seen_in: Vec<String>,
    /// There is more to reach in it than what was tried.
    pub is_cut: bool,
}

/// What happened to a declaration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    /// It is different, but its source is as it was.
    Accident,
    /// Its source is another one.
    Changed,
    /// It wasn't there.
    New,
    /// It isn't there any more.
    Gone,
}

/// Something that people notice.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    /// The view, as `mosaic try` and `why` name it: `button "Save"`. Empty for the whole component.
    pub view: String,
    /// How many views this is true of, if they are made at the same place, such as the rows of a list.
    pub views: usize,
    /// What it is about.
    pub what: What,
    /// `background`, `text`, `click`. Empty for a view or an action by itself.
    pub name: String,
    /// What it was. `None` for something new.
    pub from: Option<String>,
    /// What it is. `None` for something that is gone.
    pub to: Option<String>,
    /// Where the view is made, or was.
    pub place: Option<String>,
    /// The component or address in which it was seen, if it wasn't by itself.
    pub within: Option<String>,
    /// All moments at which it was seen.
    pub seen: Vec<When>,
}

/// A moment at which both versions were looked at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum When {
    /// In a window of this width, in light or dark.
    Window {
        /// In px.
        width: u32,
        /// Whether dark colors are preferred.
        dark: bool,
    },
    /// With another value for a property, on a phone in light.
    With {
        /// The property.
        name: String,
        /// Its value, as JSON.
        value: String,
    },
    /// After actions there: `click button "More"`.
    After(String),
}

/// A component or kernel whose spec says less than before.
#[derive(Clone, Debug)]
pub struct Weaker {
    /// Its name.
    pub name: String,
    /// What isn't promised any more, each with its place.
    pub lost: Vec<(String, String)>,
    /// Somebody has accepted that: see `mosaic approve`.
    pub is_approved: bool,
}

/// A new `@allow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// The name of the warning.
    pub code: String,
    /// Why it is wrong there.
    pub reason: String,
    /// Where it is.
    pub place: String,
}

/// Every `@allow` in the files of a package itself: code, reason and place.
fn all_allowed(workspace: &Workspace) -> Vec<(String, String, mosaic_base::Span)> {
    let sources = workspace.sources();
    let mut all = Vec::new();
    for file in workspace.files() {
        let text = &sources.file(file).text;
        if !text.contains("@allow(") {
            continue;
        }
        let module = mosaic_syntax::parse(file, text).module;
        all.extend(module.annotations.iter().filter_map(|annotation| {
            let (code, reason) = annotation.allowed()?;
            Some((code.name.to_string(), reason.to_owned(), annotation.span))
        }));
    }
    all
}

impl When {
    fn after<'a>(actions: impl Iterator<Item = &'a Action>) -> Self {
        Self::After(
            actions
                .map(Action::to_string)
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    fn text(actions: &[Action]) -> String {
        actions
            .iter()
            .map(Action::to_string)
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// Something that is shown in both versions.
struct Shown {
    /// The thing among the new ones.
    thing: usize,
    /// `Mail /compose`
    name: String,
    walked: Walked,
    /// What it shows because of other components in it, by their places among the new things.
    of_others: Vec<usize>,
}

impl Diff {
    /// Compares a package with what it was. Both are checked, and what is different is run.
    pub fn of(new: &Workspace, options: &Options) -> Result<Self, Refusal> {
        let before = Before::open(new, &options.since, options.within.as_deref())?;
        if new.has_errors_in(new.files())
            || new.diagnostics().any(mosaic_base::Diagnostic::is_error)
        {
            return Err(Refusal::Errors(View::default()));
        }
        Comparison::new(new, &before, options)?.finish()
    }
}

struct Comparison<'a> {
    new: &'a Workspace,
    before: &'a Before,
    options: &'a Options,
    things: Things,
    old_things: Things,
    /// The old thing for each new one.
    pairs: Vec<Option<usize>>,
    /// The only thing that somebody asked for.
    only: Option<Subject>,
}

impl<'a> Comparison<'a> {
    fn new(new: &'a Workspace, before: &'a Before, options: &'a Options) -> Result<Self, Failure> {
        let (things, old_things) = (Things::of(new), Things::of(&before.workspace));
        let pairs = things.pairs(&old_things);
        let app = things
            .0
            .iter()
            .find(|thing| thing.is_own && thing.declared.kind == Kind::App);
        let only = match (&options.component, app) {
            (Some(name), Some(app)) if *name == app.declared.name => Some(Subject::App(None)),
            (Some(name), _) => Some(Subject::find(new, name)?),
            (None, _) => None,
        };
        Ok(Self {
            new,
            before,
            options,
            things,
            old_things,
            pairs,
            only,
        })
    }

    fn file(workspace: &Workspace, thing: &things::Thing) -> String {
        workspace.sources().file(thing.declared.file).path.clone()
    }

    /// Whether somebody wants to know about this one.
    fn is_asked(&self, thing: &things::Thing) -> bool {
        match &self.only {
            None => true,
            Some(Subject::App(_)) => thing.declared.kind == Kind::App,
            Some(Subject::Component { file, name }) => {
                thing.declared.name == *name && Self::file(self.new, thing) == *file
            }
            // `find` gives none of these.
            Some(Subject::Test { .. }) => false,
        }
    }

    /// What there is to show of a thing in both versions, each with its name.
    fn subjects(&self, at: usize) -> Vec<(String, Pair<'a>)> {
        let Some(was) = self.pairs[at] else {
            return Vec::new();
        };
        let (is, was) = (&self.things.0[at], &self.old_things.0[was]);
        let pair = |old, new| Pair {
            old: (&self.before.workspace, old),
            new: (self.new, new),
        };
        match is.declared.kind {
            // Those with parameters for types are told where they are used.
            Kind::Component => {
                let subject = |workspace: &Workspace, thing: &things::Thing| {
                    let name = format!("{}:{}", Self::file(workspace, thing), thing.declared.name);
                    Subject::find(workspace, &name).ok()
                };
                let (old, new) = (subject(&self.before.workspace, was), subject(self.new, is));
                let both = old.zip(new);
                both.map(|(old, new)| (is.declared.name.clone(), pair(old, new)))
                    .into_iter()
                    .collect()
            }
            Kind::App => {
                let name = &is.declared.name;
                let mut all = vec![(name.clone(), pair(Subject::App(None), Subject::App(None)))];
                let routes = is
                    .declared
                    .parts
                    .iter()
                    .filter(|part| part.text.starts_with("route "));
                // Nobody can open one with a value in it, which only the program knows.
                let routes = routes.filter(|route| route.name != "/" && !route.name.contains('$'));
                for route in routes {
                    let is_there = was
                        .declared
                        .parts
                        .iter()
                        .any(|part| part.name == route.name);
                    // Something has to stand for `:id`, and nothing can stand for `*rest`.
                    let parts = route.name.split('/').filter(|part| !part.starts_with('*'));
                    let parts: Vec<_> = parts
                        .map(|part| if part.starts_with(':') { "1" } else { part })
                        .collect();
                    let address = Subject::App(Some(parts.join("/")));
                    if is_there
                        && matches!(&address, Subject::App(Some(address)) if !address.is_empty())
                    {
                        all.push((
                            format!("{name} {}", route.name),
                            pair(address.clone(), address),
                        ));
                    }
                }
                all
            }
            _ => Vec::new(),
        }
    }

    fn is_touched(&self, at: usize) -> bool {
        self.pairs[at].is_none_or(|was| !self.things.0[at].is_written_like(&self.old_things.0[was]))
    }

    fn finish(self) -> Result<Diff, Refusal> {
        let is_other =
            (0..self.things.0.len()).any(|at| self.is_touched(at)) || self.gone().next().is_some();
        let mut diff = Diff {
            name: self.new.name(),
            since: self.options.since.clone(),
            commit: self.before.commit.clone(),
            things: Vec::new(),
            others: Vec::new(),
            same: 0,
            weaker: Vec::new(),
            allowed: Vec::new(),
            size: None,
            left_out: Vec::new(),
            errors: Vec::new(),
        };
        let mut shown = Vec::new();
        let is_meant = |thing: &things::Thing| thing.is_own && self.is_asked(thing);
        let step = progress::begin(progress::What::Comparing);
        step.expect(self.things.0.iter().filter(|thing| is_meant(thing)).count());
        for at in 0..self.things.0.len() {
            let thing = &self.things.0[at];
            if !is_meant(thing) {
                continue;
            }
            let is_component = thing.declared.kind == Kind::Component;
            let with_actions = self.only.is_some() || self.is_touched(at) || self.is_outermost(at);
            for (nth, (name, pair)) in self.subjects(at).into_iter().enumerate() {
                // People can go from the start of an app to its other addresses.
                match walk(&pair, with_actions && nth == 0) {
                    Ok(None) => diff.same += usize::from(is_component),
                    Ok(Some(walked)) => {
                        if let Some(stops) = &walked.stops {
                            let why = format!("it stops in both versions: {stops}");
                            diff.left_out.push((name.clone(), why));
                        }
                        if walked.is_slow {
                            let part = format!("problems of {name} but for {}px", WIDTHS[0]);
                            let why = "a function computes each pixel there, which takes long";
                            diff.left_out.push((part, why.to_owned()));
                        }
                        shown.push(Shown {
                            thing: at,
                            name,
                            walked,
                            of_others: Vec::new(),
                        });
                    }
                    Err(Wrong::New(refusal)) => return Err(refusal),
                    Err(Wrong::Old(Refusal::Failure(failure))) => {
                        diff.left_out.push((name, failure.message));
                    }
                    Err(Wrong::Old(Refusal::Errors(_))) => {
                        diff.left_out.push((name, WITH_ERRORS.to_owned()));
                    }
                }
            }
            step.done();
        }
        self.tell_once(&mut shown);
        self.collect(shown, &mut diff);
        if self.only.is_none() {
            diff.allowed = self.allowed();
        }
        if is_other && self.only.is_none() {
            self.specs(&mut diff);
            diff.size = self.size();
        }
        if diff.left_out.iter().any(|(_, why)| why == WITH_ERRORS) {
            diff.errors = self.old_errors();
        }
        Ok(diff)
    }

    /// What is wrong with the older version: `src/cards.mos:12:3: there is no name …`.
    fn old_errors(&self) -> Vec<String> {
        let errors = self.before.workspace.diagnostics().filter(|d| d.is_error());
        let errors = errors.map(|d| format!("{}: {}", self.locate(At::Old(d.span)), d.message));
        errors.collect()
    }

    /// Whether no other component shows this one. Of those that nobody has touched, only the outermost are tried with what people can
    /// do, because that takes the most time, and the others are in them.
    fn is_outermost(&self, at: usize) -> bool {
        let name = &self.things.0[at].declared.name;
        let mut others = self.things.0.iter().enumerate();
        !others.any(|(other, thing)| {
            let is_shown = matches!(thing.declared.kind, Kind::Component | Kind::App);
            other != at && is_shown && thing.is_own && thing.uses(name)
        })
    }

    /// Things that aren't there any more.
    fn gone(&self) -> impl Iterator<Item = &things::Thing> {
        let is_gone = |at: &usize| !self.pairs.contains(&Some(*at));
        (0..self.old_things.0.len())
            .filter(is_gone)
            .map(|at| &self.old_things.0[at])
    }

    /// The component or app that a place is in, as one of the new things.
    fn owner(&self, at: At) -> Option<usize> {
        let owner = |things: &Things, span: mosaic_base::Span| {
            things.0.iter().position(|thing| {
                let whole = thing.declared.whole;
                whole.file == span.file && whole.start <= span.start && span.end <= whole.end
            })
        };
        match at {
            At::New(span) => owner(&self.things, span),
            At::Old(span) => {
                let was = owner(&self.old_things, span)?;
                self.pairs.iter().position(|pair| *pair == Some(was))
            }
        }
    }

    /// Tells everything once, at the component that it is written in. What another one shows because of that is left out there.
    fn tell_once(&self, shown: &mut [Shown]) {
        let mut all: Vec<(usize, Vec<Found>)> = shown
            .iter()
            .map(|shown| {
                (
                    shown.thing,
                    shown
                        .walked
                        .found
                        .iter()
                        .map(|(found, _)| found.clone())
                        .collect(),
                )
            })
            .collect();
        // What only shows inside of another component, where it gets values that it has nowhere else.
        let mut inside: Vec<(usize, Found, Vec<When>, String)> = Vec::new();
        let is_shown: HashSet<usize> = shown.iter().map(|one| one.thing).collect();
        for one in shown.iter_mut() {
            let mut others = Vec::new();
            one.walked.found.retain(|(found, seen)| {
                // From the inside to the outside, up to this one. A view that is new or gone is a matter of where it is used.
                let is_view = found.what == What::View;
                let places = found.places.iter().filter(|_| !is_view).chain(&found.at);
                let mut owners: Vec<usize> = places.filter_map(|at| self.owner(*at)).collect();
                owners.dedup();
                let own = owners.iter().position(|owner| *owner == one.thing);
                owners.truncate(own.unwrap_or(owners.len()));
                owners.retain(|owner| is_shown.contains(owner));
                let is_same_place = |other: &Found| {
                    let mut places = other.places.iter().chain(&other.at);
                    places.any(|place| found.places.contains(place) || found.at == Some(*place))
                };
                let tells_it = |owner: &&usize| {
                    let founds = all.iter().filter(|(thing, _)| thing == *owner);
                    let mut founds = founds.flat_map(|(_, found)| found);
                    founds.any(|other| {
                        (other.what, &other.name) == (found.what, &found.name)
                            && is_same_place(other)
                    })
                };
                if let Some(owner) = owners.iter().find(tells_it) {
                    others.push(*owner);
                    return false;
                }
                let Some(owner) = owners.iter().copied().find(|owner| self.is_touched(*owner))
                else {
                    return true;
                };
                all.push((owner, vec![found.clone()]));
                inside.push((owner, found.clone(), seen.clone(), one.name.clone()));
                others.push(owner);
                false
            });
            others.sort_unstable();
            others.dedup();
            // What is left can be a consequence that has no place: the height of the whole, and what can be done there. It is one if
            // nothing of its own was seen at the same moments.
            let is_consequence = |found: &Found| {
                found.at.is_none() && matches!(found.what, What::Size | What::Action)
            };
            let all_own = one
                .walked
                .found
                .iter()
                .filter(|(found, _)| !is_consequence(found));
            let own: HashSet<When> = all_own.flat_map(|(_, seen)| seen.clone()).collect();
            one.walked.found.retain(|(found, seen)| {
                others.is_empty()
                    || !is_consequence(found)
                    || seen.iter().any(|when| own.contains(when))
            });
            one.of_others = others;
        }
        for (owner, found, seen, name) in inside {
            if let Some(one) = shown.iter_mut().find(|one| one.thing == owner) {
                one.walked.inside.push((found, seen, name));
            }
        }
        // The app is its start and all of its addresses. What is the same there is told once.
        for at in 1..shown.len() {
            let (before, after) = shown.split_at_mut(at);
            let one = &mut after[0];
            let same_thing = before.iter().filter(|other| other.thing == one.thing);
            let known: Vec<&Found> = same_thing
                .flat_map(|other| &other.walked.found)
                .map(|(found, _)| found)
                .collect();
            one.walked
                .found
                .retain(|(found, _)| !known.iter().any(|other| other.is_like(found)));
        }
    }

    fn locate(&self, at: At) -> String {
        match at {
            At::Old(span) => self.before.locate(span),
            At::New(span) => self.new.sources().locate(span),
        }
    }

    /// Puts together what is told about each thing.
    fn collect(&self, shown: Vec<Shown>, diff: &mut Diff) {
        let changed: HashSet<&str> = {
            let touched = (0..self.things.0.len()).filter(|at| self.is_touched(*at));
            let names = touched.map(|at| self.things.0[at].declared.name.as_str());
            names
                .chain(self.gone().map(|thing| thing.declared.name.as_str()))
                .collect()
        };
        let mut told: HashSet<usize> = HashSet::new();
        let seen_in = |of: usize| -> Vec<String> {
            let others = shown
                .iter()
                .filter(|other| other.thing != of && other.of_others.contains(&of));
            let mut names: Vec<_> = others
                .map(|other| self.things.0[other.thing].declared.name.clone())
                .collect();
            names.sort();
            names.dedup();
            names
        };
        for one in &shown {
            let thing = &self.things.0[one.thing];
            let is_touched = self.is_touched(one.thing);
            let changes = match self.pairs[one.thing] {
                Some(was) if told.insert(one.thing) => self.changes(one.thing, was),
                _ => Vec::new(),
            };
            let own = one
                .walked
                .found
                .iter()
                .map(|(found, seen)| self.difference(found, seen.clone()));
            let inside = one
                .walked
                .inside
                .iter()
                .map(|(found, seen, name)| Difference {
                    within: Some(name.clone()),
                    ..self.difference(found, seen.clone())
                });
            let differences: Vec<Difference> = own.chain(inside).collect();
            if changes.is_empty() && differences.is_empty() {
                if !is_touched && one.of_others.is_empty() && thing.declared.kind == Kind::Component
                {
                    diff.same += 1;
                } else if is_touched && !diff.others.contains(&thing.declared.name) {
                    diff.others.push(thing.declared.name.clone());
                }
                continue;
            }
            diff.things.push(Thing {
                kind: thing.declared.kind,
                name: one.name.clone(),
                place: self.new.sources().locate(thing.declared.span),
                how: if is_touched {
                    How::Changed
                } else {
                    How::Accident
                },
                changes,
                because_of: if is_touched {
                    Vec::new()
                } else {
                    self.things.causes(one.thing, &changed)
                },
                seen_in: if differences.is_empty() {
                    Vec::new()
                } else {
                    seen_in(one.thing)
                },
                differences,
                is_cut: one.walked.is_cut,
            });
        }
        for (at, thing) in self.things.0.iter().enumerate() {
            let is_told = shown.iter().any(|one| one.thing == at);
            if is_told || !thing.is_own || !self.is_asked(thing) || !self.is_touched(at) {
                continue;
            }
            let is_public = thing.declared.exported
                || matches!(
                    thing.declared.kind,
                    Kind::Component | Kind::App | Kind::Theme
                );
            let changes = self.pairs[at].map_or_else(Vec::new, |was| self.changes(at, was));
            if self.pairs[at].is_some() && (changes.is_empty() || !is_public) {
                diff.others.push(thing.declared.name.clone());
            } else if is_public {
                let how = if self.pairs[at].is_some() {
                    How::Changed
                } else {
                    How::New
                };
                diff.things.push(Thing::plain(
                    thing,
                    how,
                    self.new.sources().locate(thing.declared.span),
                    changes,
                ));
            }
        }
        for thing in self
            .gone()
            .filter(|thing| thing.is_own && self.only.is_none())
        {
            if thing.declared.exported || matches!(thing.declared.kind, Kind::Component | Kind::App)
            {
                let place = self.before.locate(thing.declared.span);
                diff.things
                    .push(Thing::plain(thing, How::Gone, place, Vec::new()));
            }
        }
        diff.others.sort();
        diff.others.dedup();
        diff.things.sort_by_key(|thing| {
            let breaks = thing.breaks();
            (thing.how != How::Accident, !breaks, thing.how)
        });
    }

    /// How a thing can be used in another way. Settings of an app are nobody's interface, but what it is.
    fn changes(&self, is: usize, was: usize) -> Vec<Change> {
        let mut changes = self.things.0[is].changes(&self.old_things.0[was]);
        // What a component computes and keeps is its own matter.
        changes.retain(|change| !matches!(change.part, Some(PartKind::State | PartKind::Computed)));
        changes
    }

    fn difference(&self, found: &Found, seen: Vec<When>) -> Difference {
        Difference {
            view: found.view.clone(),
            views: found.views,
            what: found.what,
            name: found.name.clone(),
            from: found.from.clone(),
            to: found.to.clone(),
            place: found.at.map(|at| self.locate(at)),
            within: None,
            seen,
        }
    }

    /// Each `@allow` that the older version doesn't have, wherever it stood there.
    fn allowed(&self) -> Vec<Allowed> {
        let mut old = all_allowed(&self.before.workspace);
        let mut new = all_allowed(self.new);
        new.retain(|(code, reason, _)| {
            let was = old.iter().position(|(c, r, _)| c == code && r == reason);
            was.map(|at| old.swap_remove(at)).is_none()
        });
        let place = |(code, reason, span)| Allowed {
            code,
            reason,
            place: self.locate(At::New(span)),
        };
        new.into_iter().map(place).collect()
    }

    /// Specs that say less than before.
    fn specs(&self, diff: &mut Diff) {
        let old = &self.before.workspace;
        if old.diagnostics().any(mosaic_base::Diagnostic::is_error) {
            diff.left_out
                .push(("the specs".to_owned(), WITH_ERRORS.to_owned()));
            return;
        }
        let lock = self.new.package().folder.join("mosaic.lock");
        let approvals = Approvals::read(&std::fs::read_to_string(lock).unwrap_or_default());
        let (old_program, new_program) = (&old.checked().program, &self.new.checked().program);
        for one in weakened(old_program, new_program) {
            let lost = one.lost.iter().map(|lost| {
                let text = |sources: &mosaic_base::SourceMap| {
                    let text = sources.slice(lost.span).split_whitespace();
                    text.collect::<Vec<_>>().join(" ")
                };
                let (what, at) = match lost.how {
                    Lack::Asserted => (
                        format!("no longer promised: assert {}", text(old.sources())),
                        At::Old(lost.span),
                    ),
                    Lack::Budgeted => (
                        format!("no longer promised: budget {}", text(old.sources())),
                        At::Old(lost.span),
                    ),
                    Lack::Assumed => (
                        format!("only promised if {}", text(self.new.sources())),
                        At::New(lost.span),
                    ),
                    Lack::Gone => ("gone, with its spec".to_owned(), At::Old(lost.span)),
                    Lack::Checked => (
                        "fewer inputs are checked than before".to_owned(),
                        At::Old(lost.span),
                    ),
                    Lack::Kept => (
                        "a version may be slower than before".to_owned(),
                        At::Old(lost.span),
                    ),
                };
                (what, self.locate(at))
            });
            diff.weaker.push(Weaker {
                name: one.name.to_string(),
                lost: lost.collect(),
                is_approved: approvals.covers(&one),
            });
        }
    }

    /// Bytes of the program for the web: what every visitor loads.
    fn size(&self) -> Option<(usize, usize)> {
        let size = |workspace: &Workspace| {
            workspace.checked().program.app.as_ref()?;
            let files = build::page(workspace, &build::Options::default());
            let files = files.ok()?.ok()?.into_iter();
            let code = files.filter(|(name, _)| {
                [".js", ".css", ".html"]
                    .iter()
                    .any(|end| name.ends_with(end))
            });
            Some(code.map(|(_, bytes)| bytes.len()).sum())
        };
        let (was, is) = (size(&self.before.workspace)?, size(self.new)?);
        (was != is).then_some((was, is))
    }
}

impl Thing {
    fn plain(thing: &things::Thing, how: How, place: String, changes: Vec<Change>) -> Self {
        Self {
            kind: thing.declared.kind,
            name: thing.declared.name.clone(),
            place,
            how,
            changes,
            differences: Vec::new(),
            because_of: Vec::new(),
            seen_in: Vec::new(),
            is_cut: false,
        }
    }

    /// Whether those who use it may have to change something.
    pub fn breaks(&self) -> bool {
        self.how == How::Gone || self.changes.iter().any(|change| change.breaks)
    }

    /// Whether it stops where it didn't before.
    pub fn stops(&self) -> bool {
        let mut stops = self
            .differences
            .iter()
            .filter(|difference| difference.what == What::Stop);
        stops.any(|difference| difference.to.is_some() && difference.from.is_none())
    }
}
