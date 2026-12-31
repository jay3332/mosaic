//! Finding packages that others have made, in the list of [`mosaic_package::List`].

use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::package::Loader;
use mosaic_package::{Listed, Problem, Store, default_list};

use crate::answer::{Answer, Exit, Failure};
use crate::style::{Style, printable, table};

/// What somebody has found.
#[derive(Clone, Debug)]
pub struct Found {
    /// What they looked for. Nothing for all packages.
    pub words: Vec<String>,
    /// The best ones first.
    pub packages: Vec<Listed>,
    /// A name that is nearly what they looked for, if there is nothing.
    pub closest: Option<String>,
    /// What is wrong in the files of the list: the name of each, and a sentence without a point. Only for a list that is a folder: about
    /// another one, nobody who searches can do anything.
    pub mistakes: Vec<(String, String)>,
}

/// Why the list can't be read.
pub(crate) fn unreadable(list: &str, why: &Problem) -> Failure {
    Failure::tool(format!(
        "the list of packages at `{}` can't be read: {why}",
        printable(list)
    ))
}

impl Found {
    /// Searches the list that `MOSAIC_PACKAGES` names, or the one that everybody has.
    ///
    /// # Errors
    /// When the list can't be read.
    pub fn of(words: &[String]) -> Result<Self, Failure> {
        Self::within(words, &default_list(), Loader::default())
    }

    /// Searches another list.
    ///
    /// # Errors
    /// When the list can't be read.
    pub fn within(words: &[String], list: &str, loader: Loader) -> Result<Self, Failure> {
        let store = Store {
            cache: loader.cache,
            offline: loader.offline,
            files: None,
        };
        let all = store.list(list).map_err(|why| unreadable(list, &why))?;
        let packages: Vec<Listed> = all.search(words).into_iter().cloned().collect();
        let closest = match words {
            [word] if packages.is_empty() => all.closest(word).map(str::to_owned),
            _ => None,
        };
        Ok(Self {
            words: words.to_vec(),
            packages,
            closest,
            mistakes: if Path::new(list).is_dir() {
                all.mistakes
            } else {
                Vec::new()
            },
        })
    }
}

/// `github.com/ana/charts`, which `mosaic add` takes, too.
fn short(git: &str) -> &str {
    git.strip_prefix("https://").unwrap_or(git)
}

impl Answer for Found {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for (file, why) in &self.mistakes {
            out += &format!(
                "{} {}: {}\n",
                style.error("error:"),
                printable(file),
                printable(why)
            );
        }
        let rows: Vec<(String, String)> = self
            .packages
            .iter()
            .map(|package| {
                let about = printable(&package.about).into_owned();
                let from = printable(short(&package.git)).into_owned();
                let from = match package.version {
                    Some(version) => format!("{version}, {from}"),
                    None => from,
                };
                (package.name.clone(), format!("{about} ({from})"))
            })
            .collect();
        out += &table(&rows, style, 0);
        if let Some(first) = self.packages.first() {
            let command = style.name(&format!("mosaic add {}", first.name));
            return out + &format!("\n{command} adds the first one.\n");
        }
        if self.words.is_empty() {
            return out + "the list has no packages\n";
        }
        out += &format!(
            "no package has to do with `{}`\n",
            printable(&self.words.join(" "))
        );
        if let Some(closest) = &self.closest {
            out += &format!("There is {}.\n", style.name(closest));
        }
        out
    }

    fn json(&self) -> Json {
        let packages = self.packages.iter().map(|package| {
            let words = package.words.iter().map(|word| word.as_str().into());
            let mut found = obj! {
                "name" => package.name.as_str(),
                "about" => package.about.as_str(),
                "git" => package.git.as_str(),
                "words" => Json::Arr(words.collect()),
            };
            if let Json::Obj(fields) = &mut found {
                if let Some(license) = &package.license {
                    fields.push(("license".into(), license.as_str().into()));
                }
                if let Some(version) = package.version {
                    fields.push(("version".into(), version.to_string().into()));
                }
            }
            found
        });
        let mistakes = self.mistakes.iter();
        let mistakes =
            mistakes.map(|(file, why)| obj! { "file" => file.as_str(), "message" => why.as_str() });
        let mut fields = vec![
            ("ok".to_owned(), (self.exit() == Exit::Fine).into()),
            ("packages".to_owned(), Json::Arr(packages.collect())),
        ];
        if let Some(closest) = &self.closest {
            fields.push(("closest".into(), closest.as_str().into()));
        }
        if !self.mistakes.is_empty() {
            fields.push(("mistakes".into(), Json::Arr(mistakes.collect())));
        }
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        if self.mistakes.is_empty() {
            Exit::Fine
        } else {
            Exit::Problem
        }
    }
}
