//! How a program starts: what the page listens to, themes and services that are there from the start, and the page itself, by section 1 of the runtime's
//! README.

use std::collections::BTreeSet;

use mosaic_abi::Role;
use mosaic_base::Span;
use mosaic_ir::locale::Directions;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CompId, Const, Expr, ExprKind, FuncBody, FuncId, PageFact, Program, Ty, TyId, View,
};
use mosaic_locale::Locale;

use super::element;
use super::events::Listener;
use super::plan::{Wanted, outermost};
use crate::Entry;
use crate::code::locale::own_language;
use crate::code::members::PLACE;
use crate::code::{Gen, Want};
use crate::css::Pair;
use crate::js::tree::Prop;
use crate::js::{self, Stmt};
use crate::runtime::Part as Of;
use crate::site::launch::{is_opened, schemes_in_pages};

/// The pages of a program: what is the same in all of them.
#[derive(Clone, Debug)]
pub struct Page {
    /// The HTML before the title.
    pub start: String,
    /// The title without what components say.
    pub title: String,
    /// What the page is about, as far as the program says it before it runs.
    pub description: Option<String>,
    /// The HTML between the title and the script.
    pub head: String,
    /// The start of the body, behind the script.
    pub body: String,
    /// The style sheet.
    pub css: String,
}

impl Page {
    /// The HTML before the script. `tags` is what else is in the head of this page.
    pub fn before_script(&self, title: &str, description: Option<&str>, tags: &str) -> String {
        let named = crate::site::head::named(title, description);
        [self.start.as_str(), &named, tags, &self.head].concat()
    }
}

impl<'p> Gen<'p> {
    /// What the plan has to know about the rest of the program.
    pub(super) fn wanted(&mut self) -> Wanted {
        let mut asks = Asks {
            program: self.program,
            has_text: false,
            claims: false,
            sets_dark: false,
            roles: BTreeSet::new(),
        };
        walk::walk_program(&mut asks, self.program);
        // The page runs in the direction of its language.
        if self.program.directions() == Directions::Both {
            self.uses(Of::DIRECTION);
        }
        let mut elements = Vec::new();
        if asks.has_text {
            elements.push("p");
        }
        elements.extend(asks.roles);
        Wanted {
            themes: self.view_facts().given.clone(),
            inside: self.view_facts().laid.inside.clone(),
            // The page around a part says it.
            sets_dark: asks.sets_dark || matches!(self.options.entry, Entry::Parts(_)),
            can_claim: asks.claims,
            can_mirror: !self.program.is_left_to_right(),
            has_text: asks.has_text,
            elements,
        }
    }

    /// Generates a program that starts at its `app`.
    pub fn app(&mut self) {
        let Some(comp) = outermost(self.program, &Entry::App).first().copied() else {
            self.missing("a program without an app");
            return;
        };
        let maker = self.component_maker(comp);
        self.finish();
        let top = self.of_runtime("top");
        let mut start = Vec::new();
        if let Some(run) = self.last_moment(top.clone()) {
            start.push(Stmt::expr(self.call("atStop", vec![run], Span::default())));
        }
        let home = self.options.base_path.trim_end_matches('/').to_owned();
        if !home.is_empty() && (self.views.sets_links || self.has_places()) {
            let path = self.of_runtime("site").member("_path");
            start.push(Stmt::expr(js::Expr::assign(path, js::Expr::str(&home))));
        }
        if self.runtime.parts.has(Of::ROUTER) {
            let files = self.program.app.iter().flat_map(|app| &app.files);
            let files = files.flat_map(|file| &file.places);
            let files: Vec<_> = files.map(|place| js::Expr::str(place)).collect();
            if !files.is_empty() {
                self.uses(Of::FILES);
                let own = self.of_runtime("site").member("_files");
                start.push(Stmt::expr(js::Expr::assign(own, js::Expr::Array(files))));
            }
        }
        if self.runtime.parts.has(Of::TITLE) {
            let own = self.of_runtime("titles").member("_own");
            let title = js::Expr::str(&self.own_title());
            start.push(Stmt::expr(js::Expr::assign(own, title)));
        }
        start.extend(self.provided_by_app(top));
        start.extend(self.hear_launches());
        start.extend(self.start_themes());
        self.finish();
        start.extend(self.listeners());
        let make = self.first_window(comp, maker);
        let body = js::Expr::global("document").member("body");
        let run = if self.options.prerender {
            "runAdopted"
        } else if self.options.keeps_state {
            "runAgain"
        } else {
            "run"
        };
        let run = self.call(run, vec![make, body], Span::default());
        start.push(Stmt::expr(run));
        self.script.start.extend(start);
        self.finish();
    }

    /// Services of the app, which are there for all that it shows.
    pub(super) fn provided_by_app(&mut self, top: js::Expr) -> Vec<Stmt> {
        let mut start = Vec::new();
        let program = self.program;
        let provides = program.app.iter().flat_map(|app| &app.provides);
        let mut makes = Vec::new();
        for (id, value) in provides {
            let outer = self.body.owner.replace(top.clone());
            let (stmts, make) = self.apart(|g| g.provided_service(value, None));
            self.body.owner = outer;
            start.extend(stmts);
            makes.push(Prop::Named(self.service_name(*id), make));
        }
        if !makes.is_empty() {
            self.uses(Of::SCOPE);
            let args = vec![top, js::Expr::Object(makes)];
            start.push(Stmt::expr(self.call("serve", args, Span::default())));
        }
        start
    }

    /// `hearLaunches(['web+todo'], go, take)`, if browsers open something with the page.
    fn hear_launches(&mut self) -> Option<Stmt> {
        if !is_opened(self.program, self.options) {
            return None;
        }
        let schemes = schemes_in_pages(self.program.app.as_ref()?);
        let schemes = schemes.iter().map(|scheme| js::Expr::str(scheme));
        let mut args = vec![
            js::Expr::Array(schemes.collect()),
            self.told_from_outside(&PLACE),
            self.told_from_outside(&[FromOutside::ArriveFiles]),
        ];
        while matches!(args.last(), Some(js::Expr::Undefined)) {
            args.pop();
        }
        Some(Stmt::expr(self.call("hearLaunches", args, Span::default())))
    }

    /// What `on stop` of the app does, whose services belong to `top`.
    pub(super) fn last_moment(&mut self, top: js::Expr) -> Option<js::Expr> {
        let func = self.program.app.as_ref()?.on_stop?;
        let run = self.func_var(func);
        Some(if self.tasks.needs_owner(func) {
            let problem = self.var("problem");
            let call = js::Expr::call(run.into(), vec![top, problem.into()], Span::default());
            js::Func::giving(vec![problem], call).into()
        } else {
            run.into()
        })
    }

    /// What makes the component of a window from the owner of everything: its maker, unless it has properties.
    fn first_window(&mut self, comp: CompId, maker: js::Var) -> js::Expr {
        let program = self.program;
        let of = &program.comps[comp];
        if of.props.is_empty() {
            return maker.into();
        }
        let window = (program.app.iter())
            .flat_map(|app| &app.windows)
            .find(|window| window.comp == comp);
        let args: Vec<_> = window
            .map_or(&[][..], |window| &window.args)
            .iter()
            .collect();
        let mut body = Vec::new();
        let mut given = std::collections::HashMap::new();
        for (name, value) in args {
            let (stmts, value) = self.outside(|g| g.apart(|g| g.value(value, Want::Keep)));
            body.extend(stmts);
            given.insert(*name, value);
        }
        let up = self.var("up");
        let mut values = vec![up.into()];
        values.extend(self.props_outside(of, &mut body, |prop| given.remove(&of.cells[prop].name)));
        while matches!(values.last(), Some(js::Expr::Null | js::Expr::Undefined)) {
            values.pop();
        }
        let made = js::Expr::call(maker.into(), values, of.span);
        body.push(Stmt::new(js::tree::StmtKind::Return(Some(made))));
        js::Func::arrow(vec![up], body).into()
    }

    /// `startThemes(Day, Night)`, if code reads values of the theme, and `layThemes(Both)`, if others look at what is around them.
    pub(in crate::code) fn start_themes(&mut self) -> Vec<Stmt> {
        let usual = super::facts::usual_themes(self.program);
        let (true, Some(&light), Some(&dark)) = (
            self.runtime.parts.has(Of::THEME),
            usual.first(),
            usual.last(),
        ) else {
            return Vec::new();
        };
        let args = vec![self.theme(light.0), self.theme(dark.0)];
        let mut start = vec![Stmt::expr(self.call("startThemes", args, Span::default()))];
        if self.view_facts().laid.is_needed {
            let both = self.theme_pair(Pair { light, dark });
            start.push(Stmt::expr(self.call(
                "layThemes",
                vec![both],
                Span::default(),
            )));
        }
        start
    }

    /// Browsers follow links by themselves. The script only has to know of them where it has a say in clicks too: what is around a link must not be clicked
    /// with it, one that is disabled or behind a modal layer isn't followed, nor one that a press has moved, and one that a handler gives the focus is
    /// followed by the same Enter.
    fn hear_links(&mut self) {
        use Listener::{Click, Hints, Key, Layers, Outside};
        let views = &self.views;
        let hears = [Click, Key, Outside, Layers, Hints]
            .iter()
            .any(|listener| views.listeners.contains(listener));
        let parts = &self.runtime.parts;
        // Tests click links themselves, and look at where they lead.
        let is_test = self.options.entry == Entry::Tests;
        if views.has_links
            && (hears
                || views.has_disabled
                || is_test
                || parts.has(Of::LINK)
                || parts.has(Of::PRESS))
        {
            self.uses(Of::LINK);
            self.views.listeners.insert(Click);
        }
    }

    /// What the page listens to.
    pub(in crate::code) fn listeners(&mut self) -> Vec<Stmt> {
        self.hear_links();
        let views = &self.views;
        if views.listeners.contains(&Listener::Pointer) && (views.has_disabled || views.has_inert) {
            self.uses(Of::LOST);
        }
        if self.runtime.parts.has(Of::FIELD) {
            if self.views.listeners.contains(&Listener::Commands) {
                self.uses(Of::HISTORY);
            }
            if self.views.has_choices {
                self.uses(Of::CHOSEN);
                self.hears(Listener::Chosen);
            }
        }
        // The focus is away for a moment when something is picked up.
        if self.runtime.parts.has(Of::LAYER) && self.runtime.parts.has(Of::CARRY) {
            self.uses(Of::STACK);
        }
        let mut out = Vec::new();
        let found: Vec<Listener> = self.views.listeners.iter().copied().collect();
        // Parts of a page only listen to the window while one is there.
        let is_part = matches!(self.options.entry, Entry::Parts(_));
        for listener in &found {
            // Tab comes to a part from outside.
            if is_part && *listener == Listener::Sideways {
                continue;
            }
            for (event, function) in listener.table() {
                let function = self.of_runtime(function);
                let args = vec![js::Expr::str(event), function];
                out.push(Stmt::expr(self.call("on", args, Span::default())));
            }
        }
        // A page in which only links do something has no script, and needs none for this.
        if self.views.has_heads && !found.is_empty() {
            let args = vec![js::Expr::str("focusin"), self.of_runtime("uncover")];
            out.push(Stmt::expr(self.call("on", args, Span::default())));
        }
        let document = || js::Expr::global("document");
        if found.contains(&Listener::Click) && !found.contains(&Listener::Key) {
            let args = vec![js::Expr::str("keydown"), self.of_runtime("onRepeat")];
            out.push(Stmt::expr(self.call("on", args, Span::default())));
        }
        if found.contains(&Listener::Outside) && !is_part {
            for (event, function) in [("pointerdown", "onPointed"), ("click", "onClickOutside")] {
                let function = self.of_runtime(function);
                let args = vec![js::Expr::str(event), function, js::Expr::Bool(true)];
                let listen = js::Expr::method(document(), "addEventListener", args);
                out.push(Stmt::expr(listen));
            }
        }
        for (listener, event, function) in [
            (Listener::Layers, "resize", "placeLayers"),
            (Listener::Release, "blur", "onWindowLeft"),
        ] {
            if found.contains(&listener) && !is_part {
                let args = vec![js::Expr::str(event), self.of_runtime(function)];
                let listen = js::Expr::global("addEventListener");
                out.push(Stmt::expr(js::Expr::call(listen, args, Span::default())));
            }
        }
        out
    }

    /// The title of the page when no component says one: that of the window, or of the app.
    fn own_title(&self) -> String {
        let Some(app) = &self.program.app else {
            return String::new();
        };
        let args = app.windows.first().map_or(&[][..], |window| &window.args);
        let own = args.iter().find(|(name, _)| name.as_str() == "title");
        match own.map(|(_, title)| &title.kind) {
            Some(ExprKind::Const(Const::Str(title))) => title.to_string(),
            _ if app.title.is_empty() => app.name.to_string(),
            _ => app.title.to_string(),
        }
    }

    /// The page, when everything has been generated.
    pub fn page(&mut self) -> Page {
        let plan = self.plan();
        let app = self.program.app.as_ref();
        let title = self.own_title();
        let base = &*self.options.base_path;
        let language = own_language(self.program);
        // The runtime changes it for another language of the program.
        let direction = match Locale::new("", language).is_right_to_left() {
            true => " dir=rtl",
            false => "",
        };
        let mut start = format!(
            "<!doctype html><html lang={language}{direction}><meta charset=utf-8><meta name=viewport content=\"width=device-width\">",
        );
        // Pages for places are deeper than the files.
        if self.has_places() {
            start.push_str("<base");
            super::html::attribute(&mut start, "href", base);
            start.push('>');
        }
        let mut html = String::new();
        // Without a word about it, browsers ask for `/favicon.ico`, which isn't there.
        let icon = app.and_then(|app| app.icon.as_ref());
        let icon = icon.map_or_else(
            || "data:,".to_owned(),
            |icon| crate::output::asset_address(icon),
        );
        html.push_str("<link rel=icon");
        super::html::attribute(&mut html, "href", &icon);
        html.push('>');
        Page {
            start,
            title,
            description: app
                .and_then(|app| app.windows.first())
                .and_then(|window| written_facts(self.program, &[window.comp]).0),
            head: html,
            body: format!("\n<body class={}>", crate::css::WINDOW_CLASS),
            css: plan.sheet.clone(),
        }
    }
}

/// What the source says that a page is about, and whether search engines may list it, as far as that never changes. The last component in the order of the tree
/// counts, among those that `comps` always show, and the first of `comps` in which there is one.
pub(crate) fn written_facts(program: &Program, comps: &[CompId]) -> (Option<String>, bool) {
    let find = |fact| {
        let mut comps = comps.iter();
        comps.find_map(|comp| said_in(program, *comp, fact, &mut Vec::new()))
    };
    let description = find(PageFact::Description).and_then(super::element::text);
    let is_listed = find(PageFact::Listed).and_then(super::element::boolean);
    (
        description
            .filter(|said| !said.is_empty())
            .map(str::to_owned),
        is_listed.unwrap_or(true),
    )
}

fn said_in<'p>(
    program: &'p Program,
    comp: CompId,
    fact: PageFact,
    seen: &mut Vec<CompId>,
) -> Option<&'p Expr> {
    if seen.contains(&comp) {
        return None;
    }
    seen.push(comp);
    let of = &program.comps[comp];
    let inside = of.blocks.iter().next();
    inside
        .and_then(|block| said_by(program, &block.views, fact, seen))
        .or_else(|| {
            let (_, said) = of.page.iter().find(|(own, _)| *own == fact)?;
            Some(&said.expr)
        })
}

fn said_by<'p>(
    program: &'p Program,
    views: &'p [View],
    fact: PageFact,
    seen: &mut Vec<CompId>,
) -> Option<&'p Expr> {
    views.iter().rev().find_map(|view| match view {
        View::Node(node) => said_by(program, &node.children, fact, seen),
        View::Comp(usage) => said_in(program, usage.comp, fact, seen),
        // It isn't known yet which of the others are shown.
        _ => None,
    })
}

/// Looks for what changes the style sheet of the whole program.
struct Asks<'p> {
    program: &'p Program,
    has_text: bool,
    claims: bool,
    sets_dark: bool,
    /// The names of the roles that the style sheet has something for.
    roles: BTreeSet<&'static str>,
}

impl Visitor for Asks<'_> {
    fn expr(&mut self, e: &Expr) {
        self.has_text |= matches!(
            e.kind,
            ExprKind::Convert(mosaic_ir::Conversion::TextView, _)
        );
        if let Ty::Enum(id, _) = self.program.types.get(e.ty)
            && self.program.enums[*id].name.as_str() == "Role"
            && let Some(role) = element::case(e).and_then(|case| Role::from_u8(case as u8))
            && matches!(
                role,
                Role::Switch | Role::Progress | Role::Slider | Role::Radio | Role::Separator
            )
        {
            self.roles.insert(element::aria(role));
        }
        walk::walk_expr(self, e);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if let FuncBody::Intrinsic(name) = &self.program.funcs[*id].body {
            self.claims |= mosaic_ir::intrinsics::normalized(name.as_str()) == "claim";
        }
    }
    /// What a test sets.
    fn context_id(&mut self, id: &mosaic_ir::ContextId) {
        self.sets_dark |= self.program.contexts[*id].setting() == Some("dark");
    }
}
