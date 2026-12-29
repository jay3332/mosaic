use std::fs;
use std::process::Command;

use mosaic_base::json::Json;

use super::{Changes, Dependencies};
use crate::answer::{Answer, Exit, Failure};
use crate::style::Style;
use crate::testing::TestFolder;
use mosaic_check::package::Loader;

const PLAIN: Style = Style {
    color: false,
    width: None,
};

const APP: &str = "name = \"app\"\nversion = \"1.0.0\"\n";

impl TestFolder {
    fn git(&self, repository: &str, arguments: &[&str]) {
        self.write("no-settings", "");
        let output = Command::new("git")
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "init.defaultBranch=main", "-C"])
            .arg(self.join(repository))
            .args(arguments)
            .env("GIT_CONFIG_GLOBAL", self.join("no-settings"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("git");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{arguments:?}: {errors}");
    }

    /// Commits a version of a package, which needs others.
    fn release(&self, name: &str, version: &str, needs: &[(&str, &str)]) {
        let mut text = format!("name = \"{name}\"\nversion = \"{version}\"\n\n[dependencies]\n");
        for (name, version) in needs {
            let url = self.url(name);
            text += &format!("{name} = {{ git = \"{url}\", version = \"{version}\" }}\n");
        }
        self.write(&format!("{name}/mosaic.toml"), text);
        self.write(&format!("{name}/src/{name}.mos"), "export const a = 1\n");
        self.write(&format!("{name}/src/deep/b.mos"), "export const b = 1\n");
        self.write(&format!("{name}/src/own.mos"), "const c = 1\n");
        if !self.join(name).join(".git").exists() {
            self.git(name, &["init", "--quiet"]);
        }
        self.git(name, &["add", "--all"]);
        self.git(name, &["commit", "--quiet", "--message", version]);
        self.git(name, &["tag", &format!("v{version}")]);
    }

    /// The address of a repository. The folder has a space and an `é`, which addresses can't have.
    fn url(&self, repository: &str) -> String {
        let path = self.join(repository).to_string_lossy().replace('\\', "/");
        let path = path.trim_start_matches("//?/");
        let slash = if path.starts_with('/') { "" } else { "/" };
        let mut url = format!("file://{slash}");
        for byte in path.bytes() {
            if byte.is_ascii_alphanumeric() || b"/:._-~".contains(&byte) {
                url.push(char::from(byte));
            } else {
                url += &format!("%{byte:02X}");
            }
        }
        url
    }

    fn dependencies(&self) -> Dependencies {
        let loader = Loader {
            cache: self.join("cache"),
            ..Loader::default()
        };
        let mut found = Dependencies::with(&self.join("app/src"), loader).unwrap();
        found.list = self.join("list").to_string_lossy().into_owned();
        found
    }

    /// The answer with short addresses.
    fn text(&self, changes: &Changes) -> String {
        changes
            .text(PLAIN)
            .replace(&self.url("x")[..self.url("x").len() - 1], "…/")
    }
}

/// `charts` needs `colors`, and both have several versions.
fn folder() -> TestFolder {
    let folder = TestFolder::new(&[("app/mosaic.toml", APP), ("app/src/main.mos", "")]);
    for version in ["1.2.0", "1.3.0"] {
        folder.release("colors", version, &[]);
    }
    folder.release("charts", "2.0.0", &[("colors", "1.2")]);
    folder.release("charts", "2.1.0", &[("colors", "1.3")]);
    folder.release("charts", "3.0.0", &[]);
    let about = format!("about = \"Charts\"\ngit = \"{}\"\n", folder.url("charts"));
    folder.write("list/charts.toml", about);
    folder
}

fn failure(changed: Result<Changes, Failure>) -> (Exit, String) {
    let failure = changed.unwrap_err();
    (failure.exit, failure.message)
}

#[test]
fn a_line_for_each_package() {
    let folder = folder();
    let app = folder.dependencies();
    let (charts, colors) = (folder.url("charts"), folder.url("colors"));

    let added = app.add(&format!("{charts}@2.0"), None).unwrap();
    assert_eq!(
        folder.text(&added),
        "added charts 2.0.0 from …/charts\n\
         also added colors 1.2.0 from …/colors\n\n\
         Modules to import: charts, charts.deep.b\n"
    );
    assert_eq!(app.names(), ["charts"]);

    let updated = app.update(&[], false).unwrap();
    assert_eq!(
        folder.text(&updated),
        "updated charts 2.0.0 to 2.1.0. There is 3.0.0, which isn't compatible: mosaic update charts --newest\n\
         also updated colors 1.2.0 to 1.3.0 from …/colors\n"
    );
    let kept = app.update(&["charts"], false).unwrap();
    assert_eq!(
        folder.text(&kept),
        "kept charts 2.1.0. There is 3.0.0, which isn't compatible: mosaic update charts --newest\n"
    );
    let newest = app.update(&["charts"], true).unwrap();
    assert_eq!(
        folder.text(&newest),
        "updated charts 2.1.0 to 3.0.0\nalso removed colors 1.3.0 from …/colors\n"
    );
    let nothing = app.update(&[], true).unwrap();
    assert_eq!(folder.text(&nothing), "nothing to change in app\n");

    let older = app.add(&format!("{charts}@3"), None).unwrap();
    assert_eq!(folder.text(&older), "nothing to change in app\n");
    let other = app.add(&format!("{colors}@1.2"), Some("paint")).unwrap();
    assert_eq!(
        folder.text(&other),
        "added paint 1.2.0 from …/colors\n\nModules to import: paint.colors, paint.deep.b\n"
    );
    let removed = app.remove(&["paint", "charts"]).unwrap();
    assert_eq!(
        folder.text(&removed),
        "removed charts 3.0.0\nremoved paint 1.2.0\n"
    );
    let text = fs::read_to_string(folder.join("app/mosaic.toml")).unwrap();
    assert_eq!(text, format!("{APP}\n[dependencies]\n"));
}

/// `charts` needs a newer version than the one that was asked for.
#[test]
fn what_is_used_can_be_newer() {
    let folder = folder();
    let app = folder.dependencies();
    app.add(&format!("{}@2", folder.url("charts")), None)
        .unwrap();
    let colors = app
        .add(&format!("{}@1.2", folder.url("colors")), None)
        .unwrap();
    assert_eq!(
        folder.text(&colors).lines().next().unwrap(),
        "added colors 1.2.0 from …/colors. 1.3.0 is used, because another package asks for it"
    );
    let first = &colors.json();
    let first = &first.at("changes").and_then(Json::as_arr).unwrap()[0];
    assert_eq!(first.at("version").and_then(Json::as_str), Some("1.2.0"));
    assert_eq!(first.at("used").and_then(Json::as_str), Some("1.3.0"));
}

#[test]
fn the_same_as_data() {
    let folder = folder();
    let app = folder.dependencies();
    let (charts, colors) = (folder.url("charts"), folder.url("colors"));
    let json = |changes: Changes| changes.json().to_string();
    assert_eq!(
        json(app.add(&format!("{charts}@2.0"), None).unwrap()),
        format!(
            "{{\"ok\":true,\"changes\":[{{\"name\":\"charts\",\"change\":\"added\",\"git\":\"{charts}\",\"version\":\"2.0.0\"}}],\
             \"others\":[{{\"name\":\"colors\",\"change\":\"added\",\"git\":\"{colors}\",\"version\":\"1.2.0\"}}],\
             \"modules\":[\"charts\",\"charts.deep.b\"],\"errors\":0,\"warnings\":0,\"diagnostics\":[]}}"
        )
    );
    assert_eq!(
        json(app.update(&[], false).unwrap()),
        format!(
            "{{\"ok\":true,\"changes\":[{{\"name\":\"charts\",\"change\":\"updated\",\"git\":\"{charts}\",\"version\":\"2.1.0\",\
             \"before\":{{\"git\":\"{charts}\",\"version\":\"2.0.0\"}},\"newer\":\"3.0.0\"}}],\
             \"others\":[{{\"name\":\"colors\",\"change\":\"updated\",\"git\":\"{colors}\",\"version\":\"1.3.0\",\
             \"before\":{{\"version\":\"1.2.0\"}}}}],\"errors\":0,\"warnings\":0,\"diagnostics\":[]}}"
        )
    );
}

#[test]
fn folders_and_other_sources() {
    let folder = folder();
    let app = folder.dependencies();
    let place = folder.join("charts");
    let place = place.to_string_lossy();
    let added = app.add(&place, None).unwrap();
    assert!(
        added
            .text(PLAIN)
            .starts_with("added charts from ../charts\n"),
        "{}",
        added.text(PLAIN)
    );
    // The name is taken, so it has to be removed first or named.
    let (exit, message) = failure(app.add(&folder.url("charts"), None));
    assert_eq!(exit, Exit::Usage);
    assert!(message.contains("needs another name"), "{message}");
    let removed = app.remove(&["charts"]).unwrap();
    assert_eq!(removed.text(PLAIN), "removed charts\n");
}

/// A name leads to a repository, and `mosaic.toml` has the address.
#[test]
fn names_from_the_list() {
    let folder = folder();
    let app = folder.dependencies();
    let added = app.add("charts@2", None).unwrap();
    let text = folder.text(&added);
    assert!(
        text.starts_with("added charts 2.1.0 from …/charts\n"),
        "{text}"
    );
    let manifest = fs::read_to_string(folder.join("app/mosaic.toml")).unwrap();
    assert!(manifest.contains(&folder.url("charts")), "{manifest}");

    let failure = app.add("chart", None).unwrap_err();
    assert_eq!(failure.exit, Exit::Usage);
    assert_eq!(failure.message, "there is no package `chart` in the list");
    assert_eq!(failure.hints[0], "There is `charts`.");
    let failure = app.add("charts@latest", None).unwrap_err();
    assert!(failure.message.contains("isn't a version"), "{failure:?}");

    let without = Dependencies {
        list: folder.join("nothing").to_string_lossy().into_owned(),
        ..app
    };
    let failure = without.add("charts", None).unwrap_err();
    assert_eq!(failure.exit, Exit::Failure);
}

#[test]
fn what_makes_no_sense() {
    let folder = folder();
    let app = folder.dependencies();
    let before = fs::read_to_string(folder.join("app/mosaic.toml")).unwrap();
    let nothing = folder.join("nothing").to_string_lossy().into_owned();
    for (place, name) in [
        ("button", None),
        (&*nothing, None),
        (&*format!("{}@9", folder.url("charts")), None),
        (&*folder.url("charts"), Some("no-name")),
        (&*folder.join("app").to_string_lossy(), None),
    ] {
        let (exit, message) = failure(app.add(place, name));
        assert_eq!(exit, Exit::Usage, "{message}");
    }
    assert_eq!(failure(app.remove(&["x"])).0, Exit::Usage);
    assert_eq!(failure(app.update(&["x"], false)).0, Exit::Usage);
    // This isn't the mistake of the person who asks.
    assert_eq!(
        failure(app.add(&folder.url("nothing"), None)).0,
        Exit::Failure
    );
    assert!(Dependencies::of(&folder.join("cache")).is_err());
    let after = fs::read_to_string(folder.join("app/mosaic.toml")).unwrap();
    assert_eq!(before, after);
}

/// Mistakes stop it, and are told like those of `mosaic check`.
#[test]
fn mistakes_change_nothing() {
    let folder = folder();
    let text = "name = \"app\"\nversion = \"one\"\n";
    folder.write("app/mosaic.toml", text);
    let changes = folder
        .dependencies()
        .add(&folder.url("charts"), None)
        .unwrap();
    let shown = changes.text(PLAIN);
    assert!(
        shown.starts_with("nothing changed, because of this:\n\nerror["),
        "{shown}"
    );
    assert!(shown.contains("mosaic.toml:2:11"), "{shown}");
    assert_eq!((changes.exit(), changes.is_done), (Exit::Problem, false));
    let json = changes.json();
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(false));
    assert_eq!(json.at("errors").and_then(Json::as_i64), Some(1));
    assert_eq!(folder.read("app/mosaic.toml"), text);
}
