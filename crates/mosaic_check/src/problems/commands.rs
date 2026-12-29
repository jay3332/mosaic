//! Commands that nobody can give with a key, though they have some, and handlers that a command would do better.

use mosaic_abi::EventId;
use mosaic_base::{Diagnostic, FileId, FixStatus, Span};
use mosaic_ir::visit::{each_code, each_expr};
use mosaic_ir::{
    CellId, CellKind, CompId, CompUse, Component, Const, Expr, ExprKind, FuncBody, Handler,
    HandlerEvent, Node, StmtKind, Ty, View,
};
use mosaic_syntax::{lex, token::TokenKind as T};

use super::Look;
use super::around::listens;

/// The function of the library that the handler for the keys of a view calls: see `body/view/command.rs`.
const HEARS: &str = "hears";

/// Keys that a browser has before any page, held with the shortcut key, Shift and Alt, by `kReservedCommandIds` in
/// `accelerator_table.cc` of Chromium and `reserved` in `browser-sets.inc.xhtml` of Firefox.
const OF_BROWSERS: [(&str, [bool; 3], &str); 13] = [
    ("w", [true, false, false], "closes the tab"),
    ("t", [true, false, false], "opens another tab"),
    ("n", [true, false, false], "opens another window"),
    ("w", [true, true, false], "closes the window"),
    ("t", [true, true, false], "brings back a tab"),
    ("n", [true, true, false], "opens a private window"),
    (
        "p",
        [true, true, false],
        "opens a private window in Firefox",
    ),
    ("q", [true, true, false], "ends Firefox"),
    ("tab", [true, false, false], "goes to another tab"),
    ("tab", [true, true, false], "goes to another tab"),
    ("page_up", [true, false, false], "goes to another tab"),
    ("page_down", [true, false, false], "goes to another tab"),
    ("f4", [true, false, false], "closes the tab"),
];

/// The same on Windows, where a window has it.
const OF_WINDOWS: (&str, [bool; 3], &str) = ("f4", [false, false, true], "closes the window");

/// Letters that a Mac has with Command before any program.
const OF_MACS: [(&str, [bool; 3], &str); 3] = [
    ("q", [true, false, false], "quits the program"),
    ("h", [true, false, false], "hides the program"),
    ("m", [true, false, false], "puts the window away"),
];

/// Keys as a program says them: the letter or the name of a key, and whether the shortcut key, Shift and Alt are held.
#[derive(Clone, PartialEq, Eq)]
struct Keys {
    key: String,
    held: [bool; 3],
}

impl Keys {
    /// As most keyboards say it: `Ctrl+Shift+Page Down`.
    fn shown(&self) -> String {
        let [command, shift, alt] = self.held;
        let held = [(command, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+")];
        let mut out: String = held.iter().filter(|h| h.0).map(|h| h.1).collect();
        let words = self.key.split('_').map(|word| {
            let mut letters = word.chars();
            let first = letters.next().map(|c| c.to_uppercase().to_string());
            first.unwrap_or_default() + letters.as_str()
        });
        out.push_str(&words.collect::<Vec<_>>().join(" "));
        out
    }

    /// What somebody else does with them.
    fn does(&self, others: &[(&str, [bool; 3], &'static str)]) -> Option<&'static str> {
        let mut others = others.iter();
        let other = others.find(|(key, held, _)| *key == self.key && *held == self.held);
        other.map(|(.., does)| *does)
    }
}

/// A command whose value can be read in the program.
struct Known {
    title: String,
    /// Those that are shown, if it has some, and then the others.
    keys: Vec<Keys>,
    has_first: bool,
    /// Where its keys are written.
    at: Span,
}

impl Look<'_> {
    pub(super) fn commands_of(&mut self, node: &Node) {
        self.keys_of(&node.handlers);
        self.runs_command(&node.handlers, HandlerEvent::Scene(EventId::Click));
    }

    pub(super) fn commands_of_usage(&mut self, usage: &CompUse) {
        self.keys_of(&usage.outer_handlers);
        self.runs_command(&usage.outer_handlers, HandlerEvent::Scene(EventId::Click));
        let comp = &self.program.comps[usage.comp];
        let click = comp.events.iter().position(|event| event.name == "click");
        // What isn't given has its default here.
        let has_none = |cell: CellId| {
            let mut props = usage.props.iter();
            let given = props.find(|(prop, _)| *prop == cell);
            given.is_none_or(|(_, code)| matches!(code.expr.kind, ExprKind::None))
        };
        if let (Some(cell), Some(click)) = (self.command_of(usage.comp), click)
            && has_none(cell)
        {
            self.runs_command(&usage.handlers, HandlerEvent::Comp(click as u32));
        }
        self.keys_of_property(usage);
    }

    /// The property with which a component takes a command, as `Button` does.
    fn command_of(&self, comp: CompId) -> Option<CellId> {
        let comp = &self.program.comps[comp];
        let mut cells = comp.props.iter().map(|prop| prop.cell);
        cells.find(|cell| {
            comp.cells[*cell].name == "command" && self.is_command(comp.cells[*cell].ty)
        })
    }

    fn is_command(&self, ty: mosaic_ir::TyId) -> bool {
        let types = &self.program.types;
        match types.get(types.without_optional(ty)) {
            Ty::Struct(id, _) => {
                let of = &self.program.structs[*id];
                of.name == "Command" && (self.in_library)(of.span)
            }
            _ => false,
        }
    }

    // What the keys of a command are.

    /// What a value is, seen through names.
    fn meant<'e>(&'e self, comp: &'e Component, mut value: &'e Expr) -> &'e Expr {
        loop {
            value = match &value.kind {
                ExprKind::Some(inner) | ExprKind::Convert(_, inner) => inner,
                ExprKind::Cell(id) => match &comp.cells[*id].kind {
                    CellKind::Let(code) | CellKind::Computed(code) => &code.expr,
                    _ => return value,
                },
                ExprKind::Global(id) => &self.program.globals[*id].value.expr,
                _ => return value,
            };
        }
    }

    fn field<'e>(&self, value: &'e Expr, name: &str) -> Option<&'e Expr> {
        let ExprKind::Struct(fields) = &value.kind else {
            return None;
        };
        let Ty::Struct(id, _) = self.program.types.get(value.ty) else {
            return None;
        };
        let of = &self.program.structs[*id].fields;
        fields.get(of.iter().position(|field| field.name == name)?)
    }

    /// The same value in every theme, without the parts that only its type is about.
    fn worked_out(&self, value: &Expr) -> Option<Expr> {
        let mut value = self.in_each(value)?.into_iter().next()?;
        while let ExprKind::Some(inner) | ExprKind::Convert(_, inner) = value.kind {
            value = *inner;
        }
        Some(value)
    }

    fn known(&self, comp: &Component, value: &Expr) -> Option<Known> {
        let value = self.meant(comp, value);
        if !self.is_command(value.ty) {
            return None;
        }
        let title = match self.worked_out(self.field(value, "title")?)?.kind {
            ExprKind::Const(Const::Str(title)) => title.as_str().to_owned(),
            _ => return None,
        };
        let first = self.field(value, "keys")?;
        let mut keys = Vec::new();
        keys.extend(self.shortcut(&self.worked_out(first)?));
        let has_first = !keys.is_empty();
        if let ExprKind::List(more) = self.worked_out(self.field(value, "more_keys")?)?.kind {
            keys.extend(more.iter().filter_map(|keys| self.shortcut(keys)));
        }
        Some(Known {
            title,
            keys,
            has_first,
            at: first.span,
        })
    }

    fn shortcut(&self, value: &Expr) -> Option<Keys> {
        let truth = |name: &str| match self.field(value, name)?.kind {
            ExprKind::Const(Const::Bool(is)) => Some(is),
            _ => None,
        };
        let text = match &self.field(value, "text")?.kind {
            ExprKind::Const(Const::Str(text)) => text.as_str().to_owned(),
            _ => return None,
        };
        let named = self.field(value, "named")?;
        let (ExprKind::Variant(case, _), Ty::Enum(id, _)) =
            (&named.kind, self.program.types.get(named.ty))
        else {
            return None;
        };
        let name = self.program.enums[*id].cases[*case as usize].name;
        Some(Keys {
            key: match name == "character" {
                true => text,
                false => name.as_str().to_owned(),
            },
            held: [truth("command")?, truth("shift")?, truth("alt")?],
        })
    }

    // Keys that do nothing.

    /// The commands whose keys a view hears.
    fn keys_of(&mut self, handlers: &[Handler]) {
        let wanted = HandlerEvent::Scene(EventId::Shortcut);
        let Some(handler) = handlers.iter().find(|on| on.event == wanted) else {
            return;
        };
        let program = self.program;
        let FuncBody::Expr(body) = &program.funcs[handler.func].body else {
            return;
        };
        let comp = &program.comps[self.of];
        let mut lists: Vec<Expr> = Vec::new();
        let mut one = None;
        each_expr(body, &mut |e| match &e.kind {
            ExprKind::Call(func, _, values) if program.funcs[*func].name == HEARS => {
                lists.extend(values.first().cloned());
            }
            ExprKind::Is(value, _) if self.is_command(value.ty) => one = Some((**value).clone()),
            _ => {}
        });
        let mut found = Vec::new();
        if let Some(command) = one.and_then(|one| self.known(comp, &one)) {
            found.extend(self.taken_keys(&command));
        }
        for list in &lists {
            let ExprKind::List(items) = &self.meant(comp, list).kind else {
                continue;
            };
            let mut before: Vec<Known> = Vec::new();
            for item in items {
                let Some(command) = self.known(comp, item) else {
                    continue;
                };
                let has = |old: &Known, keys: &Keys| old.keys.contains(keys);
                let is_taken = |keys: &&Keys| before.iter().any(|old| has(old, keys));
                let taken: Vec<&Keys> = command.keys.iter().filter(is_taken).collect();
                let first = before
                    .iter()
                    .find(|old| taken.iter().any(|keys| has(old, keys)));
                if let Some(first) = first {
                    let message =
                        format!("“{}” has these keys already, and comes first", first.title);
                    let note = match taken.len() == command.keys.len() {
                        true => format!("no key does “{}” here", command.title),
                        false => format!("only its other keys do “{}” here", command.title),
                    };
                    found.push(Diagnostic::error("shortcut.twice", item.span, message).note(note));
                }
                found.extend(self.taken_keys(&command));
                before.push(command);
            }
        }
        for diagnostic in found {
            self.report_once(diagnostic);
        }
    }

    /// The command that a component such as `Button` is given.
    fn keys_of_property(&mut self, usage: &CompUse) {
        let Some(cell) = self.command_of(usage.comp) else {
            return;
        };
        let given = usage.props.iter().find(|(prop, _)| *prop == cell);
        let comp = &self.program.comps[self.of];
        let Some(command) = given.and_then(|(_, code)| self.known(comp, &code.expr)) else {
            return;
        };
        if let Some(diagnostic) = self.taken_keys(&command) {
            self.report_once(diagnostic);
        }
    }

    /// Two views can have the same command, which is wrong in one place.
    fn report_once(&mut self, new: Diagnostic) {
        let is_same = |old: &Diagnostic| old.code == new.code && old.span == new.span;
        if !self.found.iter().any(is_same) {
            self.found.push(new);
        }
    }

    /// Keys that the browser or the system has before the program, where the app names one of them as a target. Only those that are shown count:
    /// `more_keys` can have some for other systems.
    fn taken_keys(&self, command: &Known) -> Option<Diagnostic> {
        let targets = self.program.app.as_ref().map(|app| &app.targets[..]);
        let has = |name: &str| targets.is_some_and(|all| all.iter().any(|target| *target == name));
        let keys = command.keys.first().filter(|_| command.has_first)?;
        let of_browser = || {
            let does = keys.does(&OF_BROWSERS).map(|does| ("in a browser", does));
            does.or_else(|| Some(("in a browser on Windows", keys.does(&[OF_WINDOWS])?)))
        };
        let message = if has("web")
            && let Some((place, does)) = of_browser()
        {
            format!(
                "{place}, {} {does} before the program hears it",
                keys.shown()
            )
        } else if (has("web") || has("macos"))
            && let Some(does) = keys.does(&OF_MACS)
        {
            let letter = keys.key.to_uppercase();
            format!("on a Mac, ⌘{letter} {does} before it hears it")
        } else {
            return None;
        };
        let note = "give the command other `keys`. These can be in its `more_keys`, for where they are free";
        Some(Diagnostic::warning("shortcut.browser", command.at, message).note(note))
    }

    /// Commands that are only in menus. Their keys are heard while the menu is open.
    pub(super) fn only_in_menus(&mut self) {
        let program = self.program;
        let comp = &program.comps[self.of];
        let mut menus = InMenus {
            look: &*self,
            commands: Vec::new(),
        };
        super::around::each_view(program, self.of, &mut menus);
        let commands = menus.commands;
        let root = comp.blocks.indices().next();
        // One more for the same place comes when this one is done.
        let mut room = self.room_at_root(comp);
        for (n, (cell, at)) in commands.iter().enumerate() {
            let Some(cell) = *cell else {
                continue;
            };
            if commands[..n].iter().any(|(old, _)| *old == Some(cell)) {
                continue;
            }
            let of = &comp.cells[cell];
            let value = Expr::new(ExprKind::Cell(cell), of.ty, *at);
            let Some(command) = self.known(comp, &value) else {
                continue;
            };
            let in_menus = commands
                .iter()
                .filter(|(old, _)| *old == Some(cell))
                .count();
            if command.keys.is_empty() || self.mentions(comp, cell) != in_menus {
                continue;
            }
            let name = of.name;
            let mut found = Diagnostic::warning(
                "command.unheard",
                *at,
                format!(
                    "“{}” is only in a menu, so its keys do nothing while that is closed",
                    command.title
                ),
            )
            .note(format!("add `commands: [{name}]` to the view around"));
            if (of.block.is_none() || of.block == root)
                && let Some((at, before, after)) = room.take()
            {
                let new = format!("{before}commands: [{name}]{after}");
                found = found.fix(
                    FixStatus::Certain,
                    "let its keys be heard at any time",
                    at,
                    new,
                );
            }
            self.found.push(found);
        }
    }

    /// How often code of a component reads a cell.
    fn mentions(&self, comp: &Component, cell: CellId) -> usize {
        let mut count = 0;
        let mut look = |e: &Expr| {
            if matches!(e.kind, ExprKind::Cell(id) if id == cell) {
                count += 1;
            }
        };
        each_code(comp, &mut |_, code| each_expr(&code.expr, &mut look));
        for func in &self.program.funcs {
            if let (Some((of, _)), FuncBody::Expr(body)) = (func.owner, &func.body)
                && of == self.of
            {
                each_expr(body, &mut look);
            }
        }
        count
    }

    /// Where one more argument can be written for the only outermost view, with what comes before and after it. Only the first one can have no
    /// name, so it comes behind that.
    fn room_at_root(&self, comp: &Component) -> Option<(Span, &'static str, &'static str)> {
        let root = comp.blocks.iter().next()?;
        let (span, handlers) = match &root.views[..] {
            [View::Node(node)] => (node.span, &node.handlers),
            [View::Comp(usage)] => (usage.span, &usage.outer_handlers),
            _ => return None,
        };
        if listens(handlers, EventId::Shortcut) {
            return None;
        }
        let text = self
            .sources
            .file(span.file)
            .text
            .get(span.start as usize..)?;
        let name = text.find(|c: char| !c.is_alphanumeric() && c != '_')?;
        let after = |bytes: usize| {
            let at = span.start + (name + bytes) as u32;
            Span::new(span.file, at, at)
        };
        let rest = &text[name..];
        match rest.strip_prefix('(') {
            Some(args) if args.trim_start().starts_with(')') => Some((after(1), "", "")),
            Some(args) => match end_of_nameless(args) {
                Some(end) => Some((after(1 + end), ", ", "")),
                None => Some((after(1), "", ", ")),
            },
            None if rest.trim_start().starts_with('{') => Some((after(0), "(", ")")),
            None => None,
        }
    }

    // Handlers that run a command.

    /// `on click => save.run()` on a view that could have the command itself.
    fn runs_command(&mut self, handlers: &[Handler], event: HandlerEvent) {
        if listens(handlers, EventId::Shortcut) {
            return;
        }
        let Some(handler) = handlers.iter().find(|on| on.event == event) else {
            return;
        };
        let program = self.program;
        let FuncBody::Expr(body) = &program.funcs[handler.func].body else {
            return;
        };
        let ExprKind::CallValue(callee, values) = &only(body).kind else {
            return;
        };
        let ExprKind::Field(command, number) = &callee.kind else {
            return;
        };
        let Ty::Struct(id, _) = program.types.get(command.ty) else {
            return;
        };
        let is_run = program.structs[*id].fields[*number as usize].name == "run";
        if !values.is_empty() || !is_run || !self.is_command(command.ty) {
            return;
        }
        let mut found = Diagnostic::warning(
            "command.run",
            handler.span,
            "this view doesn't know that it has a command",
        )
        .note("give it the command itself: then it hears the keys, is `disabled` with it, and leaves the focus in the text that somebody writes");
        let (from, to) = (command.span.start as usize, command.span.end as usize);
        let text = self.sources.file(command.span.file).text.get(from..to);
        // What a `run` or a parameter around it names isn't there for an argument.
        if let Some(text) = text
            && matches!(only_name(command), ExprKind::Cell(_) | ExprKind::Global(_))
            && !text.contains('\n')
        {
            found = found.fix(
                FixStatus::Certain,
                "give the view the command",
                handler.span,
                format!("command: {text}"),
            );
        }
        self.found.push(found);
    }
}

/// Where the first of some arguments ends, if it has no name.
fn end_of_nameless(args: &str) -> Option<usize> {
    let tokens = lex(FileId::default(), args).tokens;
    let is_named =
        matches!(&tokens[..], [name, colon, ..] if name.kind.is_name() && colon.kind == T::Colon);
    let is_other = tokens.first().is_some_and(|first| {
        matches!(
            &args[first.span.start as usize..first.span.end as usize],
            "on" | "use" | "when"
        )
    });
    if is_named || is_other {
        return None;
    }
    let mut depth = 0;
    let mut end = 0;
    for token in &tokens {
        match token.kind {
            T::Comma | T::RParen if depth == 0 => return Some(end),
            T::LParen | T::LBrace | T::LBracket | T::StrOpen => depth += 1,
            T::RParen | T::RBrace | T::RBracket | T::StrClose => depth -= 1,
            T::Eof => return None,
            _ => {}
        }
        end = token.span.end as usize;
    }
    None
}

/// The name that an expression begins with, such as `notes` in `notes.save`.
fn only_name(e: &Expr) -> &ExprKind {
    match &e.kind {
        ExprKind::Field(of, _) => only_name(of),
        kind => kind,
    }
}

/// The only thing that some code does.
fn only(mut e: &Expr) -> &Expr {
    while let ExprKind::Block(stmts, last) = &e.kind {
        e = match (&stmts[..], last) {
            ([], Some(last)) => last,
            ([stmt], None) => match &stmt.kind {
                StmtKind::Expr(inner) => inner,
                _ => return e,
            },
            _ => return e,
        };
    }
    e
}

/// Finds the commands of the entries of menus.
struct InMenus<'l, 'c> {
    look: &'l Look<'c>,
    /// The name of each, if it has one, and where it is given to the entry.
    commands: Vec<(Option<CellId>, Span)>,
}

impl super::around::Each for InMenus<'_, '_> {
    fn node(&mut self, _: &Node, _: &[super::around::Step<'_>]) {}

    fn usage(&mut self, usage: &CompUse, _: &[super::around::Step<'_>]) {
        let of = &self.look.program.comps[usage.comp];
        if of.name != "MenuItem" || !(self.look.is_library)(usage.comp) {
            return;
        }
        let Some(cell) = self.look.command_of(usage.comp) else {
            return;
        };
        let given = usage.props.iter().find(|(prop, _)| *prop == cell);
        let Some((_, code)) = given else {
            return;
        };
        let mut value = &code.expr;
        while let ExprKind::Some(inner) | ExprKind::Convert(_, inner) = &value.kind {
            value = inner;
        }
        let name = match value.kind {
            ExprKind::Cell(id) => Some(id),
            _ => None,
        };
        self.commands.push((name, value.span));
    }
}
