//! What two versions declare: what is new or gone, what can be used in another way, and whose source is another one.

use std::collections::{HashMap, HashSet, VecDeque};

use mosaic_base::FileId;
use mosaic_syntax::lex;
use mosaic_syntax::token::TokenKind;

use crate::declarations::{Declaration, Kind, Part, PartKind, declarations};
use crate::workspace::Workspace;

/// As many changed things are named as reasons for another one.
const CAUSES: usize = 3;

/// A declaration of one version.
#[derive(Clone, Debug)]
pub(super) struct Thing {
    pub declared: Declaration,
    /// It is in the package that was opened, and not in one that this one uses.
    pub is_own: bool,
    /// Its package and module, which are the same in both versions if it wasn't moved.
    module: (String, String),
    /// Its words, without spaces, line breaks and comments.
    words: Vec<String>,
}

/// All that a version declares, but for the library and packages from repositories.
#[derive(Clone, Debug, Default)]
pub(super) struct Things(pub Vec<Thing>);

/// How something can be used in another way than before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// What it is about. `None` for the whole declaration, such as the parameters of a function.
    pub part: Option<PartKind>,
    /// `busy`, or the name of the declaration.
    pub name: String,
    /// How it was declared: `busy: bool = false`. `None` for something new.
    pub from: Option<String>,
    /// How it is declared. `None` for something that is gone.
    pub to: Option<String>,
    /// Who has used it can have to change something: a property is gone, or there is one more that has to be given.
    pub breaks: bool,
}

impl Things {
    pub fn of(workspace: &Workspace) -> Self {
        let mut all = Vec::new();
        for (at, package) in workspace.loaded().packages.iter().enumerate() {
            if package.git.is_some() {
                continue;
            }
            for file in workspace.files_of(package) {
                let module = &workspace.project().parsed(file).module;
                let name = workspace.module_path(file).unwrap_or_default();
                let found = declarations(workspace.sources(), file, module).into_iter();
                all.extend(found.map(|declared| Thing {
                    is_own: at == 0,
                    module: (package.name.clone(), name.clone()),
                    words: words(file, workspace.sources().slice(declared.whole)),
                    declared,
                }));
            }
        }
        Self(all)
    }

    /// Which of the older things each of these is. What was moved to another module is the same thing if nothing else has its name.
    pub fn pairs(&self, old: &Self) -> Vec<Option<usize>> {
        let mut left: HashMap<Key, Vec<usize>> = HashMap::new();
        for (at, thing) in old.0.iter().enumerate() {
            left.entry(thing.key()).or_default().push(at);
        }
        let mut take = |thing: &Thing, fits: &dyn Fn(&Thing) -> bool| {
            let found = left.get_mut(&thing.key())?;
            let at = found.iter().position(|at| fits(&old.0[*at]))?;
            Some(found.remove(at))
        };
        let mut pairs: Vec<Option<usize>> = self
            .0
            .iter()
            .map(|thing| take(thing, &|other| other.module == thing.module))
            .collect();
        for (pair, thing) in pairs.iter_mut().zip(&self.0) {
            if pair.is_none() {
                *pair = take(thing, &|_| true);
            }
        }
        pairs
    }

    /// What a thing uses that is another one than before, the nearest first. `changed` has the names of all of those.
    pub fn causes(&self, of: usize, changed: &HashSet<&str>) -> Vec<String> {
        let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
        for (at, thing) in self.0.iter().enumerate() {
            by_name.entry(&thing.declared.name).or_default().push(at);
        }
        let mut seen: HashSet<&str> = HashSet::from([self.0[of].declared.name.as_str()]);
        let mut left = VecDeque::from([of]);
        let mut causes = Vec::new();
        while let Some(at) = left.pop_front() {
            for word in &self.0[at].words {
                let is_known =
                    by_name.contains_key(word.as_str()) || changed.contains(word.as_str());
                if !is_known || !seen.insert(word) {
                    continue;
                }
                match changed.contains(word.as_str()) {
                    // What is behind it is its own matter.
                    true => causes.push(word.clone()),
                    false => left.extend(by_name.get(word.as_str()).into_iter().flatten()),
                }
            }
        }
        if causes.is_empty() {
            // Nobody names the theme that is in force, or the app, which says which one that is.
            let is_around = |thing: &&Thing| matches!(thing.declared.kind, Kind::Theme | Kind::App);
            let themes = self.0.iter().filter(is_around);
            let themes = themes.map(|thing| &thing.declared.name);
            causes.extend(
                themes
                    .filter(|name| changed.contains(name.as_str()))
                    .cloned(),
            );
        }
        causes.truncate(CAUSES);
        causes
    }
}

/// What makes something the same thing in both versions, wherever it is.
type Key = (Kind, String, Option<String>, String);

impl Thing {
    fn key(&self) -> Key {
        let declared = &self.declared;
        (
            declared.kind,
            declared.name.clone(),
            declared.of.clone(),
            self.module.0.clone(),
        )
    }

    /// Whether it names something.
    pub fn uses(&self, name: &str) -> bool {
        self.words.iter().any(|word| word == name)
    }

    /// Whether its source says the same, wherever the lines break.
    pub fn is_written_like(&self, other: &Self) -> bool {
        self.words == other.words && self.declared.exported == other.declared.exported
    }

    /// Everything about it that can be used in another way.
    pub fn changes(&self, old: &Self) -> Vec<Change> {
        let (now, was) = (&self.declared, &old.declared);
        let mut changes = Vec::new();
        let mut add = |part, name: &str, from: Option<&str>, to: Option<&str>, breaks: bool| {
            changes.push(Change {
                part,
                name: name.to_owned(),
                from: from.map(str::to_owned),
                to: to.map(str::to_owned),
                breaks: breaks && was.exported,
            });
        };
        let head = |thing: &Declaration| match thing.exported {
            true => format!("export {}", thing.head),
            false => thing.head.clone(),
        };
        if head(now) != head(was) {
            // Others can use more of it when it is exported, and nothing else is new.
            let breaks = !(now.exported && !was.exported);
            add(None, &now.name, Some(&head(was)), Some(&head(now)), breaks);
        }
        let public = |thing: &Declaration| -> Vec<Part> {
            let parts = thing.parts.iter().filter(|part| !part.is_private);
            parts.cloned().collect()
        };
        let (before, after) = (public(was), public(now));
        let find = |all: &[Part], part: &Part| {
            let mut all = all.iter();
            all.find(|other| (other.kind, &other.name) == (part.kind, &part.name))
                .cloned()
        };
        for part in &before {
            match find(&after, part) {
                None => add(Some(part.kind), &part.name, Some(&part.text), None, true),
                Some(new) if new.text != part.text => {
                    // Another default is no reason to change a call. Another number of a case means something else in
                    // what was saved with the old one.
                    let is_numbered = part.kind == PartKind::Case && !part.text.contains('(');
                    let breaks = without_value(&new.text) != without_value(&part.text)
                        || needs(&new) && !needs(part)
                        || is_numbered && part.text.contains(" = ");
                    add(
                        Some(part.kind),
                        &part.name,
                        Some(&part.text),
                        Some(&new.text),
                        breaks,
                    );
                }
                Some(_) => {}
            }
        }
        for part in after.iter().filter(|part| find(&before, part).is_none()) {
            add(
                Some(part.kind),
                &part.name,
                None,
                Some(&part.text),
                needs(part),
            );
        }
        changes
    }
}

/// `busy: bool` of `busy: bool = false`.
fn without_value(text: &str) -> &str {
    text.split_once(" = ").map_or(text, |(before, _)| before)
}

/// Whether everybody who uses something has to say something about this part of it.
fn needs(part: &Part) -> bool {
    match part.kind {
        PartKind::Property | PartKind::Field => {
            part.value.is_none() && !part.text.ends_with(": View")
        }
        PartKind::Event => !part.text.contains(&format!("{}?", part.name)),
        // A `match` has to have every case, and a stand-in for a service every function.
        PartKind::Case | PartKind::Func => true,
        // Only in a trait one of them can be without what it is.
        PartKind::Const => part.value.is_none(),
        PartKind::Type => !part.text.contains(" = "),
        PartKind::State | PartKind::Computed | PartKind::Token => false,
    }
}

/// The words and signs of a text without what is between them. A string is one word.
fn words(file: FileId, text: &str) -> Vec<String> {
    let lexed = lex(file, text);
    let tokens = lexed
        .tokens
        .iter()
        .filter(|token| token.kind != TokenKind::Eof);
    tokens
        .map(|token| text[token.span.start as usize..token.span.end as usize].to_owned())
        .collect()
}
