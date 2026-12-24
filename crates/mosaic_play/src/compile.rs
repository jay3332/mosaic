//! From the program to a page.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Span, obj};
use mosaic_tools::{Report, View};

use crate::play::{Play, place, problems};

/// What a browser gets.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    /// What is in the `<body>` before the script runs: the first screen.
    pub html: String,
    /// The style sheet.
    pub css: String,
    /// The script, an ES module.
    pub js: String,
    /// Names of packages and addresses of files that the script imports.
    pub packages: Vec<String>,
}

impl Page {
    /// All of it as one document that needs nothing else, for the `srcdoc` of a frame.
    ///
    /// ```
    /// let page = mosaic_play::Page { js: "log('</script>')".into(), ..Default::default() };
    /// assert!(page.document().contains(r"log('<\/script>')"));
    /// ```
    pub fn document(&self) -> String {
        // What would end the element comes only in texts, where a backslash before these characters says nothing.
        let css = self.css.replace("</", "<\\/");
        let js = self
            .js
            .replace("</script", "<\\/script")
            .replace("<!--", "<\\!--");
        format!(
            "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <style>{css}</style>\n</head>\n<body>{}<script type=\"module\">{js}</script></body>\n</html>\n",
            self.html
        )
    }

    fn json(&self) -> Json {
        obj! {
            "ok" => true,
            "html" => self.html.as_str(),
            "css" => self.css.as_str(),
            "js" => self.js.as_str(),
            "page" => self.document(),
            "packages" => self.packages.clone(),
            "sizes" => obj! {
                "html" => self.html.len(),
                "css" => self.css.len(),
                "js" => self.js.len(),
            },
        }
    }
}

/// Why there is no page, although checking has found no errors.
#[cfg_attr(not(feature = "web"), allow(dead_code))]
enum NoPage {
    /// An error that only shows when copies are made for types.
    Wrong(Box<Diagnostic>),
    /// One sentence for people, starting lower-case, without a period, and what in the program is meant.
    NotYet(&'static str, Vec<(String, Span)>),
}

impl Play {
    /// Makes the page, readable for people with `dev`.
    pub fn compile(&self, dev: bool) -> Json {
        // More than what is wrong is needed here, so everything is checked at once.
        self.workspace.checked();
        let report = self.workspace.report(View::default());
        if !report.is_ok() {
            return problems(&report);
        }
        let sources = self.workspace.sources();
        match self.page(dev) {
            Ok(page) => page.json(),
            Err(NoPage::Wrong(error)) => {
                let can_edit = |file| self.workspace.can_edit(file);
                problems(&Report::new(
                    sources,
                    "",
                    [&*error],
                    &can_edit,
                    View::default(),
                ))
            }
            Err(NoPage::NotYet(reason, missing)) => {
                let missing = missing.iter().map(|(what, at)| {
                    // What is about the whole program has no place.
                    let is_somewhere = *at != Span::default();
                    let mut json = if is_somewhere {
                        place(sources, *at)
                    } else {
                        obj! {}
                    };
                    if let Json::Obj(fields) = &mut json {
                        fields.insert(0, ("what".into(), what.as_str().into()));
                    }
                    json
                });
                obj! { "ok" => false, "reason" => reason, "missing" => Json::Arr(missing.collect()) }
            }
        }
    }

    #[cfg(not(feature = "web"))]
    fn page(&self, _: bool) -> Result<Page, NoPage> {
        Err(NoPage::NotYet(
            "programs can't run here yet, because the part of the compiler that makes web pages isn't finished",
            Vec::new(),
        ))
    }

    /// The way to the generator, which is the one that `mosaic build --target web` takes.
    #[cfg(feature = "web")]
    fn page(&self, dev: bool) -> Result<Page, NoPage> {
        use mosaic_ir::mono::{MonoOptions, mono_with};
        use mosaic_ir::opt::{OptLevel, OptOptions, opt};
        use mosaic_js::{Entry, Options, generate};

        let program = self.workspace.checked().program.clone();
        let program = mono_with(program, &MonoOptions::app()).map_err(NoPage::Wrong)?;
        let (level, options) = if dev {
            (OptLevel::Dev, Options::dev(Entry::App))
        } else {
            (OptLevel::Release, Options::release(Entry::App))
        };
        let program = opt(
            program,
            &OptOptions {
                level,
                ..OptOptions::default()
            },
        );
        let output = generate(&program, None, &options).map_err(|missing| {
            let missing = missing
                .into_iter()
                .map(|missing| (missing.what, missing.at));
            let reason = "this program has something that can't run here yet";
            NoPage::NotYet(reason, missing.collect())
        })?;
        let text = |path| output.text(path).unwrap_or_default().to_owned();
        Ok(Page {
            // The generator doesn't make them yet.
            html: String::new(),
            css: text("app.css"),
            js: text("app.js"),
            packages: output.packages.iter().map(ToString::to_string).collect(),
        })
    }
}
