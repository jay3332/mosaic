//! Finds packages of npm and files in them, by the rules of Node and TypeScript. Nothing is downloaded, and nothing in a
//! package is run.
//!
//! A package can come from anybody. A file of one is only read if it really is inside of the package's folder, after all
//! links are followed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mosaic_base::json::Json;

use crate::options::JsOptions;
use crate::problem::Problem;

/// The largest file that is read, in bytes. The largest declarations of real packages have about 2 million.
const LARGEST: u64 = 32 << 20;

/// The version of TypeScript that packages are asked about, which can have other files for older ones.
const TYPESCRIPT: [u32; 2] = [6, 0];

/// A file, and the folder that it may not lead out of. Both are without links.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct Place {
    pub path: PathBuf,
    pub root: PathBuf,
}

/// A package that is there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Package {
    /// The version that its `package.json` says. A file of the project has none.
    pub version: Option<String>,
    /// What it says about itself in one line.
    pub description: String,
    /// The file with the declarations.
    pub types: Place,
    /// The file with the code, if it was found.
    pub code: Option<Place>,
}

/// A folder with a `package.json`.
#[derive(Debug)]
struct Folder {
    /// The folder without links.
    root: PathBuf,
    json: Json,
}

/// Looks for packages, and remembers those that it has seen.
#[derive(Default)]
pub(super) struct Finder {
    folders: RefCell<HashMap<PathBuf, Option<Rc<Folder>>>>,
}

impl Finder {
    /// Finds `marked`, `date-fns/fp` or `./slider.js`.
    pub fn find(&self, name: &str, options: &JsOptions) -> Result<Package, Problem> {
        let project =
            std::path::absolute(&options.project).unwrap_or_else(|_| options.project.clone());
        if name.starts_with("./") {
            return self.own_file(name, &project);
        }
        let (package, entry) = split(name)?;
        let folders: Vec<PathBuf> = project
            .ancestors()
            .map(|it| it.join("node_modules"))
            .collect();
        let Some(folder) = folders.iter().find_map(|it| self.folder(&it.join(package))) else {
            return Err(match folders.iter().find(|it| it.join(package).join("package.json").exists()) {
                Some(it) => Problem::new(format!(
                    "`{}` is broken",
                    it.join(package).join("package.json").display()
                )),
                None => Problem::new(format!("the package `{package}` isn't there"))
                    .hint(format!("Install it in the project: `npm install {package}`."))
                    .hint("It is looked for in `node_modules` of the project's folder and of those above it."),
            });
        };
        let other = || {
            folders
                .iter()
                .find_map(|it| self.folder(&it.join(for_types(package))))
        };
        let types = folder.types(entry).or_else(|| other()?.types(entry));
        let types =
            types.ok_or_else(|| self.no_types(&folder, package, entry, other().is_some()))?;
        let text = |key: &str| {
            folder
                .json
                .get(key)
                .and_then(Json::as_str)
                .unwrap_or("")
                .to_owned()
        };
        let version = text("version");
        Ok(Package {
            version: Some(if version.is_empty() {
                "0.0.0".into()
            } else {
                version
            }),
            description: text("description"),
            types,
            code: folder.code(entry),
        })
    }

    /// Why a package has no declarations.
    fn no_types(
        &self,
        folder: &Folder,
        package: &str,
        entry: Option<&str>,
        has_other: bool,
    ) -> Problem {
        if let Some(entry) = entry
            && (has_other || folder.types(None).is_some())
        {
            return Problem::new(format!(
                "the package `{package}` has no entry `{entry}` with declarations"
            ));
        }
        let problem = Problem::new(format!(
            "the package `{package}` has no declarations for TypeScript"
        ));
        if has_other {
            // An old or an empty `@types/x`.
            return problem.hint(format!(
                "`{}` is there, but has none either.",
                for_types(package)
            ));
        }
        problem
            .hint(format!(
                "Others may have written some: `npm install --save-dev {}`.",
                for_types(package)
            ))
            .hint(
                "If nobody has, write the block by hand: chapter 18 of the specification says how.",
            )
    }

    /// A file of the project, with its declarations next to it.
    fn own_file(&self, name: &str, project: &Path) -> Result<Package, Problem> {
        let root = fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        let types = beside(&root, name).ok_or_else(|| {
            Problem::new(format!("`{name}` has no declarations"))
                .hint("They stand next to it: `slider.d.ts` for `slider.js`. TypeScript writes them with `tsc --declaration`.")
        })?;
        Ok(Package {
            version: None,
            description: String::new(),
            types,
            code: inside(&root, name),
        })
    }

    /// What `from "name"` means in a file. `None` if it isn't there, or not for others to see.
    pub fn resolve(&self, from: &Place, name: &str) -> Option<Place> {
        if name.starts_with('.') {
            let folder = from
                .path
                .parent()?
                .strip_prefix(&from.root)
                .ok()?
                .to_str()?;
            return beside(&from.root, &join(folder, name)?);
        }
        if let Some(name) = name.strip_prefix('#') {
            // `imports` in the `package.json` of the package itself.
            let own = self.folder(&from.root)?;
            let target = own
                .json
                .get("imports")
                .and_then(|all| target(all, &format!("#{name}")));
            return beside(&own.root, &target?);
        }
        let (package, entry) = split(name).ok()?;
        for folder in from.path.ancestors().skip(1) {
            // A package can name itself.
            let is_own =
                |it: &Rc<Folder>| it.json.get("name").and_then(Json::as_str) == Some(package);
            let own = (folder == from.root).then(|| self.folder(folder)).flatten();
            let modules = folder.join("node_modules");
            let found = own.filter(is_own).and_then(|it| it.types(entry));
            let found = found.or_else(|| self.folder(&modules.join(package))?.types(entry));
            let found =
                found.or_else(|| self.folder(&modules.join(for_types(package)))?.types(entry));
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn folder(&self, path: &Path) -> Option<Rc<Folder>> {
        if let Some(known) = self.folders.borrow().get(path) {
            return known.clone();
        }
        let read = || {
            let root = fs::canonicalize(path).ok()?;
            let json = Json::parse(&read(&inside(&root, "package.json")?.path)?).ok()?;
            Some(Rc::new(Folder { root, json }))
        };
        let found = read();
        self.folders
            .borrow_mut()
            .insert(path.to_owned(), found.clone());
        found
    }
}

impl Folder {
    /// The file with the declarations of an entry.
    fn types(&self, entry: Option<&str>) -> Option<Place> {
        let key = entry.map_or_else(|| ".".to_owned(), |entry| format!("./{entry}"));
        if let Some(exports) = self.json.get("exports")
            && let Some(found) = targets(exports, &key, "types")
                .iter()
                .find_map(|path| beside(&self.root, path))
        {
            return Some(found);
        }
        // Without `exports`, or by the older rules, which some packages still follow for TypeScript.
        let text = |key: &str| self.json.get(key).and_then(Json::as_str);
        let main = ["types", "typings"].iter().find_map(|key| text(key));
        let path = entry.or(main).or_else(|| text("main")).unwrap_or("index");
        let for_version = self
            .json
            .get("typesVersions")
            .and_then(|all| for_version(all, path));
        for_version
            .and_then(|path| self.file_or_folder(&path))
            .or_else(|| self.file_or_folder(path))
            .or_else(|| {
                entry
                    .is_none()
                    .then(|| beside(&self.root, "index"))
                    .flatten()
            })
    }

    /// A file, or a folder that has a `package.json` of its own.
    fn file_or_folder(&self, path: &str) -> Option<Place> {
        let json = || {
            Json::parse(&read(
                &inside(&self.root, &format!("{path}/package.json"))?.path,
            )?)
            .ok()
        };
        beside(&self.root, path).or_else(|| {
            let json = json()?;
            let main = ["types", "typings", "main"]
                .iter()
                .find_map(|key| json.get(key)?.as_str())?;
            beside(&self.root, &join(path, main)?)
        })
    }

    /// The file with the code of an entry, as a page would load it.
    fn code(&self, entry: Option<&str>) -> Option<Place> {
        let key = entry.map_or_else(|| ".".to_owned(), |entry| format!("./{entry}"));
        if let Some(exports) = self.json.get("exports") {
            return targets(exports, &key, "browser")
                .iter()
                .find_map(|path| inside(&self.root, path));
        }
        let text = |key: &str| self.json.get(key).and_then(Json::as_str);
        let path = entry
            .or_else(|| text("module"))
            .or_else(|| text("main"))
            .unwrap_or("index.js");
        ["", ".js", "/index.js"]
            .iter()
            .find_map(|end| inside(&self.root, &format!("{path}{end}")))
    }

    /// Whether a file of the package has `import` and `export`.
    fn is_module(&self, path: &Path) -> bool {
        match path.extension().and_then(|end| end.to_str()) {
            Some("mjs") => true,
            Some("cjs") => false,
            _ => {
                let mut folders = path
                    .ancestors()
                    .skip(1)
                    .take_while(|it| it.starts_with(&self.root));
                let json =
                    folders.find_map(|it| Json::parse(&read(&it.join("package.json"))?).ok());
                json.and_then(|json| Some(json.get("type")?.as_str()? == "module"))
                    .unwrap_or(false)
            }
        }
    }
}

/// Whether the file with the code of a package has `import` and `export`, and its text.
pub(super) fn code(place: &Place) -> Option<(bool, String)> {
    let text = read(&place.path)?;
    let folder = Folder {
        root: place.root.clone(),
        json: Json::Null,
    };
    // The field `module` is for files that have them, whatever `type` says.
    let has_export = || {
        let mut lines = text.lines().map(str::trim_start);
        lines.any(|line| {
            [
                "export ", "export{", "export*", "import ", "import{", "import\"",
            ]
            .iter()
            .any(|it| line.starts_with(it))
        }) || text.contains(";export{")
            || text.contains(";export default")
            || text.contains("}export{")
    };
    Some((folder.is_module(&place.path) || has_export(), text))
}

/// Whether code without `export` says that it exports a name, in one of the ways that Node and other tools look for:
/// `exports.name =`, `exports["name"] =`, `defineProperty(exports, "name"`, and `module.exports = { name, other: value }`.
pub(super) fn says_export(text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let is_set = |rest: &str| {
        let rest = rest.trim_start();
        rest.starts_with('=') && !rest.starts_with("==")
    };
    for (at, _) in text.match_indices("exports") {
        if text[..at].ends_with(is_part) {
            continue;
        }
        let rest = &text[at + "exports".len()..];
        let is_there = if let Some(rest) = rest.strip_prefix('.') {
            rest.strip_prefix(name).is_some_and(is_set)
        } else if let Some(rest) = rest.strip_prefix('[') {
            let rest = rest.trim_start_matches(['"', '\'']);
            let rest = rest.strip_prefix(name);
            rest.is_some_and(|rest| is_set(rest.trim_start_matches(['"', '\'', ']'])))
        } else if let Some(rest) = rest.trim_start().strip_prefix(',') {
            let rest = rest.trim_start().trim_start_matches(['"', '\'']);
            let rest = rest.strip_prefix(name);
            text[..at].ends_with('(') && rest.is_some_and(|rest| rest.starts_with(['"', '\'']))
        } else if is_set(rest) {
            let value = rest.trim_start()[1..].trim_start();
            // The names are those of another file then.
            value.starts_with("require(")
                || value
                    .strip_prefix('{')
                    .is_some_and(|value| lists_export(value, name))
        } else {
            false
        };
        if is_there {
            return true;
        }
    }
    false
}

/// Whether a name is in `a, b: c, 'd': e }`. What stands behind the first value that isn't a name is never seen.
fn lists_export(mut text: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let word = |text: &mut &str| {
        let rest = text.trim_start().trim_start_matches(['"', '\'']);
        let end = rest.find(|c| !is_part(c)).unwrap_or(rest.len());
        let word = rest[..end].to_owned();
        *text = rest[end..].trim_start_matches(['"', '\'']).trim_start();
        word
    };
    loop {
        let found = word(&mut text);
        if found.is_empty() {
            return false;
        }
        if let Some(rest) = text.strip_prefix(':') {
            text = rest.trim_start();
            // A text or a number ends it.
            if !text.starts_with(|c| is_part(c) && !c.is_ascii_digit()) {
                return false;
            }
            word(&mut text);
        }
        if found == name {
            return true;
        }
        match text.strip_prefix(',') {
            Some(rest) => text = rest,
            None => return false,
        }
    }
}

/// The package with the declarations of `package`, which others wrote: `@types/left-pad` or `@types/a__b`.
fn for_types(package: &str) -> String {
    format!(
        "@types/{}",
        package.trim_start_matches('@').replace('/', "__")
    )
}

/// What `version` says in a block: `4` for `4.4.0`, and `0.3` for `0.3.1`, because a package before 1.0 can change
/// with each number after the first.
pub(super) fn major(version: &str) -> String {
    let mut parts = version.split(['.', '-', '+']);
    match (parts.next().unwrap_or("0"), parts.next()) {
        ("0", Some(minor)) => format!("0.{minor}"),
        (major, _) => major.to_owned(),
    }
}

/// `@scope/name/some/entry`: the package and the entry.
fn split(name: &str) -> Result<(&str, Option<&str>), Problem> {
    let from = if name.starts_with('@') {
        name.find('/').map_or(name.len(), |i| i + 1)
    } else {
        0
    };
    let (package, entry) = match name[from..].find('/') {
        Some(i) => (&name[..from + i], Some(&name[from + i + 1..])),
        None => (name, None),
    };
    let is_part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._~".contains(c))
    };
    let mut parts = package
        .trim_start_matches('@')
        .split('/')
        .chain(entry.into_iter().flat_map(|entry| entry.split('/')));
    if parts.all(is_part) && package.starts_with('@') == package.contains('/') {
        return Ok((package, entry));
    }
    Err(Problem::new(format!("`{name}` isn't the name of a package"))
        .hint("It looks like `marked`, `@scope/name` or `date-fns/fp`. A file of the project begins with `./`."))
}

/// Reads a text. Only a real file, and none that is too large.
pub(super) fn read(path: &Path) -> Option<String> {
    let about = fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > LARGEST {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    Some(
        String::from_utf8(bytes)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
    )
}

/// A path in a package, from a folder in it. `None` if it leads out.
fn join(folder: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder
        .split(['/', '\\'])
        .filter(|it| !matches!(*it, "" | "."))
        .collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => _ = parts.pop()?,
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// A file in a package, if it really is there and in it.
fn inside(root: &Path, path: &str) -> Option<Place> {
    let path = fs::canonicalize(root.join(join("", path)?)).ok()?;
    (path.starts_with(root) && path.is_file()).then(|| Place {
        path,
        root: root.to_owned(),
    })
}

fn is_types(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|end| path.ends_with(end))
}

/// `slider.d.ts` for `slider.js`, `slider` or a folder with an `index.d.ts`.
fn beside(root: &Path, path: &str) -> Option<Place> {
    if is_types(path) {
        return inside(root, path);
    }
    let ends = [
        (".mjs", ".d.mts"),
        (".cjs", ".d.cts"),
        (".js", ".d.ts"),
        (".mts", ".d.mts"),
        (".cts", ".d.cts"),
        (".tsx", ".d.ts"),
        (".ts", ".d.ts"),
        ("", ".d.ts"),
        ("", ".d.mts"),
        ("", ".d.cts"),
        ("", "/index.d.ts"),
        ("", "/index.d.mts"),
        ("", "/index.d.cts"),
    ];
    let path = path.trim_end_matches('/');
    ends.iter()
        .find_map(|(js, types)| inside(root, &format!("{}{types}", path.strip_suffix(js)?)))
}

/// The files that `exports` has for an entry, the best first. `first` is a condition that comes before all others.
fn targets(exports: &Json, key: &str, first: &str) -> Vec<String> {
    // `"exports": "./a.js"` and `"exports": { "import": … }` are for `.`.
    let is_for_all =
        !matches!(exports, Json::Obj(all) if all.iter().any(|(key, _)| key.starts_with('.')));
    let (it, star) = if is_for_all {
        if key != "." {
            return Vec::new();
        }
        (exports, "")
    } else {
        match entry_of(exports, key) {
            Some(found) => found,
            None => return Vec::new(),
        }
    };
    // Who imports it with `import`, and then everybody else.
    let import = [first, "import", "module-sync", "default"];
    let others = [
        first,
        "import",
        "module",
        "browser",
        "require",
        "node",
        "development",
        "production",
        "default",
    ];
    let mut out = Vec::new();
    for names in [&import[..], &others[..]] {
        condition(it, names, &mut out, 0);
    }
    out.iter().map(|path| path.replace('*', star)).collect()
}

/// The first target of an entry of `imports`.
fn target(imports: &Json, key: &str) -> Option<String> {
    let (it, star) = entry_of(imports, key)?;
    let mut out = Vec::new();
    condition(
        it,
        &["types", "import", "require", "browser", "node", "default"],
        &mut out,
        0,
    );
    out.first().map(|path| path.replace('*', star))
}

/// What `exports` says about an entry, and what `*` stands for in its path. Of several patterns, the longest one counts.
fn entry_of<'j>(exports: &'j Json, key: &'j str) -> Option<(&'j Json, &'j str)> {
    let Json::Obj(all) = exports else { return None };
    if let Some((_, target)) = all.iter().find(|(name, _)| name == key) {
        return Some((target, ""));
    }
    let matches = all.iter().filter_map(|(name, target)| {
        let (before, after) = name.split_once('*')?;
        let star = key.strip_prefix(before)?.strip_suffix(after)?;
        Some((before.len(), target, star))
    });
    // An entry that is `null` hides what a shorter pattern would show.
    let (_, target, star) = matches.max_by_key(|(len, ..)| *len)?;
    (*target != Json::Null).then_some((target, star))
}

/// Adds the paths for somebody who knows some conditions, in the order of the package.
fn condition(target: &Json, known: &[&str], out: &mut Vec<String>, depth: u32) {
    match target {
        Json::Str(path) => {
            if !out.contains(path) {
                out.push(path.clone());
            }
        }
        Json::Arr(all) if depth < 20 => all
            .iter()
            .for_each(|it| condition(it, known, out, depth + 1)),
        Json::Obj(all) if depth < 20 => {
            for (key, target) in all {
                // `types@>=5.2`
                let is_known = match key.split_once('@') {
                    Some((name, range)) => known.contains(&name) && fits(range),
                    None => known.contains(&key.as_str()),
                };
                if is_known {
                    condition(target, known, out, depth + 1);
                }
            }
        }
        _ => {}
    }
}

/// `"typesVersions": { ">=4.2": { "*": ["ts4.2/*"] } }`
fn for_version(all: &Json, path: &str) -> Option<String> {
    let Json::Obj(all) = all else { return None };
    let (_, paths) = all.iter().find(|(range, _)| fits(range))?;
    let (target, star) = entry_of(paths, path.trim_start_matches("./"))?;
    let first = match target {
        Json::Arr(all) => all.first()?.as_str()?,
        it => it.as_str()?,
    };
    Some(first.replace('*', star))
}

/// Whether a range such as `>=4.2 <7` or `<=5.0 || *` has [`TYPESCRIPT`].
fn fits(range: &str) -> bool {
    range.split("||").any(|part| {
        part.replace("> ", ">")
            .replace("< ", "<")
            .replace("= ", "=")
            .split_whitespace()
            .all(|it| {
                let number = it.trim_start_matches(['<', '>', '=', '~', '^', 'v']);
                let sign = &it[..it.len() - number.len()];
                let mut parts = number
                    .split(['.', '-'])
                    .map(|it| it.parse::<u32>().unwrap_or(0));
                let wanted = [parts.next().unwrap_or(0), parts.next().unwrap_or(0)];
                match sign.trim_end_matches('v') {
                    ">=" => TYPESCRIPT >= wanted,
                    ">" => TYPESCRIPT > wanted,
                    "<=" => TYPESCRIPT <= wanted,
                    "<" => TYPESCRIPT < wanted,
                    "^" => TYPESCRIPT[0] == wanted[0] && TYPESCRIPT >= wanted,
                    _ => number.starts_with('*') || TYPESCRIPT == wanted,
                }
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `Object.keys(await import(…))` says in Node.
    #[test]
    fn exports_without_export() {
        let has = |text: &str, name: &str| says_export(text, name);
        assert!(has("exports.add = add;", "add"));
        assert!(has("module.exports.add=add", "add"));
        assert!(has("exports['add'] = 1", "add"));
        assert!(has("Object.defineProperty(exports, \"add\", {})", "add"));
        assert!(has("module.exports = { sub, 'x': y, add }", "add"));
        assert!(has(
            "module.exports = { sub, add: require('fs'), y }",
            "add"
        ));
        assert!(has("exports = module.exports = { sub, add }", "add"));
        assert!(!has("module.exports = { sub, add: 'x', y }", "add"));
        assert!(!has(
            "module.exports = { sub, x: require('fs'), add }",
            "add"
        ));
        assert!(has("module.exports = require('./other')", "add"));
        assert!(!has(
            "exports.adder = 1; exports.add == 2; my_exports.add = 1",
            "add"
        ));
        assert!(!has("module.exports = { sub() {}, add }", "add"));
        assert!(!has(
            "module.exports = { sub: function () {}, add }",
            "sub2"
        ));
        assert!(!has("iconv = module.exports; iconv.add = 1", "add"));
        assert!(!has("module.exports = {", "add"));
    }

    #[test]
    fn names() {
        for (name, wanted) in [
            ("marked", Some(("marked", None))),
            ("@a/b", Some(("@a/b", None))),
            ("@a/b/c/d", Some(("@a/b", Some("c/d")))),
            ("date-fns/fp", Some(("date-fns", Some("fp")))),
            ("chart.js", Some(("chart.js", None))),
            ("", None),
            ("@a", None),
            ("../x", None),
            ("a/../b", None),
            ("/etc", None),
            ("a b", None),
        ] {
            assert_eq!(split(name).ok(), wanted, "{name}");
        }
    }

    #[test]
    fn versions() {
        for (version, wanted) in [
            ("18.4.4", "18"),
            ("0.3.1", "0.3"),
            ("1.0.0-beta.1", "1"),
            ("2", "2"),
        ] {
            assert_eq!(major(version), wanted);
        }
    }

    #[test]
    fn conditions() {
        let json = |text: &str| Json::parse(text).unwrap();
        let all = json(
            r#"{"./a/*": {"require": "./*.cjs", "import": {"types@<5": "./old/*.d.ts", "types": "./t/*.d.ts", "default": "./*.js"}},
                "./a/secret/*": null, ".": ["./i.js"], "./b": {"node": null, "default": "./b.js"}}"#,
        );
        let of = |key: &str| targets(&all, key, "types");
        assert_eq!(of("./a/x/y"), ["./t/x/y.d.ts", "./x/y.js", "./x/y.cjs"]);
        assert_eq!(of("."), ["./i.js"]);
        assert_eq!(of("./b"), ["./b.js"]);
        assert!(of("./a/secret/x").is_empty() && of("./c").is_empty());
        assert_eq!(
            targets(&json(r#"{"default": "./x.js"}"#), ".", "types"),
            ["./x.js"]
        );
        assert!(targets(&json(r#""./x.js""#), "./y", "types").is_empty());
    }

    #[test]
    fn versions_of_typescript() {
        for (range, wanted) in [
            (">=4.2", true),
            ("<5.0", false),
            (">= 4.2 < 7", true),
            ("*", true),
            ("<4 || >=6.0", true),
            ("5.9", false),
            ("6.0", true),
            ("^5.1", false),
        ] {
            assert_eq!(fits(range), wanted, "{range}");
        }
        let all = Json::parse(
            r#"{"<=5.0": {"*": ["old/*"]}, ">5": {"index.d.ts": ["new.d.ts"], "*": ["ts6/*"]}}"#,
        );
        let all = all.unwrap();
        assert_eq!(
            for_version(&all, "./index.d.ts").as_deref(),
            Some("new.d.ts")
        );
        assert_eq!(for_version(&all, "a/b").as_deref(), Some("ts6/a/b"));
    }

    #[test]
    fn paths() {
        for (folder, path, wanted) in [
            ("a/b", "./c.js", Some("a/b/c.js")),
            ("a/b", "../../c.js", Some("c.js")),
            ("a/b", "../../../c.js", None),
            ("", "/etc/passwd", Some("etc/passwd")),
            ("a", "..", Some("")),
        ] {
            assert_eq!(join(folder, path).as_deref(), wanted, "{folder} {path}");
        }
    }
}
