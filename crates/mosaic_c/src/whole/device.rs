//! Programs for chips, and what is in a program that a chip can't do.
//!
//! What the runtime for chips has is read from its C: a function that is called and that nobody defines can't work. Views and properties that it
//! knows nothing of are listed here. Whatever is wrong is shown where the program itself asks for it, also when the library does it for the
//! program: `Avatar` has a picture in it, and the place is that of the `Avatar`.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{SourceMap, Span, Symbol};
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{
    Attr, BlockId, CompId, CompUse, Const, Expr, ExprKind, FuncBody, FuncId, Node, Program, Rule,
    StyleCond, TyId, intrinsics::normalized,
};

use super::{Error, ready, written};
use crate::code::{intrinsic, platform};
use crate::context::{Options, Renderer};
use crate::target::Target;
use crate::views::Roots;
use crate::{Output, Problem, driver};

/// A program for a chip.
#[derive(Debug)]
pub struct ForDevice {
    /// After everything was taken out that it doesn't use.
    pub program: Program,
    /// Its C.
    pub output: Output,
    /// What a device does otherwise than other targets, one sentence each.
    pub notes: Vec<String>,
}

/// The C of a program for a chip. `is_library` says whether a place is in the standard library.
///
/// # Errors
///
/// When it has something that can't be translated, or that a device can't do.
pub fn translate_for_device(
    program: Program,
    sources: &SourceMap,
    options: &Options,
    is_library: &dyn Fn(Span) -> bool,
) -> Result<ForDevice, Error> {
    let options = Options {
        target: Target::DEVICE,
        renderer: Renderer::Software,
        ..options.clone()
    };
    let app = program.app.as_ref().ok_or(Error::NothingToShow)?;
    let (at, windows) = (app.span, app.windows.len());
    let one = |span, text: String| Err(Error::Problems(vec![Problem { span, text }]));
    if let Some(func) = app.on_stop {
        let text = "it never stops, so `on stop` has nothing to do".to_owned();
        return one(program.funcs[func].span, text);
    }
    if app.is_command {
        return one(at, "it has no command line for `run`".to_owned());
    }
    if windows > 1 {
        return one(
            at,
            format!("it has one display, and this app has {windows} windows"),
        );
    }
    let program = ready(program, &options, Some(Symbol::new("device")))?;
    let output = written(&program, sources, &options, Roots::app_of(&program));
    if !output.problems.is_empty() {
        return Err(Error::Problems(output.problems));
    }
    let mut problems: Vec<Problem> = (output.libraries.iter())
        .map(|library| Problem {
            span: library.span,
            text: format!("it can't call `{}` yet", library.source),
        })
        .collect();
    let missing = driver::device::missing(&output);
    let mut walk = Walk::new(&program, is_library, &missing);
    walk.all();
    problems.extend(walk.problems(at));
    if !problems.is_empty() {
        return Err(Error::Problems(problems));
    }
    let notes = walk.notes(&output);
    Ok(ForDevice {
        program,
        output,
        notes,
    })
}

/// What a device has nothing for.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum What {
    Kind(&'static str),
    Prop(&'static str),
    /// A function of the library.
    Func(String),
}

impl What {
    fn text(&self) -> String {
        match self {
            Self::Kind("Canvas") => {
                "it can't paint a `draw`, neither with `paint` nor with `pixel`".to_owned()
            }
            Self::Kind("Image") => "it can't show pictures, only icons".to_owned(),
            Self::Kind("Span") => "a text can't have parts that look different".to_owned(),
            Self::Kind(_) => "it has no views of a system".to_owned(),
            Self::Prop(name) => format!("it can't do `{name}`"),
            Self::Func(name) => why_not(name, name),
        }
    }
}

/// Why a function of the library can't work, by the name that the program calls it by. That one may only be a part of what was asked for.
fn why_not(name: &str, called: &str) -> String {
    let service = name.split_once('.').map_or(name, |(service, _)| service);
    let has_no = match service {
        "http" => "network",
        "doorway" => "browser that could come",
        "files" => "files",
        "clipboard" => "clipboard",
        "location" => "way to find out where it is",
        "notifications" => "notifications",
        "share" => "other apps to share with",
        "speech" => "voice",
        "random" => "source of numbers that nobody can guess",
        "vault" => "safe place for secrets",
        _ => return format!("its runtime doesn't have `{}`", spelled(called)),
    };
    format!("it has no {has_no}, so `{}` can't work", spelled(called))
}

/// What programs write for a function that only the library calls by its own name.
fn spelled(name: &str) -> &str {
    match name {
        "ago_text" => "ago()",
        "compact_text" => ".compact()",
        "date_text" | "duration_text" | "moment_text" | "month_text" | "number_text"
        | "percent_text" | "time_text" | "weekday_text" => ".text()",
        "dates_text" | "times_text" => ".text_to()",
        "days_ago_text" => ".ago()",
        "doorway.open" | "doorway.hear" | "doorway.close" => "arrivals.listen",
        "list_text" => ".listed()",
        "money_digits" | "money_text" => ".money()",
        "random.fresh" => "random.secret()",
        "read_number" => ".number()",
        "unit_text" => ".unit()",
        other => other,
    }
}

/// Views that the runtime for chips knows nothing of.
fn kind_of(node: &Node) -> Option<What> {
    matches!(
        node.kind,
        NodeKind::Span
            | NodeKind::Image
            | NodeKind::Canvas
            | NodeKind::Platform
            | NodeKind::SceneView
    )
    .then(|| What::Kind(node.kind.name()))
}

/// Properties that it knows nothing of, and that change where something is or how it looks. One with the value that everything has anyway asks for
/// nothing.
fn prop_of(attr: &Attr) -> Option<What> {
    let usual = match attr.prop {
        PropId::Blur
        | PropId::BackdropBlur
        | PropId::Blend
        | PropId::Rotate
        | PropId::Z
        | PropId::Sticky
        | PropId::Axis
        | PropId::Underline
        | PropId::Strikethrough
        | PropId::Raise
        | PropId::StickToEnd
        | PropId::OffsetXPart
        | PropId::OffsetYPart
        | PropId::Carry
        | PropId::Direction
        | PropId::TextDirection => 0.0,
        PropId::Scale | PropId::ColumnSpan | PropId::RowSpan => 1.0,
        PropId::Aspect
        | PropId::Rows
        | PropId::MinWidthSize
        | PropId::MaxWidthSize
        | PropId::MinHeightSize
        | PropId::MaxHeightSize
        | PropId::ScrollGoal
        | PropId::Theme => f64::NAN,
        _ => return None,
    };
    let mut value = &attr.value.expr;
    while let ExprKind::Some(inner) | ExprKind::Convert(_, inner) = &value.kind {
        value = inner;
    }
    let is_usual = match &value.kind {
        ExprKind::None => true,
        ExprKind::Const(Const::Float(x)) => *x == usual,
        ExprKind::Const(Const::Int(x)) => *x as f64 == usual,
        ExprKind::Const(Const::Bool(x)) => f64::from(u8::from(*x)) == usual,
        ExprKind::Variant(case, parts) => parts.is_empty() && f64::from(*case) == usual,
        _ => false,
    };
    (!is_usual).then(|| What::Prop(attr.prop.name()))
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Owner {
    Comp(CompId),
    Func(FuncId),
    /// The app and its tokens.
    App,
}

struct Walk<'a> {
    program: &'a Program,
    is_library: &'a dyn Fn(Span) -> bool,
    missing: &'a BTreeSet<String>,
    owner: Owner,
    /// The innermost place around that isn't in the library.
    here: Option<Span>,
    /// Only while something is pressed, focused and so on.
    is_for_a_moment: bool,
    /// Properties that the program asks for only then.
    for_a_moment: BTreeSet<&'static str>,
    found: Vec<(What, Owner, Option<Span>)>,
    /// Who uses what, and where.
    uses: BTreeMap<Owner, Vec<(Owner, Option<Span>)>>,
}

impl<'a> Walk<'a> {
    fn new(
        program: &'a Program,
        is_library: &'a dyn Fn(Span) -> bool,
        missing: &'a BTreeSet<String>,
    ) -> Self {
        Self {
            program,
            is_library,
            missing,
            owner: Owner::App,
            here: None,
            is_for_a_moment: false,
            for_a_moment: BTreeSet::new(),
            found: Vec::new(),
            uses: BTreeMap::new(),
        }
    }

    fn all(&mut self) {
        for (id, comp) in self.program.comps.iter_enumerated() {
            self.owner = Owner::Comp(id);
            read::walk_component(self, comp);
        }
        for (id, func) in self.program.funcs.iter_enumerated() {
            self.owner = Owner::Func(id);
            read::walk_func(self, func);
        }
        self.owner = Owner::App;
        for window in self.program.app.iter().flat_map(|app| &app.windows) {
            self.used(Owner::Comp(window.comp));
        }
    }

    /// Does something at a place.
    fn at(&mut self, span: Span, work: impl FnOnce(&mut Self)) {
        let before = self.here;
        if span != Span::default() && !(self.is_library)(span) {
            self.here = Some(span);
        }
        work(self);
        self.here = before;
    }

    fn used(&mut self, what: Owner) {
        let by = (self.owner, self.here);
        let all = self.uses.entry(what).or_default();
        if !all.contains(&by) {
            all.push(by);
        }
    }

    fn finds(&mut self, what: What) {
        self.found.push((what, self.owner, self.here));
    }

    /// Where the program asks for something that is in the library, and what it asks for there. A service that only offers it doesn't count, unless
    /// `is_offer`.
    fn asked(&self, owner: Owner, is_offer: bool) -> Option<(Span, Owner)> {
        let (mut open, mut seen) = (VecDeque::from([owner]), HashSet::new());
        while let Some(owner) = open.pop_front() {
            if !seen.insert(owner) {
                continue;
            }
            let uses = self.uses.get(&owner).into_iter().flatten();
            for (by, span) in uses {
                if let Some(span) = span {
                    return Some((*span, owner));
                }
                let is_service = matches!(by, Owner::Comp(comp) if self.program.comps[*comp].implements.is_some());
                if is_offer || !is_service {
                    open.push_back(*by);
                }
            }
        }
        None
    }

    /// Everything that can't work, each once at each place of the program. What nobody could find a place for is said about the app.
    fn problems(&self, app: Span) -> Vec<Problem> {
        let mut places: BTreeMap<String, BTreeSet<(u32, u32, u32)>> = BTreeMap::new();
        let mut placed = HashSet::new();
        let mut offered = Vec::new();
        for (what, owner, span) in &self.found {
            // What the library does besides looks a little different, and isn't what somebody asked for.
            let (span, text) = match (what, span) {
                (What::Prop(_), None) => continue,
                (_, Some(span)) => (*span, what.text()),
                (_, None) => match self.asked(*owner, false) {
                    Some((span, by)) => (span, self.text_by(what, by)),
                    None => {
                        offered.push((what, *owner));
                        continue;
                    }
                },
            };
            placed.insert(what);
            let key = (span.file.0, span.start, span.end);
            places.entry(text).or_default().insert(key);
        }
        for (what, owner) in offered {
            if placed.contains(what) {
                continue;
            }
            let asked = self.asked(owner, true);
            let span = asked.map_or(app, |(span, _)| span);
            let key = (span.file.0, span.start, span.end);
            places.entry(what.text()).or_default().insert(key);
        }
        let mut all: Vec<Problem> = (places.into_iter())
            .flat_map(|(text, places)| {
                places.into_iter().map(move |(file, start, end)| Problem {
                    span: Span {
                        file: mosaic_base::FileId(file),
                        start,
                        end,
                    },
                    text: text.clone(),
                })
            })
            .collect();
        // Otherwise, what was found explains them.
        if all.is_empty() {
            all.extend(self.missing.iter().map(|name| Problem {
                span: app,
                text: format!("its runtime doesn't have `{name}`, which this program needs"),
            }));
        }
        all
    }

    /// Why something can't work, by the name of what the program calls or uses.
    fn text_by(&self, what: &What, by: Owner) -> String {
        match (what, by) {
            // `http.get` for the `http.send` in it.
            (What::Func(name), Owner::Func(func)) if name.contains('.') => {
                let called = self.program.funcs[func].name.as_str();
                let is_same = called.split('.').next() == name.split('.').next();
                why_not(name, if is_same { called } else { name })
            }
            _ => what.text(),
        }
    }

    fn notes(&self, output: &Output) -> Vec<String> {
        let mut notes = Vec::new();
        let left: BTreeSet<&str> = (self.found.iter())
            .filter_map(|(what, ..)| match what {
                What::Prop(name) => Some(*name),
                _ => None,
            })
            .collect();
        if !left.is_empty() {
            let names: Vec<_> = left.iter().map(|name| format!("`{name}`")).collect();
            notes.push(format!(
                "Views of the library leave out what a device can't do yet: {}.",
                names.join(", ")
            ));
        }
        if !self.for_a_moment.is_empty() {
            let names = self.for_a_moment.iter().map(|name| format!("`{name}`"));
            notes.push(format!(
                "What a device can't do yet is left out while something is pressed, has the focus and so on: {}.",
                names.collect::<Vec<_>>().join(", ")
            ));
        }
        let calls = |name: &str| output.files.iter().any(|file| file.text.contains(name));
        if calls("mos_storage_set(") {
            notes.push("Nothing is stored: after a restart, the program begins anew.".to_owned());
        }
        if calls("mos_random_float(") {
            notes.push(
                "Before the first touch, `random` gives the same numbers after each start, unless the board calls `mcu_random`."
                    .to_owned(),
            );
        }
        if calls("MOS_NODE_TEXT_INPUT") {
            notes.push(
                "Only a board that sends keys can type into text fields, and only at their end."
                    .to_owned(),
            );
        }
        notes
    }

    /// Whether this is only the list of what a service can do. It says nothing about who asks for it, and where.
    fn is_offered(&self, id: FuncId) -> bool {
        let Owner::Comp(comp) = self.owner else {
            return false;
        };
        let service = self.program.comps[comp].implements.as_ref();
        self.here.is_none() && service.is_some_and(|service| service.methods.contains(&id))
    }

    fn function(&mut self, id: FuncId) {
        self.used(Owner::Func(id));
        let FuncBody::Intrinsic(name) = &self.program.funcs[id].body else {
            return;
        };
        let name = normalized(name.as_str());
        let guess = format!("mos_{}", name.replace('.', "_"));
        let known = intrinsic::function_of(&name)
            .or_else(|| platform::function_of(&name))
            .map_or(guess, str::to_owned);
        if self.missing.contains(&known) {
            self.finds(What::Func(name));
        }
    }
}

impl Visitor for Walk<'_> {
    fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
        if !self.is_offered(*id) {
            self.function(*id);
        }
        read::walk_type_args(self, args);
    }

    fn comp_id(&mut self, id: &CompId, args: Option<&Vec<TyId>>) {
        self.used(Owner::Comp(*id));
        read::walk_type_args(self, args);
    }

    fn expr(&mut self, e: &Expr) {
        self.at(e.span, |walk| {
            if let ExprKind::CallService(service, method, _) = &e.kind {
                for comp in &walk.program.comps {
                    if let Some(of) = &comp.implements
                        && of.service == *service
                        && let Some(func) = of.methods.get(*method as usize)
                    {
                        walk.function(*func);
                    }
                }
            }
            read::walk_expr(walk, e);
        });
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        self.at(node.span, |walk| {
            if let Some(what) = kind_of(node) {
                walk.finds(what);
            }
            read::walk_node(walk, block, node);
        });
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.at(usage.span, |walk| read::walk_comp_use(walk, usage));
    }

    fn attr(&mut self, attr: &Attr) {
        let span = attr.value.expr.span;
        if let Some(what) = prop_of(attr) {
            // The view around it may be of the program, and the value of the library.
            let is_own = span != Span::default() && !(self.is_library)(span);
            match what {
                What::Prop(name) if self.is_for_a_moment => {
                    if is_own {
                        self.for_a_moment.insert(name);
                    }
                }
                _ => self.found.push((what, self.owner, is_own.then_some(span))),
            }
        }
        self.code(&attr.value);
    }

    fn rule(&mut self, rule: &Rule) {
        let before = self.is_for_a_moment;
        self.is_for_a_moment |= matches!(rule.cond, StyleCond::Interaction(_));
        read::walk_rule(self, rule);
        self.is_for_a_moment = before;
    }
}
