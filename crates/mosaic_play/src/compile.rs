//! From the program to a page.

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_tools::View;

use crate::play::{Play, place, problems};

/// What a browser gets: the files that `mosaic build --target web` writes, each as a text.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    /// What is in the `<body>` before the script runs: the first screen.
    pub html: String,
    /// The style sheet.
    pub css: String,
    /// The script, an ES module.
    pub js: String,
    /// All three as one document that needs nothing else, for the `srcdoc` of a frame.
    pub page: String,
    /// Names of packages and addresses of files of others that the script imports.
    pub packages: Vec<String>,
}

/// Why there is no page, although nothing is wrong with the program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotYet {
    /// One sentence for people, starting lower-case, without a period.
    pub reason: String,
    /// What in the program can't be generated yet, each with its place.
    pub missing: Vec<(String, Span)>,
}

impl Play {
    /// Makes the page, readable for people with `dev`.
    pub fn compile(&self, dev: bool) -> Json {
        let report = self.workspace.report(View::default());
        if !report.is_ok() {
            return problems(&report);
        }
        match generate(self, dev) {
            Ok(page) => obj! {
                "ok" => true,
                "html" => page.html.as_str(),
                "css" => page.css.as_str(),
                "js" => page.js.as_str(),
                "page" => page.page.as_str(),
                "packages" => page.packages,
                "sizes" => obj! {
                    "html" => page.html.len(),
                    "css" => page.css.len(),
                    "js" => page.js.len(),
                },
            },
            Err(not_yet) => {
                let missing = not_yet.missing.iter().map(|(what, at)| {
                    let mut json = place(self.workspace.sources(), *at);
                    if let Json::Obj(fields) = &mut json {
                        fields.push(("what".into(), what.as_str().into()));
                    }
                    json
                });
                obj! {
                    "ok" => false,
                    "reason" => not_yet.reason.as_str(),
                    "missing" => Json::Arr(missing.collect()),
                }
            }
        }
    }
}

/// The door to the generator for the web, `mosaic_js`. It goes from the checked program over `mono` and `opt` to the texts.
fn generate(_: &Play, _: bool) -> Result<Page, NotYet> {
    Err(NotYet {
        reason: "programs can't run here yet, because the part of the compiler that makes web pages isn't finished".into(),
        missing: Vec::new(),
    })
}
