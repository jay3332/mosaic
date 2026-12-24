//! Finds a package of npm and the file with its declarations. Nothing is downloaded, and nothing in a package is run.

use std::path::{Path, PathBuf};

use mosaic_base::json::Json;

use crate::options::JsOptions;
use crate::problem::Problem;

/// A package that is there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Package {
    /// The version that its `package.json` says. A file of the project has none.
    pub version: Option<String>,
    /// The file with the declarations.
    pub types: PathBuf,
}

/// Finds `marked`, `date-fns/fp` or `./slider.js`.
pub(super) fn find(name: &str, options: &JsOptions) -> Result<Package, Problem> {
    if name.starts_with("./") {
        let file = options.project.join(name);
        let types = beside(&file).ok_or_else(|| {
            Problem::new(format!("`{name}` has no declarations"))
                .hint("They stand next to it: `slider.d.ts` for `slider.js`. TypeScript writes them with `tsc --declaration`.")
        })?;
        return Ok(Package {
            version: None,
            types,
        });
    }
    let (package, entry) = split(name)?;
    let start = std::path::absolute(&options.project).unwrap_or_else(|_| options.project.clone());
    let folders: Vec<PathBuf> = start
        .ancestors()
        .map(|folder| folder.join("node_modules"))
        .collect();
    let is_there = |package: &str| {
        folders
            .iter()
            .map(|folder| folder.join(package))
            .find(|folder| folder.join("package.json").is_file())
    };
    let Some(folder) = is_there(package) else {
        return Err(Problem::new(format!("the package `{package}` isn't there"))
            .hint(format!(
                "Install it in the project: `npm install {package}`."
            ))
            .hint(
                "It is looked for in `node_modules` of the project's folder and of those above it.",
            ));
    };
    let json = read(&folder)?;
    let version = json
        .get("version")
        .and_then(Json::as_str)
        .unwrap_or("0.0.0")
        .to_owned();
    let own = types(&folder, &json, entry);
    // `@types/left-pad` has the declarations of `left-pad`, and `@types/a__b` those of `@a/b`.
    let other = || {
        let folder = is_there(&format!(
            "@types/{}",
            package.trim_start_matches('@').replace('/', "__")
        ))?;
        types(&folder, &read(&folder).ok()?, entry)
    };
    let types = own.or_else(other).ok_or_else(|| match entry {
        Some(entry) if types(&folder, &json, None).is_some() => Problem::new(format!(
            "the package `{package}` has no entry `{entry}` with declarations"
        )),
        _ => Problem::new(format!(
            "the package `{package}` has no declarations for TypeScript"
        ))
        .hint(format!(
            "Others may have written some: `npm install --save-dev @types/{}`.",
            package.trim_start_matches('@').replace('/', "__")
        )),
    })?;
    Ok(Package {
        version: Some(version),
        types,
    })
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

fn read(folder: &Path) -> Result<Json, Problem> {
    let path = folder.join("package.json");
    let name = path.display();
    let text = std::fs::read_to_string(&path)
        .map_err(|error| Problem::new(format!("`{name}` can't be read: {error}")))?;
    Json::parse(&text).map_err(|error| Problem::new(format!("`{name}` is broken: {error}")))
}

/// The file with the declarations of an entry.
fn types(folder: &Path, json: &Json, entry: Option<&str>) -> Option<PathBuf> {
    let key = entry.map_or_else(|| ".".to_owned(), |entry| format!("./{entry}"));
    if let Some(exports) = json.get("exports") {
        // `"exports": "./a.js"` and `"exports": { "import": … }` are for `.`.
        let target = match exports {
            Json::Obj(all) if all.iter().any(|(key, _)| key.starts_with('.')) => {
                entry_of(all, &key)
            }
            _ if entry.is_none() => Some((exports, "")),
            _ => None,
        };
        if let Some(path) =
            target.and_then(|(target, star)| condition(target).map(|path| path.replace('*', star)))
        {
            let file = folder.join(path.trim_start_matches("./"));
            let found = if is_types(&path) && file.is_file() {
                Some(file)
            } else {
                beside(&file)
            };
            if found.is_some() {
                return found;
            }
        }
    }
    let file = match entry {
        Some(entry) => folder.join(entry),
        None => match ["types", "typings"]
            .iter()
            .find_map(|key| json.get(key)?.as_str())
        {
            Some(path) => folder.join(path.trim_start_matches("./")),
            None => folder.join(
                json.get("main")
                    .and_then(Json::as_str)
                    .unwrap_or("index.js"),
            ),
        },
    };
    let is_it = is_types(&file.to_string_lossy()) && file.is_file();
    if is_it {
        Some(file)
    } else {
        beside(&file).or_else(|| beside(&folder.join("index.js")).filter(|_| entry.is_none()))
    }
}

/// What `exports` says about an entry, and what `*` stands for in its path.
fn entry_of<'j>(exports: &'j [(String, Json)], key: &'j str) -> Option<(&'j Json, &'j str)> {
    if let Some((_, target)) = exports.iter().find(|(name, _)| name == key) {
        return Some((target, ""));
    }
    exports.iter().find_map(|(name, target)| {
        let (before, after) = name.split_once('*')?;
        Some((target, key.strip_prefix(before)?.strip_suffix(after)?))
    })
}

/// The path for somebody who imports the package and wants its types.
fn condition(target: &Json) -> Option<String> {
    match target {
        Json::Str(path) => Some(path.clone()),
        Json::Arr(all) => all.iter().find_map(condition),
        Json::Obj(all) => {
            let of = |name: &str| {
                all.iter()
                    .find(|(key, _)| key == name)
                    .and_then(|(_, target)| condition(target))
            };
            ["types", "import", "module", "browser", "default", "require"]
                .into_iter()
                .find_map(of)
        }
        _ => None,
    }
}

fn is_types(path: &str) -> bool {
    [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|end| path.ends_with(end))
}

/// `slider.d.ts` for `slider.js`, `slider` or a folder with an `index.d.ts`.
pub(super) fn beside(file: &Path) -> Option<PathBuf> {
    let path = file.to_string_lossy();
    if is_types(&path) {
        return file.is_file().then(|| file.to_owned());
    }
    let ends = [
        (".mjs", ".d.mts"),
        (".cjs", ".d.cts"),
        (".js", ".d.ts"),
        (".mts", ".d.mts"),
        (".cts", ".d.cts"),
        (".ts", ".d.ts"),
        ("", ".d.ts"),
        ("", "/index.d.ts"),
    ];
    let paths = ends.iter().filter_map(|(js, types)| {
        Some(PathBuf::from(format!("{}{types}", path.strip_suffix(js)?)))
    });
    paths.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let json = Json::parse(r#"{"./a/*": {"import": {"types": "./t/*.d.ts", "default": "./*.js"}}, ".": ["./i.js"]}"#).unwrap();
        let Json::Obj(all) = &json else { panic!() };
        let (target, star) = entry_of(all, "./a/x/y").unwrap();
        assert_eq!(
            (condition(target).as_deref(), star),
            (Some("./t/*.d.ts"), "x/y")
        );
        assert_eq!(
            condition(entry_of(all, ".").unwrap().0).as_deref(),
            Some("./i.js")
        );
        assert!(entry_of(all, "./b").is_none());
    }
}
