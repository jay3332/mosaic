//! Components as elements for pages of others: `define` in `runtime/src/part.js` for each, and what the program does before the first one is there.

use std::collections::HashSet;

use mosaic_base::Span;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{CellKind, CompId, FuncId, Program, ServiceId, Ty, TyId};
use mosaic_locale::Locale;

use super::events::Listener;
use super::plan::outermost;
use crate::code::externs::foreign_name;
use crate::code::locale::own_language;
use crate::code::needs::{Found, Places};
use crate::code::{Gen, Missing};
use crate::js::tree::{Prop, StmtKind as Js};
use crate::js::{self, Name, Stmt};
use crate::parts::{Element, Parts};

/// What parts of pages can't have yet, with everything of the runtime that programs only ask for because of it. It would go wrong, because it is about the
/// whole page.
pub(crate) const LATER: &[(&str, &[&str])] = &[
    // It would be the page of somebody else that fills the screen.
    ("`window.set_full_screen`", &["fillScreen"]),
    ("`window.full_screen`", &["FULL"]),
    ("`shared`", &["SHARED", "shareView"]),
    (
        "a view that is carried",
        &["CARRY", "carries", "takes", "setGrip", "onDragStart"],
    ),
    ("`pixel`", &["effect", "shading"]),
    // A package has only a script, and the pointer is looked up in the document.
    ("`Scene3D`", &["SPACE", "HITS", "thing"]),
    ("a view of JavaScript", &["platformView"]),
    ("`window.closing`", &["stayOpen"]),
    (
        "`files`",
        &[
            "alterFiles",
            "appendFile",
            "fileDiffers",
            "fileEntries",
            "fileEntry",
            "openFiles",
            "pickPlace",
            "readBytes",
            "readPartOf",
            "readText",
            "removeFile",
            "writeFile",
        ],
    ),
    ("another language", &["DIRECTION"]),
    (
        "`router`",
        &["ROUTER", "FILES", "followHistory", "routeView", "visited"],
    ),
    // The arrows would go to the views of the page around.
    ("`gamepad.as_keys`", &["typeForPad"]),
    // Only a click on the message would be heard: the place is one of the page.
    ("the place of a message", &["LEADS", "noticeTo"]),
    ("`notifications.ask`", &["askNotice"]),
    ("the title of the page", &["TITLE", "titled"]),
    // Only pages have these, and tests.
    (
        "a page",
        &["ADOPT", "hearLaunches", "run", "runAdopted", "runAgain"],
    ),
];

/// Services that would go on being heard, or listening, without anything that can stop them, and what puts them to rest.
const RESTS: &[(&str, &str)] = &[
    ("player", "restTapes"),
    ("sounds", "restSounds"),
    ("microphone", "restMicrophone"),
    ("camera", "restCamera"),
    ("speech", "restSpeech"),
];

impl Gen<'_> {
    /// Generates elements for pages of others.
    pub fn elements(&mut self, parts: &Parts) {
        let comps = outermost(self.program, &self.options.entry);
        let mut defines = Vec::with_capacity(comps.len());
        for (comp, element) in comps.into_iter().zip(&parts.all) {
            let args = self.element(comp, element);
            defines.push(Stmt::expr(self.call("define", args, Span::default())));
        }
        self.finish();
        // Nothing of this is worth doing for a page that has the script and shows no part.
        let top = self.of_runtime("top");
        let mut begin = self.provided_by_app(top.clone());
        begin.extend(self.start_themes());
        self.finish();
        begin.extend(self.listeners());
        let language = own_language(self.program);
        let is_from_right = Locale::new("", language).is_right_to_left();
        let css = self.plan().sheet.clone();
        let mut settings = vec![
            ("_about", js::Expr::str(&parts.about)),
            ("_language", js::Expr::str(language)),
        ];
        if is_from_right {
            settings.push(("_way", js::Expr::str("rtl")));
        }
        if !begin.is_empty() {
            let begin = js::Func::arrow(Vec::new(), begin);
            settings.push(("_begin", begin.into()));
        }
        if let Some(end) = self.last_moment(top) {
            settings.push(("_end", end));
        }
        let mut page = Vec::new();
        // The last ones before others: a page may keep these events to itself, and so do layers.
        for (listener, event, function, is_first) in [
            (Listener::Release, "blur", "onWindowLeft", false),
            (Listener::Layers, "resize", "placeLayers", false),
            (Listener::Sideways, "keydown", "stopSideways", true),
            (Listener::Outside, "pointerdown", "onPointed", true),
            (Listener::Outside, "click", "onClickOutside", true),
            (Listener::Hints, "pointerover", "onPageHint", true),
            (Listener::Hints, "pointermove", "onPageHint", true),
            (Listener::Hints, "pointerout", "onPageHint", true),
            (Listener::Hints, "pointerdown", "onPageHint", true),
        ] {
            if self.views.listeners.contains(&listener) {
                let mut one = vec![js::Expr::str(event), self.of_runtime(function)];
                one.extend(is_first.then_some(js::Expr::Bool(true)));
                page.push(js::Expr::Array(one));
            }
        }
        if !page.is_empty() {
            settings.push(("_page", js::Expr::Array(page)));
        }
        settings.push(("_css", js::Expr::str(&css)));
        let start = self.call("startParts", vec![ours(settings)], Span::default());
        self.script.start.push(Stmt::expr(start));
        self.script.start.extend(defines);
        self.finish();
        self.refuse_later();
    }

    /// `"books-review", (up, values, send) => …, () => […], […], […]`
    fn element(&mut self, comp: CompId, element: &Element) -> Vec<js::Expr> {
        let program = self.program;
        let of = &program.comps[comp];
        let maker = self.component_maker(comp);
        let [up, values, send] = ["up", "values", "send"].map(|name| self.var(name));
        let mut args = vec![up.into()];
        if !of.props.is_empty() {
            args.push(js::Expr::Spread(Box::new(values.into())));
        }
        for (event, name) in of.events.iter().zip(&element.events) {
            let vars: Vec<_> = (event.params.iter())
                .map(|(name, _)| self.var(name.as_str()))
                .collect();
            let mut given: Vec<_> = (vars.iter().zip(&event.params))
                .map(|(var, (_, ty))| self.give((*var).into(), *ty, None))
                .collect();
            let mut sent = vec![js::Expr::str(name)];
            if given.len() > 1 {
                let names = event.params.iter().map(|(name, _)| name.as_str());
                let props = names.map(foreign_name).zip(given);
                let props = props.map(|(name, value)| Prop::Named(name, value));
                sent.push(js::Expr::Object(props.collect()));
            } else {
                sent.extend(given.pop());
            }
            let run = js::Expr::call(send.into(), sent, event.span);
            args.push(js::Func::giving(vars, run).into());
        }
        let made = js::Expr::call(maker.into(), args, of.span);
        let make = js::Func::giving(vec![up, values, send], made);

        let mut body = Vec::new();
        let usual = self.props_outside(of, &mut body, |cell| {
            // An attribute that isn't there says no, so nothing is missing.
            let is_bool = matches!(program.types.get(of.cells[cell].ty), Ty::Bool);
            let mut props = of.props.iter();
            let has_none = props.any(|prop| prop.cell == cell && prop.default.is_none());
            (is_bool && has_none).then_some(js::Expr::Bool(false))
        });
        body.push(Stmt::new(Js::Return(Some(js::Expr::Array(usual)))));

        let mut props = Vec::with_capacity(of.props.len());
        for (prop, known) in of.props.iter().zip(&element.props) {
            let mut about = vec![("_name", js::Expr::str(&known.field))];
            if let Some(attribute) = &known.attribute {
                about.push(("_attribute", js::Expr::str(attribute)));
                about.push(("_kind", js::Expr::int(known.kind.into())));
            }
            let [take, give] = self.crossing(comp, prop.cell);
            about.push(("_take", take.expect("every value is checked")));
            about.extend(give.map(|give| ("_give", give)));
            about.push(("_type", js::Expr::str(&known.says)));
            if known.is_needed {
                about.push(("_needed", js::Expr::Bool(true)));
            }
            props.push(ours(about));
        }
        let events = element.events.iter().map(|name| js::Expr::str(name));
        let mut args = vec![
            js::Expr::str(&element.tag),
            make.into(),
            js::Func::arrow(Vec::new(), body).into(),
            js::Expr::Array(props),
            js::Expr::Array(events.collect()),
        ];
        let used = services_in(program, comp);
        let rests = RESTS.iter().filter(|(service, _)| {
            let service = program.library_service(service);
            service.is_some_and(|(id, _)| used.contains(&id))
        });
        let rests: Vec<_> = rests.map(|(_, name)| self.of_runtime(name)).collect();
        if !rests.is_empty() {
            args.push(js::Expr::Array(rests));
        }
        args
    }

    /// What makes a value of a property from one of the page, and the other way around if it isn't the same.
    fn crossing(&mut self, comp: CompId, cell: mosaic_ir::CellId) -> [Option<js::Expr>; 2] {
        let program = self.program;
        let cells = &program.comps[comp].cells;
        let (name, ty) = (cells[cell].name, cells[cell].ty);
        // `follow_defaults` has put a value that is computed in front of the property, which can be `none` now.
        let is_before = |inner: TyId| {
            cells.iter().any(|cell| {
                let is_it = cell.name == name && cell.ty == inner && cell.block.is_none();
                is_it && matches!(cell.kind, CellKind::Computed(_))
            })
        };
        let inner = match program.types.get(ty) {
            Ty::Optional(inner) if is_before(*inner) => *inner,
            _ => return [Some(self.taker(ty)), self.giver(ty)],
        };
        let take = self.taker(inner);
        if !self.types.is_wrapped(ty) {
            return [Some(take), self.giver(inner)];
        }
        let v = self.var("v");
        let taken = js::Expr::call(take, vec![v.into()], Span::default());
        let some = self.some(taken, ty);
        let x = self.var("x");
        let inside = self.inside(x.into(), ty);
        let given = self.give(inside, inner, None);
        [
            Some(js::Func::giving(vec![v], some).into()),
            Some(js::Func::giving(vec![x], given).into()),
        ]
    }

    /// Says where the program has something that would only half work.
    fn refuse_later(&mut self) {
        for (what, names) in LATER {
            let is_it = |name: &str| names.contains(&name);
            if !self.runtime.has_any(is_it) {
                continue;
            }
            let places = Places::new(self.program, self.known_plan(), self.sources);
            let mut sites = self.asks.sites(is_it);
            for site in &mut sites {
                // What a component asks for in none of its lines is at the component.
                let own = site.comp.map(|comp| self.program.comps[comp].span);
                if let Some(own) = own.filter(|own| places.is_own(*own))
                    && site.at == Span::default()
                {
                    site.at = own;
                }
            }
            let sites = sites.into_iter();
            let needs = places.needs(sites.map(|site| Found::new(*what, site)));
            if needs.is_empty() {
                self.missing.push(Missing {
                    what: (*what).to_owned(),
                    at: Span::default(),
                });
            }
            for need in needs {
                let mut all = vec![need.at];
                if !places.is_own(need.at) {
                    // Some services are functions of the library around one of the runtime, such as `notifications.ask`.
                    let callers = places.callers_of(need.at);
                    if !callers.is_empty() {
                        all = callers;
                    }
                }
                self.missing.extend(all.into_iter().map(|at| Missing {
                    what: need.what.clone(),
                    at,
                }));
            }
        }
    }
}

/// All services that a component uses, or something in it, or one of these services.
fn services_in(program: &Program, comp: CompId) -> HashSet<ServiceId> {
    #[derive(Default)]
    struct Search {
        services: HashSet<ServiceId>,
        comps: HashSet<CompId>,
        funcs: HashSet<FuncId>,
        next: Vec<CompId>,
        next_funcs: Vec<FuncId>,
        next_services: Vec<ServiceId>,
    }
    impl Visitor for Search {
        fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
            if self.comps.insert(*id) {
                self.next.push(*id);
            }
        }
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            if self.funcs.insert(*id) {
                self.next_funcs.push(*id);
            }
        }
        fn service_id(&mut self, id: &ServiceId) {
            if self.services.insert(*id) {
                self.next_services.push(*id);
            }
        }
    }
    let mut search = Search::default();
    search.comp_id(&comp, None);
    loop {
        if let Some(id) = search.next.pop() {
            walk::walk_component(&mut search, &program.comps[id]);
        } else if let Some(id) = search.next_funcs.pop() {
            walk::walk_func(&mut search, &program.funcs[id]);
        } else if let Some(id) = search.next_services.pop() {
            for (made, comp) in program.comps.iter_enumerated() {
                if comp.implements.as_ref().is_some_and(|of| of.service == id) {
                    search.comp_id(&made, None);
                }
            }
        } else {
            return search.services;
        }
    }
}

/// An object whose names the runtime has too.
fn ours(props: Vec<(&str, js::Expr)>) -> js::Expr {
    let props = props.into_iter();
    js::Expr::Object(
        props
            .map(|(name, value)| Prop::Named(Name::new(name), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::LATER;
    use crate::runtime::{MODULES, Part};

    /// The name of what a line of the runtime begins.
    fn begun(line: &str) -> Option<&str> {
        let line = line.strip_prefix("export ").unwrap_or(line);
        let line = line.strip_prefix("async ").unwrap_or(line);
        let mut starts = ["const ", "function* ", "function "].into_iter();
        let rest = starts.find_map(|start| line.strip_prefix(start))?;
        rest.split(|c: char| !c.is_alphanumeric() && c != '$' && c != '_')
            .next()
    }

    #[test]
    fn what_is_refused_exists() {
        let all: Vec<&str> = (MODULES.iter())
            .flat_map(|(_, text)| text.lines().filter_map(begun))
            .chain(Part::ALL.iter().map(|part| part.name()))
            .collect();
        for name in LATER.iter().flat_map(|(_, names)| *names) {
            assert!(all.contains(name), "`{name}`");
        }
    }

    /// In a part of another page, these would find that page. Each was looked at: it does no harm, or is only asked for by what is in `LATER`. Something new
    /// that is said here needs the same.
    #[test]
    fn what_touches_the_page_is_known() {
        // Whole modules that parts can't ask for, and the one that is made for them.
        const APART: &[&str] = &[
            "again", "apart", "carry", "effect", "hands", "part", "router", "scene",
        ];
        const WORDS: &[&str] = &[
            "document.addEventListener('",
            "document.body",
            "document.dir",
            "document.documentElement",
            "document.elementFromPoint",
            "document.exitFullscreen",
            "document.fullscreenElement",
            "document.getElementById",
            "document.head",
            "document.scrollingElement",
            "document.title",
            "history.",
            "location.",
            "observe(document,",
        ];
        let mut found: Vec<&str> = Vec::new();
        for (module, text) in MODULES {
            let mut now = "";
            for line in text.lines().filter(|_| !APART.contains(module)) {
                now = begun(line).unwrap_or(now);
                let is_text = line.trim_start().starts_with(['/', '*']);
                let is_it = !is_text && WORDS.iter().any(|word| line.contains(word));
                if is_it && !found.contains(&now) {
                    found.push(now);
                }
            }
        }
        found.sort_unstable();
        let known = [
            "addWall",
            "announce",
            "caretBox",
            "deepFocus",
            "defaultKey",
            "eachLazy",
            "fillLazy",
            "fillScreen",
            "frameIn",
            "freshNodes",
            "hearLaunches",
            "heardNow",
            "isDark",
            "keepAwake",
            "keyPlace",
            "layText",
            "leaveHome",
            "locateDevice",
            "lookAround",
            "lookForDevice",
            "lookOut",
            "lookUnder",
            "mayLocate",
            "noteMouse",
            "offsetFor",
            "onClickOutside",
            "onHint",
            "onKeyDown",
            "openLayer",
            "orderLayers",
            "placeLayer",
            "playNow",
            "pressForPad",
            "restCamera",
            "restTapes",
            "sayText",
            "sayTitle",
            "scrollFor",
            "scrollerOf",
            "setAround",
            "setDark",
            "showTape",
            "startPage",
            "surroundings",
            "typeForPad",
            "uncover",
        ];
        assert_eq!(found, known);
    }
}
