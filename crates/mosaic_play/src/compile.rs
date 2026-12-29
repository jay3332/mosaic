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

/// The page and its style sheet, each by itself. A release has a short one in the page, but whoever looks at them wants to read both.
#[cfg(feature = "web")]
fn apart(html: String, css: String) -> (String, String) {
    let inside = html.split_once("<style>").and_then(|(before, rest)| {
        let (css, after) = rest.split_once("</style>")?;
        Some((format!("{before}{SHEET}{after}"), css.to_owned()))
    });
    match inside {
        Some(apart) if css.is_empty() => apart,
        _ => (html, css),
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
    /// Makes the page, readable for people with `dev`. It shows the app or a component, or does what the function `run` does.
    ///
    /// If nothing is said and the program has no `app`, it runs its function `main`. Without that it shows the same component as `show`.
    pub fn compile(&self, dev: bool, run: Option<&str>, component: Option<&str>) -> Json {
        // More than what is wrong is needed here, so everything is checked at once.
        self.workspace.checked();
        let report = self.workspace.report(View::default());
        if !report.is_ok() {
            return problems(&report);
        }
        let sources = self.workspace.sources();
        match self.page(dev, run, component) {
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
    fn page(&self, _: bool, _: Option<&str>, _: Option<&str>) -> Result<Page, NoPage> {
        Err(NoPage::NotYet(
            "web pages are made by another part of the compiler, which isn't loaded",
            Vec::new(),
        ))
    }

    /// The way to the generator, which is the one that `mosaic build --target web` takes.
    #[cfg(feature = "web")]
    fn page(&self, dev: bool, run: Option<&str>, component: Option<&str>) -> Result<Page, NoPage> {
        use mosaic_base::Symbol;
        use mosaic_ir::mono::{MonoOptions, mono_with};
        use mosaic_ir::opt::{OptLevel, OptOptions, opt};
        use mosaic_js::{Entry, Options, generate};

        let mut program = self.workspace.checked().program.clone();
        program.tests.clear();
        let has_app = program.app.is_some();
        let mut keep = MonoOptions {
            target: Some(Symbol::new("web")),
            ..MonoOptions::app()
        };
        let run = match run {
            None if has_app || component.is_some() => None,
            _ => {
                let test = self.function(&program, run.unwrap_or("main"))?;
                if let (None, Some(name)) = (&test, run) {
                    let what = format!("the function `{name}`");
                    return Err(NoPage::NotYet(
                        "there is no such function",
                        vec![(what, Span::default())],
                    ));
                }
                test
            }
        };
        let run = run.map(|test| {
            let name = test.name.clone();
            // What a test calls stays, whatever nobody else calls goes.
            program.tests.push(test);
            keep.tests = true;
            name
        });
        if run.is_none() && (!has_app || component.is_some()) {
            program = self.around(program, component)?;
        }
        let program = mono_with(program, &keep).map_err(NoPage::Wrong)?;
        if let Some(at) = mosaic_ir::first_scene(&program) {
            let missing = vec![("a scene with things in space".to_owned(), at)];
            let reason = "programs for the web can't show things in space yet";
            return Err(NoPage::NotYet(reason, missing));
        }
        // Also for code that people read: without these passes, the generator takes more than a minute for some programs and makes a hundred times as many rules.
        let level = OptLevel::Release;
        let program = opt(
            program,
            &OptOptions {
                level,
                ..OptOptions::default()
            },
        );
        let entry = match (program.tests.first(), &run) {
            (Some(test), Some(name)) => Entry::Functions(vec![(test.func, name.clone())]),
            _ => Entry::App,
        };
        let options = if dev {
            Options::dev(entry)
        } else {
            Options::release(entry)
        };
        let output = generate(&program, None, &options).map_err(|missing| {
            let missing = missing
                .into_iter()
                .map(|missing| (missing.what, missing.at));
            let reason = "this program has something that web pages can't do yet";
            NoPage::NotYet(reason, missing.collect())
        })?;
        let text = |path| output.text(path).unwrap_or_default().to_owned();
        let (html, css) = apart(text("index.html"), text("app.css"));
        Ok(Page {
            html,
            css,
            js: text("app.js"),
            packages: output.packages.iter().map(ToString::to_string).collect(),
            run,
        })
    }

    /// The program with an app around one of its components, as whoever runs or builds it makes one.
    #[cfg(feature = "web")]
    fn around(
        &self,
        mut program: mosaic_ir::Program,
        component: Option<&str>,
    ) -> Result<mosaic_ir::Program, NoPage> {
        use crate::components::{NOTHING, called};

        let all = self.components();
        let component = match component {
            Some(name) => called(&all, name).ok_or_else(|| {
                let what = format!("the component `{name}`");
                NoPage::NotYet("there is no such component", vec![(what, Span::default())])
            })?,
            None => all
                .last()
                .ok_or_else(|| NoPage::NotYet(NOTHING, Vec::new()))?,
        };
        // It looks for the only one that others can use, or one with the name `App`.
        program.app = None;
        for comp in &mut program.comps.raw {
            comp.exported = comp.path == component.path.as_str();
            if !comp.exported && comp.name == "App" {
                comp.name = "another App".into();
            }
        }
        let mut checked = mosaic_check::Checked {
            program,
            ..Default::default()
        };
        // Checking alone finds nothing wrong with it, so it isn't an error here.
        mosaic_check::start(self.workspace.project(), &mut checked).map_err(|why| {
            let what = vec![(why.message.clone(), why.span)];
            NoPage::NotYet("an `app` has to say what is shown", what)
        })?;
        Ok(checked.program)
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
