//! The program around the components: its themes, constants, windows and routes, and `main`.

use std::fmt::Write;

use mosaic_base::Idx;
use mosaic_ir::locale::Directions;
use mosaic_ir::outside::{has_messages_with_places, shows_films};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    App, CompId, CompKind, Const, Expr, ExprKind, Fidelity, FuncId, Laid, Optimize, Program,
    ServiceId, ThemeId, TokenId, Ty,
};

use super::Views;
use super::plan::Plan;
use super::text::Text;
use crate::code::quoted;
use crate::context::{Cx, Renderer};
use crate::exports::Exports;
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::target::System;
use crate::testing::Tests;

/// What a program is written for.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    /// Opens windows: those of the `app`, or one with a component when there is none.
    pub is_app: bool,
    /// The component of the only window, instead of those of the `app`.
    pub main: Option<CompId>,
    /// Functions that are called from outside.
    pub funcs: Vec<FuncId>,
    /// Runs these tests instead of opening windows.
    pub tests: Option<Tests>,
    /// Other programs use these, and nothing opens windows by itself.
    pub exports: Option<Exports>,
}

impl Roots {
    /// A program that opens windows.
    pub fn app_of(program: &Program) -> Self {
        Self {
            is_app: true,
            main: program
                .app
                .is_none()
                .then(|| main_component(program))
                .flatten(),
            funcs: Vec::new(),
            tests: None,
            exports: None,
        }
    }

    /// A program that runs its tests: what [`crate::testing::prepare`] gave.
    pub fn tests_of(tests: Tests) -> Self {
        let funcs = tests
            .all
            .iter()
            .flat_map(|test| [Some(test.func), test.around]);
        Self {
            is_app: true,
            main: None,
            funcs: funcs.flatten().collect(),
            tests: Some(tests),
            exports: None,
        }
    }

    /// A library for other programs.
    pub fn library_of(exports: Exports) -> Self {
        Self {
            is_app: true,
            main: None,
            funcs: exports.funcs.clone(),
            tests: None,
            exports: Some(exports),
        }
    }

    /// The `app`, if this is for it.
    pub(super) fn app<'p>(&self, program: &'p Program) -> Option<&'p App> {
        program.app.as_ref().filter(|_| self.is_app)
    }

    /// The components of windows, each with its place in the `app`.
    fn windows(&self, program: &Program) -> Vec<(CompId, Option<usize>)> {
        if !self.is_app || self.exports.is_some() {
            return Vec::new();
        }
        if let Some(comp) = self.main {
            return vec![(comp, None)];
        }
        let windows = program.app.iter().flat_map(|app| &app.windows).enumerate();
        let all: Vec<_> = windows.map(|(i, window)| (window.comp, Some(i))).collect();
        if !all.is_empty() {
            return all;
        }
        // An app without windows has one that shows its current route.
        let mut comps = program.comps.iter_enumerated();
        let router =
            comps.find(|(_, comp)| comp.name.as_str().rsplit('.').next() == Some("Router"));
        router.into_iter().map(|(comp, _)| (comp, None)).collect()
    }

    pub(super) fn comps(&self, program: &Program) -> impl Iterator<Item = CompId> {
        let exported = self
            .exports
            .iter()
            .flat_map(|exports| exports.comps.clone());
        let windows = self.windows(program).into_iter().map(|(comp, _)| comp);
        windows.chain(exported.collect::<Vec<_>>())
    }

    /// Services in which the library calls something by itself, when the program uses them.
    pub(super) fn services(&self, _: &Program) -> Vec<ServiceId> {
        Vec::new()
    }
}

/// What a program without an `app` shows: the component called `App`, or the last one.
pub(super) fn main_component(program: &Program) -> Option<CompId> {
    let is_view = |comp: &mosaic_ir::Component| matches!(comp.kind, CompKind::View);
    let named = (program.comps.iter_enumerated())
        .find(|(_, comp)| comp.name.as_str() == "App" && is_view(comp));
    let last = || (program.comps.iter_enumerated().rev()).find(|(_, comp)| is_view(comp));
    named.or_else(last).map(|(id, _)| id)
}

const ENTER: &str = "motion.enter";
const EXIT: &str = "motion.exit";
const SETTLE: &str = "motion.settle";
const SURFACE: &str = "color.surface";
const COLOR: &str = "color.text";
const FONT: &str = "font.body";
const FOCUS: &str = "color.focus";

const ALL: [&str; 7] = [ENTER, EXIT, SETTLE, SURFACE, COLOR, FONT, FOCUS];

/// The tokens that the library uses by itself.
pub(super) fn tokens(program: &Program) -> Vec<(TokenId, bool)> {
    (program.tokens.iter_enumerated())
        .filter(|(_, token)| ALL.contains(&token.name.as_str()))
        .map(|(id, _)| (id, false))
        .collect()
}

/// The themes that the program can show.
fn used_themes(program: &Program, app: Option<&App>) -> Vec<bool> {
    struct Find<'p>(&'p Program, Vec<bool>);
    impl Visitor for Find<'_> {
        fn theme_id(&mut self, id: &ThemeId) {
            self.1[id.index()] = true;
        }
        fn expr(&mut self, e: &Expr) {
            if let (ExprKind::Const(Const::Int(n)), Ty::Opaque(of)) =
                (&e.kind, self.0.types.get(e.ty))
                && self.0.opaques[*of].name.as_str().rsplit('.').next() == Some("Theme")
                && let Some(is_used) = self.1.get_mut(*n as usize)
            {
                *is_used = true;
            }
            read::walk_expr(self, e);
        }
    }
    let mut find = Find(program, vec![false; program.themes.len()]);
    read::walk_program(&mut find, program);
    for laid in laid(program) {
        find.1[laid.gives.index()] = true;
    }
    if let Some(app) = app {
        for theme in program
            .themes
            .indices()
            .filter(|id| find.1[id.index()])
            .collect::<Vec<_>>()
        {
            app.in_each_size(theme)
                .for_each(|theme| find.1[theme.index()] = true);
        }
    }
    if app.is_none() {
        base_themes(program)
            .into_iter()
            .for_each(|theme| find.1[theme] = true);
    }
    find.1
}

/// What themes make of each other. Compiled programs have no forms that are made while they run.
fn laid(program: &Program) -> impl Iterator<Item = &Laid> {
    let laid = program.laid.iter();
    laid.filter(|laid| laid.around.1.is_none() && laid.theme.1.is_none())
}

/// How many themes there are for one size of text and one contrast, or 0 if there are none for others.
fn set_of(app: Option<&App>) -> u32 {
    let sizes = app.map_or(0, |app| app.size_themes);
    if sizes > 0 {
        return sizes;
    }
    app.and_then(|app| app.contrast_themes).unwrap_or(0)
}

/// The themes of a program without an `app`, for windows and for terminals.
fn base_themes(program: &Program) -> [usize; 2] {
    [program.usual.light, program.usual.terminal].map(|id| id.0 as usize)
}

impl<'c, 'p> Views<'c, 'p> {
    /// Calls the function that makes an instance for somebody who isn't a component.
    fn new_alone<'v>(
        &'v self,
        t: &mut Text<'v, 'c, 'p>,
        plan: &'v Plan<'p>,
        parent: &str,
    ) -> String {
        t.need(Item::Frame(plan.id, 0));
        t.need(Item::Inst(plan.id));
        let mut args = vec!["NULL".to_owned(), "0".into(), parent.to_owned(), "0".into()];
        let others = usize::from(!plan.events.is_empty()) + usize::from(plan.is_dressed);
        if others > 0 {
            // One more is what these get.
            args.extend(std::iter::repeat_n("NULL".to_owned(), others + 1));
        }
        args.extend(plan.arguments(self, t, |_| None));
        format!("{}({})", plan.new, args.join(", "))
    }

    /// Everything of the program that isn't in a component or function.
    pub(super) fn define_app(&self, out: &mut Pieces) {
        let program = self.cx.program;
        let app = self.roots.app(program);
        let has_tests = self.define_tests(out).is_some();
        let windows = self.define_windows(out);
        self.define_themes(out, app);
        out.push(crate::file::FILES);
        let mut text = String::new();
        let main = (self.roots.windows(program).first()).map(|(comp, _)| &program.comps[*comp]);
        let main = main.map_or("app", |comp| comp.name.as_str()).to_owned();
        let name = app.map_or(main.as_str(), |app| app.name.as_str());
        let title = app.map_or(name, |app| app.title.as_str());
        let id = app.map_or(name, |app| app.id.as_str());
        let version = app.map_or("", |app| app.version.as_str());
        let base = base_themes(program);
        let themes = app.map_or([base[0], base[0], base[1], base[1]], |app| {
            [
                app.theme,
                app.dark_theme,
                app.terminal_theme,
                app.terminal_dark_theme,
            ]
            .map(Idx::index)
        });
        let fidelity = match app.map(|app| app.fidelity).unwrap_or_default() {
            Fidelity::Native => 0,
            Fidelity::Balanced => 1,
            Fidelity::Exact => 2,
        };
        let optimize = match self.cx.options.optimize {
            Optimize::Balanced => 0,
            Optimize::Speed => 1,
            Optimize::Size => 2,
            Optimize::Memory => 3,
        };
        let renderer = match self.cx.options.renderer {
            Renderer::Auto | Renderer::Gpu => 0,
            Renderer::Software => 1,
        };
        let numbers = [
            ("constant_count", self.sheet.constants.len().to_string()),
            ("theme_count", program.themes.len().to_string()),
            ("token_count", self.sheet.tokens.len().to_string()),
            ("window_count", windows.to_string()),
            ("light_theme", themes[0].to_string()),
            ("dark_theme", themes[1].to_string()),
            ("terminal_theme", themes[2].to_string()),
            ("terminal_dark_theme", themes[3].to_string()),
            ("fidelity", fidelity.to_string()),
            ("optimize", optimize.to_string()),
            ("renderer", renderer.to_string()),
            ("enter_motion", self.sheet.number_of(program, ENTER)),
            ("exit_motion", self.sheet.number_of(program, EXIT)),
            ("surface_token", self.sheet.number_of(program, SURFACE)),
            ("settle_token", self.sheet.number_of(program, SETTLE)),
            ("color_token", self.sheet.number_of(program, COLOR)),
            ("font_token", self.sheet.number_of(program, FONT)),
            ("focus_token", self.sheet.number_of(program, FOCUS)),
            ("size_themes", set_of(app).to_string()),
            (
                "contrast_themes",
                app.and_then(|app| app.contrast_themes)
                    .unwrap_or(0)
                    .to_string(),
            ),
        ];
        let numbers: Vec<String> = (numbers.iter())
            .filter(|(_, value)| value != "0")
            .map(|(name, value)| format!(".{name} = {value}"))
            .collect();
        let mut calls = self.define_library_calls(out) + &self.define_direction(out);
        if shows_films(program) {
            calls.push_str(", .films = mos_tape_films");
        }
        let laid: Vec<String> = laid(program)
            .map(|laid| {
                let numbers = [laid.around.0, laid.theme.0, laid.gives].map(|id| id.0);
                format!("{{{}, {}, {}}}", numbers[0], numbers[1], numbers[2])
            })
            .collect();
        if !laid.is_empty() {
            let count = laid.len();
            let laid = super::style::wrapped(&laid);
            out.push(&format!("static const mos_laid laid[] = {{{laid}}};\n"));
            _ = write!(calls, ", .laid = laid, .laid_count = {count}");
        }
        if let Some(app) = app {
            if !app.schemes.is_empty() {
                let schemes: String = (app.schemes.iter())
                    .map(|scheme| format!("{}, ", quoted(scheme)))
                    .collect();
                _ = write!(
                    calls,
                    ",\n  .schemes = (const char *const[]){{{schemes}NULL}}"
                );
            }
            if app.is_once() {
                calls.push_str(", .once = true");
            }
        }
        let or_null = |is_there: bool, name: &'static str| if is_there { name } else { "NULL" };
        let constants = or_null(
            !self.sheet.constants.is_empty(),
            "(const void *const *)constants",
        );
        let themes = or_null(!program.themes.is_empty(), "themes");
        let is_command = app.is_some_and(|app| app.is_command);
        let main = if has_tests {
            "mos_test_main(&app, &all_tests"
        } else if is_command {
            "mos_main_line(&app"
        } else {
            "mos_main(&app"
        };
        let windows = or_null(windows > 0, "windows");
        _ = write!(
            text,
            "static const mos_app app = {{
  .interface = MOS_INTERFACE, .id = {}, .name = {}, .title = {}, .version = {},
  .files = source_files, .constants = {constants}, .themes = {themes}, .windows = {windows},
  {}{calls}
}};
",
            quoted(id),
            quoted(name),
            quoted(title),
            quoted(version),
            super::style::wrapped(&numbers),
        );
        out.push(&text);
        match &self.roots.exports {
            Some(exports) => self.define_exports(out, exports),
            // The program of a board has a `main` of its own, and tells the size of its display.
            None if self.cx.options.target.system == System::Device => out.push(
                "void mcu_run(int width, int height);\n\
                 void mcu_run(int width, int height) { mos_main(&app, width, (char **)(intptr_t)height); }\n",
            ),
            None => {
                let has_places = !has_tests && !is_command && has_messages_with_places(program);
                let listen = if has_places {
                    "mos_notifications_listen(); "
                } else {
                    ""
                };
                out.push(&format!(
                    "int main(int argc, char **argv) {{ {listen}return {main}, argc, argv); }}\n"
                ));
            }
        }
    }

    /// Functions for what the library calls in services by itself.
    fn define_library_calls(&self, out: &mut Pieces) -> String {
        let program = self.cx.program;
        let mut text = String::new();
        for (service, method, field, params, args) in [
            (
                "router",
                "push",
                "push",
                "mos_frame *window, mos_str path",
                ["path"].as_slice(),
            ),
            (
                "router",
                "step_back",
                "step_back",
                "mos_frame *window, bool only_asks",
                &["only_asks"],
            ),
            (
                "arrivals",
                "arrive",
                "arrive",
                "mos_frame *window, mos_str path",
                &["path"],
            ),
            (
                "arrivals",
                "arrive_files",
                "arrive_files",
                "mos_frame *window, mos_list *paths",
                &["paths"],
            ),
            ("time_zone", "travelled", "travelled", "void", &[]),
        ] {
            let found = program.services.iter_enumerated().find(|(id, s)| {
                s.is_library
                    && s.name.as_str().rsplit('.').next() == Some(service)
                    && !self.implementations[*id].is_empty()
            });
            let Some((id, of)) = found else { continue };
            let at = of
                .methods
                .iter()
                .position(|m| program.funcs[*m].name.as_str().rsplit('.').next() == Some(method));
            let Some(at) = at else { continue };
            let mut needs = Needs::default();
            // Each window of a test can have its own.
            let place = if params.contains("window") {
                "window, 0"
            } else {
                "NULL, 0"
            };
            let Some(pointer) = self.found(&mut needs, id, place) else {
                continue;
            };
            let Some(call) = self.call_whole(&mut needs, id, at as u32, &pointer, args) else {
                continue;
            };
            out.need_all(self.cx, &needs);
            let name = self.global(format!("{service}_{method}_called"));
            // The one that tells something.
            let (ret, give) = match method {
                "step_back" => ("bool", "return "),
                _ => ("void", ""),
            };
            out.push(&format!(
                "static {ret} {name}({params}) {{ {give}{call}; }}\n"
            ));
            _ = write!(text, ", .{field} = {name}");
        }
        text
    }

    /// Says which way windows run, if one of the languages of the program is written from right to left.
    fn define_direction(&self, out: &mut Pieces) -> String {
        let answer = match self.cx.program.directions() {
            Directions::LeftToRight => return String::new(),
            Directions::RightToLeft => "  return true;\n".to_owned(),
            Directions::Both => {
                let languages = self.cx.languages_for("locale_right_to_left");
                let mut needs = Needs::default();
                needs.add(Item::Languages);
                out.need_all(self.cx, &needs);
                format!(
                    "  mos_str tag = mos_locale_here({languages});\n  bool is_so = mos_locale_right_to_left(tag, {languages});\n  \
                     mos_str_drop(tag);\n  return is_so;\n"
                )
            }
        };
        let name = self.global("runs_right_to_left".into());
        out.push(&format!("static bool {name}(void) {{\n{answer}}}\n"));
        format!(", .right_to_left = {name}")
    }

    /// The windows, and the functions that open them. How many there are.
    fn define_windows(&self, out: &mut Pieces) -> usize {
        let program = self.cx.program;
        let mut entries = Vec::new();
        for (comp, at) in self.roots.windows(program) {
            let Some(plan) = self.plan_of(comp) else {
                continue;
            };
            let mut t = Text::new(self);
            let call = self.new_alone(&mut t, plan, "root");
            let name = self.global(format!("{}_open", plan.name));
            let start = std::mem::take(&mut t.out);
            let mut text = format!(
                "static mos_frame *{name}(mos_node root) {{\n{start}  return &{call}->inst.frame;\n}}\n"
            );
            let window = at.and_then(|at| program.app.as_ref()?.windows.get(at));
            let title = window.map_or(plan.comp.name, |w| w.name);
            let mut parts = vec![
                format!(".name = {}", quoted(title.as_str())),
                format!(".open = {name}"),
            ];
            for (arg, value) in window.into_iter().flat_map(|w| &w.args) {
                let mut before = Vec::new();
                let value = self.cx.initial(
                    &mut t.needs,
                    &mut before,
                    "window",
                    super::style::bare(value),
                );
                before.iter().for_each(|line| text.push_str(line));
                parts.push(format!(".{arg} = {value}"));
            }
            out.problems.append(&mut t.problems);
            out.need_all(self.cx, &t.needs);
            out.push_function(&text);
            entries.push(format!("{{{}}}", parts.join(", ")));
        }
        let count = entries.len();
        if count > 0 {
            out.push(&format!(
                "static const mos_window windows[] = {{\n  {},\n}};\n",
                entries.join(",\n  ")
            ));
        }
        count
    }

    fn define_themes(&self, out: &mut Pieces, app: Option<&App>) {
        let program = self.cx.program;
        let mut needs = Needs::default();
        let mut text = self.sheet.define_constants(self.cx, &mut needs);
        let used = used_themes(program, app);
        let dark = (program.tokens.iter_enumerated())
            .find(|(_, token)| token.name.as_str() == "look.dark")
            .map(|(id, _)| id);
        let mut entries = Vec::new();
        for (id, theme) in program.themes.iter_enumerated() {
            let mut name = format!("{}_tokens", crate::names::plain(theme.name.as_str()));
            // The same themes come again for each size of text and for more contrast.
            let count = set_of(app) as usize;
            if let Some(step @ 1..) = id.index().checked_div(count) {
                _ = write!(name, "_{step}");
            }
            let is_dark = dark.is_some_and(|dark| {
                matches!(
                    super::style::bare(&theme.values[dark]).kind,
                    ExprKind::Const(Const::Bool(true))
                )
            });
            let is_there = used[id.index()] && !self.sheet.tokens.is_empty();
            if is_there {
                text.push_str(&self.sheet.define_theme(program, &name, id));
            }
            entries.push(format!(
                "{{{}, {is_dark}, {}}}",
                quoted(theme.name.as_str()),
                if is_there { name.as_str() } else { "NULL" }
            ));
        }
        out.need_all(self.cx, &needs);
        out.need(self.cx, Item::Tokens);
        if !entries.is_empty() {
            _ = writeln!(
                text,
                "static const mos_theme themes[] = {{{}}};",
                super::style::wrapped(&entries)
            );
        }
        out.push(&text);
    }

    /// The function that gives the view of the first route that fits a path.
    pub(super) fn define_routes(&self, out: &mut Pieces) {
        let program = self.cx.program;
        let mut t = Text::new(self);
        let routes = self.roots.app(program).map_or(&[][..], |app| &app.routes);
        let mut most = 0;
        for route in routes {
            let Some(plan) = self.plan_of(route.comp) else {
                continue;
            };
            let names: Vec<&str> = route.names().collect();
            most = most.max(names.len());
            let number = plan.comp.props.first().filter(|_| route.is_many);
            let number = number.map(|prop| prop.cell);
            t.need(Item::Made(route.comp));
            let mut texts = Vec::with_capacity(route.places.len());
            for place in &route.places {
                let text = mosaic_base::Symbol::from(place.as_str());
                t.need(Item::Text(text));
                texts.push(Cx::text_name(text));
            }
            let args = plan.arguments(self, &mut t, |cell| {
                if number == Some(cell) {
                    return Some("item".into());
                }
                let name = plan.comp.cells[cell].name;
                Some(match names.iter().position(|n| *n == name.as_str()) {
                    Some(at) => format!("found[{at}]"),
                    None => "MOS_EMPTY".into(),
                })
            });
            let shown = format!("return {}_as_view({});", plan.name, args.join(", "));
            if route.is_many {
                // One test for each item, which gives its number.
                for (item, text) in texts.iter().enumerate() {
                    t.line(&format!(
                        "if (item < 0 && mos_route_fits(MOS_STR({text}), path, found)) item = {item};"
                    ));
                }
                t.line(&format!("if (item >= 0) {shown}"));
            } else {
                for text in texts {
                    t.line(&format!(
                        "if (mos_route_fits(MOS_STR({text}), path, found)) {shown}"
                    ));
                }
            }
        }
        t.line("return mos_route_none(path);");
        out.problems.append(&mut t.problems);
        out.need_all(self.cx, &t.needs);
        let found = if routes.is_empty() {
            String::new()
        } else {
            let item = match routes.iter().any(|route| route.is_many) {
                true => "  int64_t item = -1;\n",
                false => "",
            };
            format!("  mos_str found[{}];\n{item}", most.max(1))
        };
        out.push_function(&format!(
            "static mos_view {}(mos_str path) {{\n{found}{}}}\n",
            self.route_name, t.out
        ));
    }
}
