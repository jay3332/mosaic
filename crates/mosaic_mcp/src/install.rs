//! Copies of the guides, for agents that read them from folders.
//!
//! Most agents have agreed on `.agents/skills`, in a project or in a home folder. [`PLACES`] has that and the folders of those that look
//! only somewhere else. Each copy has a list of its files with their hashes, so that a newer version of Mosaic can replace what an older
//! one has written, and nothing else: guides that somebody has changed or written themselves stay as they are.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io, process};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_package::{canonical, sha256};
use mosaic_tools::files::{describe, shown};
use mosaic_tools::{Answer, Exit, Failure, Style};

use crate::skills::{SKILLS, Skill};

/// The folders with skills, the same in a project and in a home folder. The second value is a folder that has to be there already, for
/// agents that few people have.
///
/// From the documentation of each, in December 2026:
/// - `.agents/skills`: Codex, Cursor, Gemini CLI, Antigravity, GitHub Copilot, `OpenCode`, Goose, Zed, Kiro, Devin, Amp,
/// - `.claude/skills`: Claude Code, which reads no other,
/// - `.junie/skills`: Junie, the same,
/// - `.cline/skills`: Cline, which also reads `.claude/skills`, but only in projects.
const PLACES: &[(&str, Option<&str>)] = &[
    (".agents/skills", None),
    (".claude/skills", None),
    (".junie/skills", Some(".junie")),
    (".cline/skills", Some(".cline")),
];

/// The file in a copy with the hash and the path of every other, in the form that `shasum -c` reads.
const LIST: &str = ".mosaic-files";

/// How a copy of a guide is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// It wasn't there, and is now.
    Added,
    /// It was from another version of Mosaic, and is from this one now.
    Updated,
    /// It is the one of this version.
    Current,
    /// It is from another version of Mosaic.
    Old,
    /// Somebody has changed it, or it isn't from Mosaic.
    Foreign,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Updated => "updated",
            Self::Current => "current",
            Self::Old => "old",
            Self::Foreign => "changed",
        }
    }
}

/// A guide in a folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Installed {
    /// The guide.
    pub skill: &'static str,
    /// Its folder.
    pub folder: PathBuf,
    /// How it is.
    pub state: State,
}

/// What [`install`] has done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Installation(pub Vec<Installed>);

/// Puts all guides where agents look for them in a project or in a home folder. A folder called `skills` is taken as one of those places
/// itself, for agents that look somewhere else.
pub fn install(folder: &Path) -> Result<Installation, Failure> {
    let folder = canonical(folder)
        .ok()
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| Failure::usage(format!("there is no folder `{}`", folder.display())))?;
    let mut done = Vec::new();
    for place in places(&folder) {
        let failed = |error: io::Error| {
            let place = shown(&place);
            Failure::tool(format!(
                "nothing can be written into `{place}`: {}",
                describe(&error)
            ))
        };
        fs::create_dir_all(&place).map_err(failed)?;
        // Some people have made one of the places a link to another.
        let place = canonical(&place).map_err(failed)?;
        for skill in SKILLS.iter() {
            let folder = place.join(skill.name);
            if done.iter().any(|known: &Installed| known.folder == folder) {
                continue;
            }
            let state = match state(skill, &folder) {
                None => State::Added,
                Some(State::Old) => State::Updated,
                Some(state) => state,
            };
            if matches!(state, State::Added | State::Updated) {
                write(skill, &place).map_err(failed)?;
            }
            done.push(Installed {
                skill: skill.name,
                folder,
                state,
            });
        }
    }
    Ok(Installation(done))
}

/// Finds the copies in a folder that [`install`] has written there.
fn copies(folder: &Path) -> Vec<Installed> {
    let mut found: Vec<Installed> = Vec::new();
    for place in places(folder) {
        let Ok(place) = canonical(&place) else {
            continue;
        };
        for skill in SKILLS.iter() {
            let folder = place.join(skill.name);
            if found.iter().all(|known| known.folder != folder)
                && let Some(state) = state(skill, &folder)
            {
                found.push(Installed {
                    skill: skill.name,
                    folder,
                    state,
                });
            }
        }
    }
    found
}

fn places(folder: &Path) -> Vec<PathBuf> {
    if folder.file_name().is_some_and(|name| name == "skills") {
        return vec![folder.to_owned()];
    }
    let used = PLACES.iter().filter(|(_, needs)| {
        let is_there = |needed: &&str| folder.join(needed).is_dir();
        needs.as_ref().is_none_or(is_there)
    });
    used.map(|(place, _)| folder.join(place)).collect()
}

/// How the guide in a folder is, if there is something.
fn state(skill: &Skill, folder: &Path) -> Option<State> {
    fs::symlink_metadata(folder).ok()?;
    let Ok(mut files) = hashes(folder) else {
        return Some(State::Foreign);
    };
    let list = files.remove(Path::new(LIST));
    let wanted = skill.files.iter();
    let wanted: BTreeMap<_, _> = wanted
        .map(|file| (file.path.into(), file.hash.clone()))
        .collect();
    if files == wanted {
        return Some(State::Current);
    }
    // A link leads to somebody's own copy, whatever is in it.
    let is_link = fs::symlink_metadata(folder).is_ok_and(|kind| kind.is_symlink());
    let written = list.and_then(|_| read_list(&folder.join(LIST)));
    if !is_link && written.is_some_and(|written| written == files) {
        Some(State::Old)
    } else {
        Some(State::Foreign)
    }
}

/// The hash of every file in a folder, by path. Line breaks count as those of Unix, because Git can change them.
fn hashes(folder: &Path) -> io::Result<BTreeMap<PathBuf, String>> {
    let mut found = BTreeMap::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next)? {
            let place = entry?.path();
            // It is no part of a guide, and some programs leave it everywhere.
            if place.file_name().is_some_and(|name| name == ".DS_Store") {
                continue;
            }
            // Neither endless folders nor somebody's whole disk.
            let kind = fs::symlink_metadata(&place)?;
            if found.len() + folders.len() > 1000 || kind.is_symlink() || kind.len() > 1 << 20 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            if kind.is_dir() {
                folders.push(place);
            } else {
                let text = String::from_utf8_lossy(&fs::read(&place)?).replace("\r\n", "\n");
                let path = place.strip_prefix(folder).unwrap_or(&place).to_owned();
                found.insert(path, sha256::hex(text.as_bytes()));
            }
        }
    }
    Ok(found)
}

fn read_list(place: &Path) -> Option<BTreeMap<PathBuf, String>> {
    let text = fs::read_to_string(place).ok()?;
    let lines = text.lines().map(|line| {
        let (hash, path) = line.split_once("  ")?;
        Some((path.into(), hash.into()))
    });
    lines.collect()
}

/// Writes a guide next to where it belongs and moves it there, so that an agent never finds half of one.
fn write(skill: &Skill, place: &Path) -> io::Result<()> {
    let beside = |what: &str| place.join(format!(".{}.{}.{what}", skill.name, process::id()));
    let (new, old) = (beside("new"), beside("old"));
    let target = place.join(skill.name);
    let written = write_files(skill, &new).and_then(|()| {
        let is_there = target.exists();
        if is_there {
            fs::rename(&target, &old)?;
        }
        let moved = fs::rename(&new, &target);
        if moved.is_err() && is_there {
            fs::rename(&old, &target)?;
        }
        moved
    });
    // What can't be removed is in nobody's way.
    let _ = fs::remove_dir_all(&new);
    let _ = fs::remove_dir_all(&old);
    written
}

fn write_files(skill: &Skill, folder: &Path) -> io::Result<()> {
    let mut list = String::new();
    for file in &skill.files {
        let place = folder.join(file.path);
        fs::create_dir_all(place.parent().unwrap_or(folder))?;
        fs::write(place, file.text)?;
        list.push_str(&format!("{}  {}\n", file.hash, file.path));
    }
    fs::write(folder.join(LIST), list)
}

impl Answer for Installation {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for copy in &self.0 {
            let word = match copy.state {
                State::Foreign => style.warning(copy.state.name()),
                _ => style.good(copy.state.name()),
            };
            out.push_str(&format!("{word} {}\n", shown(&copy.folder)));
        }
        if self.exit() != Exit::Fine {
            out.push_str("Somebody has changed those that are marked `changed`, so they stay as they are. To get the ones of this version, remove them first.\n");
        }
        out
    }

    fn json(&self) -> Json {
        obj! { "skills" => Json::Arr(self.0.iter().map(Installed::json).collect()) }
    }

    fn exit(&self) -> Exit {
        let is_foreign = |copy: &Installed| copy.state == State::Foreign;
        if self.0.iter().any(is_foreign) {
            Exit::Problem
        } else {
            Exit::Fine
        }
    }
}

impl Installed {
    fn json(&self) -> Json {
        obj! {
            "name" => self.skill,
            "folder" => shown(&self.folder),
            "state" => self.state.name(),
        }
    }
}

/// The guides that there are, and the copies in the current folder and in the home folder.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Guides(Vec<Installed>);

/// Looks for copies of the guides.
pub fn guides() -> Guides {
    let mut found = copies(Path::new("."));
    let home = env::home_dir().filter(|home| !home.as_os_str().is_empty());
    for copy in home.iter().flat_map(|home| copies(home)) {
        if !found.contains(&copy) {
            found.push(copy);
        }
    }
    Guides(found)
}

impl Answer for Guides {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for skill in SKILLS.iter() {
            let about = style.wrap(skill.about, 2, 2);
            out.push_str(&format!("{}\n  {about}\n", style.name(skill.name)));
        }
        out.push('\n');
        for copy in &self.0 {
            let word = match copy.state {
                State::Old | State::Foreign => style.warning(copy.state.name()),
                _ => style.good(copy.state.name()),
            };
            out.push_str(&format!("{word} {}\n", shown(&copy.folder)));
        }
        let hint = if self.0.iter().any(|copy| copy.state == State::Old) {
            "Those marked `old` are from another version of Mosaic. `mosaic skills --install <folder>` replaces them."
        } else if self.0.is_empty() {
            "`mosaic skills --install .` puts them where agents look in this project, and `--install ~` where they look in every project. \
             Agents that use `mosaic mcp` have them already."
        } else {
            ""
        };
        if !hint.is_empty() {
            out.push_str(&format!("{}\n", style.wrap(hint, 0, 0)));
        }
        out
    }

    fn json(&self) -> Json {
        let skills = SKILLS.iter();
        let skills = skills.map(|skill| obj! { "name" => skill.name, "about" => skill.about });
        obj! {
            "skills" => Json::Arr(skills.collect()),
            "installed" => Json::Arr(self.0.iter().map(Installed::json).collect()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that is there as long as this value.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("mosaic skills {} {name}", process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(canonical(&folder).unwrap())
        }

        fn states(&self) -> Vec<(String, State)> {
            let done = install(&self.0).unwrap().0;
            let path = |copy: &Installed| {
                copy.folder
                    .strip_prefix(&self.0)
                    .unwrap()
                    .display()
                    .to_string()
            };
            let states = done
                .iter()
                .map(|copy| (path(copy).replace('\\', "/"), copy.state));
            states.collect()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn all(places: &[&str], state: State) -> Vec<(String, State)> {
        let of = |place: &&str| {
            let place = (*place).to_owned();
            SKILLS
                .iter()
                .map(move |skill| (format!("{place}/{}", skill.name), state))
        };
        places.iter().flat_map(of).collect()
    }

    /// Programs for agents take the folder of a plugin and nothing beside it, so the guides are in there once more.
    #[test]
    fn the_plugin_is_up_to_date() {
        let agents = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../editors/agents");
        let how = "run `python3 editors/agents/make.py`";
        for skill in SKILLS.iter() {
            let copy = hashes(&agents.join("skills").join(skill.name)).unwrap_or_default();
            let wanted = skill.files.iter();
            let wanted: BTreeMap<PathBuf, _> = wanted
                .map(|file| (file.path.into(), file.hash.clone()))
                .collect();
            assert_eq!(copy, wanted, "{}: {how}", skill.name);
        }
        let copies = fs::read_dir(agents.join("skills")).unwrap().count();
        assert_eq!(copies, SKILLS.len(), "{how}");
        let version = format!("\"version\": \"{}\"", env!("CARGO_PKG_VERSION"));
        for file in [
            ".codex-plugin/plugin.json",
            ".plugin/plugin.json",
            "../vscode/agents/mosaic/.cursor-plugin/plugin.json",
            "../../gemini-extension.json",
        ] {
            let about = fs::read_to_string(agents.join(file)).unwrap();
            assert!(about.contains(&version), "{file}: {how}");
        }
        // They would win over the descriptions of each program, as the README says.
        for file in ["plugin.json", "mcp.json", "hooks/hooks.json", "hooks.json"] {
            assert!(!agents.join(file).exists(), "{file}");
        }
    }

    #[test]
    fn every_place_once() {
        let folder = Folder::new("places");
        let usual = [".agents/skills", ".claude/skills"];
        assert_eq!(folder.states(), all(&usual, State::Added));
        assert_eq!(folder.states(), all(&usual, State::Current));
        for skill in SKILLS.iter() {
            for file in &skill.files {
                let place = folder
                    .0
                    .join(".claude/skills")
                    .join(skill.name)
                    .join(file.path);
                assert_eq!(fs::read_to_string(place).unwrap(), file.text);
            }
        }
        fs::create_dir(folder.0.join(".junie")).unwrap();
        let states = folder.states();
        assert_eq!(states[6..], all(&[".junie/skills"], State::Added));
        assert_eq!(
            install(&folder.0.join("nowhere")).unwrap_err().exit,
            Exit::Usage
        );
        // Nothing that was needed on the way is left.
        for place in usual {
            let count = fs::read_dir(folder.0.join(place)).unwrap().count();
            assert_eq!(count, SKILLS.len());
        }
        fs::create_dir(folder.0.join("skills")).unwrap();
        let own = install(&folder.0.join("skills")).unwrap().0;
        assert_eq!(own[0].folder, folder.0.join("skills/mosaic"));
    }

    #[test]
    fn replaces_only_its_own() {
        let folder = Folder::new("own");
        folder.states();
        let place = folder.0.join(".agents/skills/mosaic");
        let state = |folder: &Folder| {
            let states = folder.states();
            states
                .iter()
                .find(|(path, _)| path == ".agents/skills/mosaic")
                .unwrap()
                .1
        };
        let first = SKILLS[0].files[0].text;

        // As an older version would have left it, with a file that isn't there any more.
        let old = [("SKILL.md", "old"), ("references/gone.md", "gone")];
        let lists = old.map(|(path, text)| format!("{}  {path}\n", sha256::hex(text.as_bytes())));
        let make_old = || {
            fs::remove_dir_all(&place).unwrap();
            fs::create_dir_all(place.join("references")).unwrap();
            for (path, text) in old {
                fs::write(place.join(path), text).unwrap();
            }
            fs::write(place.join(LIST), lists.concat()).unwrap();
        };
        make_old();
        let found = copies(&folder.0);
        assert_eq!(found[0].state, State::Old);
        assert_eq!(state(&folder), State::Updated);
        assert!(!place.join("references/gone.md").exists());
        assert_eq!(fs::read_to_string(place.join("SKILL.md")).unwrap(), first);

        // Changed, or with something more, or not from here at all.
        make_old();
        fs::write(place.join("SKILL.md"), "mine").unwrap();
        assert_eq!(state(&folder), State::Foreign);
        make_old();
        fs::write(place.join("notes.md"), "mine").unwrap();
        assert_eq!(state(&folder), State::Foreign);
        assert_eq!(fs::read_to_string(place.join("notes.md")).unwrap(), "mine");
        fs::remove_dir_all(&place).unwrap();
        fs::write(&place, "a file").unwrap();
        assert_eq!(state(&folder), State::Foreign);

        // Git may have changed the line breaks.
        fs::remove_file(&place).unwrap();
        assert_eq!(state(&folder), State::Added);
        fs::write(place.join("SKILL.md"), first.replace('\n', "\r\n")).unwrap();
        assert_eq!(state(&folder), State::Current);
    }

    #[cfg(unix)]
    #[test]
    fn links() {
        use std::os::unix::fs::symlink;
        // One place leads to the other.
        let folder = Folder::new("links");
        fs::create_dir_all(folder.0.join(".agents/skills")).unwrap();
        fs::create_dir(folder.0.join(".claude")).unwrap();
        symlink("../.agents/skills", folder.0.join(".claude/skills")).unwrap();
        assert_eq!(folder.states(), all(&[".agents/skills"], State::Added));

        // A single guide leads to somebody's own.
        fs::create_dir(folder.0.join("mine")).unwrap();
        fs::write(folder.0.join("mine/SKILL.md"), "mine").unwrap();
        let place = folder.0.join(".agents/skills/mosaic");
        fs::remove_dir_all(&place).unwrap();
        symlink("../../mine", &place).unwrap();
        assert_eq!(folder.states()[0].1, State::Foreign);
        assert_eq!(
            fs::read_to_string(folder.0.join("mine/SKILL.md")).unwrap(),
            "mine"
        );
        fs::remove_file(&place).unwrap();
        symlink("nowhere", &place).unwrap();
        assert_eq!(folder.states()[0].1, State::Foreign);
    }
}
