//! Making the files of a list of packages, which any server can give out: see [`mosaic_package::publish`].

use std::path::Path;
use std::time::SystemTime;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_package::publish::{Job, Published, check, day_of};
use mosaic_package::{Version, default_cache};

use crate::answer::{Answer, Exit, Failure};
use crate::style::{Style, printable};

/// Brings the files in a folder up to date with a list. `others`: also visit repositories that aren't at an `https://` address. `mosaic`
/// is the path of the command, which checks each new version in a process of its own.
///
/// # Errors
/// When the list or the files can't be read, or nothing can be written.
pub fn publish_list(
    list: &Path,
    files: &Path,
    others: bool,
    mosaic: &Path,
) -> Result<Published, Failure> {
    let cache = default_cache();
    if cache.as_os_str().is_empty() {
        let failure = Failure::tool("there is no place for what is fetched");
        return Err(failure.hint("`MOSAIC_CACHE` can name one."));
    }
    let job = Job {
        list,
        files,
        cache: &cache,
        day: &day_of(SystemTime::now()),
        others,
        check: &|package, version| check(mosaic, &cache, package, version),
    };
    job.run().map_err(|why| Failure::tool(why.to_string()))
}

impl Answer for Published {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for (file, why) in &self.mistakes {
            let error = style.error("error:");
            out += &format!("{error} {}: {}\n", printable(file), printable(why));
        }
        for (kind, all) in [("added", &self.added), ("withdrawn", &self.withdrawn)] {
            for (name, version) in all {
                out += &format!("{} {} {version}\n", style.good(kind), style.bold(name));
            }
        }
        for (name, version, why) in &self.told {
            let version = version.map_or(String::new(), |version| format!(" {version}"));
            out += &format!("{}{version}: {}\n", style.bold(name), printable(why));
        }
        out += &match self.number {
            Some(number) => format!("the files have the state {number}\n"),
            None => "nothing is new\n".to_owned(),
        };
        out
    }

    fn json(&self) -> Json {
        let versions = |all: &[(String, Version)]| {
            let all = all.iter();
            let all = all.map(
                |(name, version)| obj! { "name" => name.as_str(), "version" => version.to_string() },
            );
            Json::Arr(all.collect())
        };
        let told = self.told.iter().map(|(name, version, why)| {
            obj! {
                "name" => name.as_str(),
                "version" => version.map(|version| version.to_string()),
                "message" => why.as_str(),
            }
        });
        let mistakes = self.mistakes.iter();
        let mistakes =
            mistakes.map(|(file, why)| obj! { "file" => file.as_str(), "message" => why.as_str() });
        obj! {
            "ok" => self.exit() == Exit::Fine,
            "number" => self.number,
            "added" => versions(&self.added),
            "withdrawn" => versions(&self.withdrawn),
            "told" => Json::Arr(told.collect()),
            "mistakes" => Json::Arr(mistakes.collect()),
        }
    }

    /// What is wrong with a single version is for its author, and no reason for whoever runs this to look.
    fn exit(&self) -> Exit {
        if self.mistakes.is_empty() {
            Exit::Fine
        } else {
            Exit::Problem
        }
    }
}
