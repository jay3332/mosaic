//! From the program to a page.

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Span, obj};
use mosaic_tools::{Report, View};

use crate::play::{Play, place, problems};

/// What a browser gets.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    /// The file `index.html`. It asks for the other two as `app.css` and `app.js`. Empty if a function runs, which needs no page.
    pub html: String,
    /// The style sheet.
    pub css: String,
    /// The script, an ES module.
    pub js: String,
    /// Names of packages and addresses of files that the script imports.
    pub packages: Vec<String>,
    /// The function that the script exports and the document calls, if it isn't an app that starts by itself.
    pub run: Option<String>,
}

/// How `index.html` asks for the style sheet.
const SHEET: &str = "<link rel=stylesheet href=app.css>";
/// How `index.html` asks for the script.
const SCRIPT: &str = "<script type=module src=app.js></script>";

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
        let js = match &self.run {
            None => self.js.clone(),
            // A script in a document exports nothing, so it becomes a module of its own.
            Some(name) => format!(
                "const code = {};\nconst {{ {name}: run }} = await import('data:text/javascript;charset=utf-8,' + encodeURIComponent(code));\nrun();\n",
                Json::from(self.js.as_str())
            ),
        };
        let js = js
            .replace("</script", "<\\/script")
            .replace("<!--", "<\\!--");
        let (style, script) = (
            format!("<style>{css}</style>"),
            format!("<script type=\"module\">{js}</script>"),
        );
        if self.html.is_empty() {
            return format!(
                "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
                 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
                 {style}\n</head>\n<body>{script}</body>\n</html>\n"
            );
        }
        // A document by itself has no address, so its paths can't begin with one, and the program has to be told that it begins at `/`.
        let html = match self.html.split_once("<title>") {
            Some((start, rest)) if start.contains("<base ") => {
                let before = start.split("<base ").next().unwrap_or_default();
                format!("{before}<script>history.replaceState(['/'], '')</script><title>{rest}")
            }
            _ => self.html.clone(),
        };
        // Both stand in the head, before all texts of the program.
        let html = html.replacen(SHEET, &style, 1);
        html.replacen(SCRIPT, &script, 1)
    }

    fn json(&self) -> Json {
        obj! {
            "ok" => true,
            "html" => self.html.as_str(),
            "css" => self.css.as_str(),
            "js" => self.js.as_str(),
            "page" => self.document(),
            "packages" => self.packages.clone(),
            "run" => self.run.clone(),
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
    /// Makes the page, readable for people with `dev`. It shows the app, or does what the function `run` does.
    ///
    /// A program without an `app` runs its function `main`, if it has one and nothing else is said.
    pub fn compile(&self, dev: bool, run: Option<&str>) -> Json {
        // More than what is wrong is needed here, so everything is checked at once.
        self.workspace.checked();
        let report = self.workspace.report(View::default());
        if !report.is_ok() {
            return problems(&report);
        }
        let sources = self.workspace.sources();
        match self.page(dev, run) {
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
    fn page(&self, _: bool, _: Option<&str>) -> Result<Page, NoPage> {
        Err(NoPage::NotYet(
            "programs can't run here yet, because the part of the compiler that makes web pages isn't finished",
            Vec::new(),
        ))
    }

    /// The way to the generator, which is the one that `mosaic build --target web` takes.
    #[cfg(feature = "web")]
    fn page(&self, dev: bool, run: Option<&str>) -> Result<Page, NoPage> {
        use mosaic_ir::mono::{MonoOptions, mono_with};
        use mosaic_ir::opt::{OptLevel, OptOptions, opt};
        use mosaic_js::{Entry, Options, generate};

        let mut program = self.workspace.checked().program.clone();
        let is_asked = run.is_some();
        let run = run.or(program.app.is_none().then_some("main"));
        let mut keep = MonoOptions::app();
        program.tests.clear();
        if let Some(name) = run {
            match self.function(&program, name)? {
                Some(test) => {
                    // What a test calls stays, whatever nobody else calls goes.
                    program.tests.push(test);
                    keep.tests = true;
                }
                None if is_asked => {
                    let what = format!("the function `{name}`");
                    return Err(NoPage::NotYet(
                        "there is no such function",
                        vec![(what, Span::default())],
                    ));
                }
                None => {}
            }
        }
        let program = mono_with(program, &keep).map_err(NoPage::Wrong)?;
        let entry = match (program.tests.first(), run) {
            (Some(test), Some(name)) => Entry::Functions(vec![(test.func, name.to_owned())]),
            _ => Entry::App,
        };
        let run = run.filter(|_| entry != Entry::App).map(str::to_owned);
        let (level, options) = if dev {
            (OptLevel::Dev, Options::dev(entry))
        } else {
            (OptLevel::Release, Options::release(entry))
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
            html: text("index.html"),
            css: text("app.css"),
            js: text("app.js"),
            packages: output.packages.iter().map(ToString::to_string).collect(),
            run,
        })
    }

    /// A function of the program that can be called from outside, as something that is kept. `None` if there is none with
    /// this name.
    #[cfg(feature = "web")]
    fn function(
        &self,
        program: &mosaic_ir::Program,
        name: &str,
    ) -> Result<Option<mosaic_ir::Test>, NoPage> {
        let own: Vec<_> = self.workspace.files().collect();
        let mut funcs = program.funcs.iter_enumerated();
        let Some((func, info)) = funcs.find(|(_, f)| {
            f.name.as_str() == name && f.owner.is_none() && own.contains(&f.span.file)
        }) else {
            return Ok(None);
        };
        let gives_nothing = *program.types.get(info.ret) == mosaic_ir::Ty::Void;
        let reason = if info.params > 0 || !info.generics.is_empty() {
            "only functions without parameters can run here"
        } else if info.is_async || !info.needs.is_empty() {
            "functions that are `async` or have `needs` can't run here yet"
        } else if !gives_nothing {
            "only functions that give nothing can run here: let it `print` what it has found"
        } else {
            return Ok(Some(mosaic_ir::Test {
                name: name.to_owned(),
                func,
                services: Vec::new(),
                contexts: Vec::new(),
                span: info.span,
            }));
        };
        Err(NoPage::NotYet(
            reason,
            vec![(format!("the function `{name}`"), info.span)],
        ))
    }
}
